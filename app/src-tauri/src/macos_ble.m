#import <CoreBluetooth/CoreBluetooth.h>
#import <Foundation/Foundation.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef void (*m2r_layer_cb_t)(uint8_t layer_idx);
typedef void (*m2r_bytes_cb_t)(const uint8_t *data, size_t len);
typedef void (*m2r_disconnect_cb_t)(uint64_t studio_session);

static NSString *const kUuidBasService = @"180F";
static NSString *const kUuidBatteryLevel = @"2A19";
static NSString *const kUuidHidService = @"1812";
static NSString *const kUuidM2rService = @"7D2E0000-4D32-5200-8000-00805F9B34FB";
static NSString *const kUuidM2rLayerChar = @"7D2E0001-4D32-5200-8000-00805F9B34FB";
static NSString *const kUuidM2rStatusChar = @"7D2E0002-4D32-5200-8000-00805F9B34FB";
static NSString *const kUuidM2rControlChar = @"7D2E0003-4D32-5200-8000-00805F9B34FB";
static NSString *const kUuidM2rEncoderChar = @"7D2E0004-4D32-5200-8000-00805F9B34FB";
static NSString *const kUuidM2rHostOsChar = @"7D2E0005-4D32-5200-8000-00805F9B34FB";
static NSString *const kUuidStudioService = @"00000000-0196-6107-C967-C5CFB1C2482A";
static NSString *const kUuidStudioRpcChar = @"00000001-0196-6107-C967-C5CFB1C2482A";

static NSString *const kStudioLinkLost = @"本体との接続が切断されました。";

static char *m2r_strdup_ns(NSString *s) {
    if (!s) return NULL;
    const char *utf8 = [s UTF8String];
    if (!utf8) return NULL;
    return strdup(utf8);
}

static void m2r_set_err(char **err_out, NSString *msg) {
    if (err_out) {
        *err_out = m2r_strdup_ns(msg ?: @"Unknown CoreBluetooth error");
    }
}

static BOOL uuidMatches(CBUUID *a, NSString *target) {
    if (!a || !target) return NO;
    CBUUID *b = [CBUUID UUIDWithString:target];
    return [a isEqual:b];
}

@interface M2RWaiter : NSObject
@property (nonatomic, strong) dispatch_semaphore_t sem;
@property (nonatomic, strong) NSData *data;
@property (nonatomic, strong) NSString *text;
@property (nonatomic, strong) NSError *error;
@end

@implementation M2RWaiter
- (instancetype)init {
    self = [super init];
    if (self) {
        _sem = dispatch_semaphore_create(0);
    }
    return self;
}
@end

@interface M2RBleManager : NSObject <CBCentralManagerDelegate, CBPeripheralDelegate>
@property (nonatomic, strong) dispatch_queue_t bleQueue;
@property (nonatomic, strong) CBCentralManager *central;
@property (nonatomic, strong) NSLock *opLock;
@property (nonatomic, strong) NSLock *waiterLock;
@property (nonatomic, strong) NSCondition *stateCond;
@property (nonatomic, assign) CBManagerState managerState;

@property (atomic, strong) CBPeripheral *activePeripheral; // bleQueue からも読む
@property (nonatomic, assign) BOOL discoveredReady;
@property (nonatomic, strong) NSCondition *connectCond;
@property (nonatomic, assign) BOOL connectFinished;
@property (nonatomic, strong) NSError *connectError;

@property (nonatomic, strong) NSCondition *discoverCond;
@property (nonatomic, assign) NSInteger pendingDiscoverOps;
@property (nonatomic, assign) BOOL discoverDone;

@property (nonatomic, strong) NSMutableDictionary<NSValue *, NSMutableArray<M2RWaiter *> *> *readWaiters;
@property (nonatomic, strong) NSMutableDictionary<NSValue *, NSMutableArray<M2RWaiter *> *> *descWaiters;
@property (nonatomic, strong) NSMutableDictionary<NSValue *, NSMutableArray<M2RWaiter *> *> *writeWaiters;
@property (nonatomic, strong) NSMutableDictionary<NSValue *, NSMutableArray<M2RWaiter *> *> *notifyWaiters;

@property (nonatomic, assign) m2r_layer_cb_t onLayerCb;
@property (nonatomic, assign) m2r_bytes_cb_t onStatusCb;
@property (nonatomic, assign) m2r_bytes_cb_t onHostOsCb;
@property (nonatomic, assign) m2r_bytes_cb_t onStudioCb;
@property (nonatomic, assign) m2r_disconnect_cb_t onDisconnectCb;
@property (atomic, assign) BOOL layerSubActive;
@property (atomic, assign) uint64_t studioSession; // 購読中の Studio セッションの番号。なければ 0
@end

@implementation M2RBleManager

+ (instancetype)shared {
    static M2RBleManager *instance = nil;
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        instance = [[M2RBleManager alloc] init];
    });
    return instance;
}

- (instancetype)init {
    self = [super init];
    if (self) {
        _bleQueue = dispatch_queue_create("dev.m2r.console.ble", DISPATCH_QUEUE_SERIAL);
        _opLock = [[NSLock alloc] init];
        _waiterLock = [[NSLock alloc] init];
        _stateCond = [[NSCondition alloc] init];
        _managerState = CBManagerStateUnknown;
        _connectCond = [[NSCondition alloc] init];
        _discoverCond = [[NSCondition alloc] init];
        _readWaiters = [NSMutableDictionary dictionary];
        _descWaiters = [NSMutableDictionary dictionary];
        _writeWaiters = [NSMutableDictionary dictionary];
        _notifyWaiters = [NSMutableDictionary dictionary];
        _central = [[CBCentralManager alloc]
            initWithDelegate:self
                       queue:_bleQueue
                     options:@{CBCentralManagerOptionShowPowerAlertKey: @NO}];
    }
    return self;
}

- (NSString *)waitForPoweredOn:(NSTimeInterval)timeoutSec {
    NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:timeoutSec];
    [self.stateCond lock];
    while ((self.managerState == CBManagerStateUnknown ||
            self.managerState == CBManagerStateResetting)) {
        if (![self.stateCond waitUntilDate:deadline]) {
            break;
        }
    }
    CBManagerState st = self.managerState;
    [self.stateCond unlock];

    switch (st) {
        case CBManagerStatePoweredOn:
            return nil;
        case CBManagerStateUnauthorized:
            return @"Bluetooth の権限がありません。システム設定 > プライバシーとセキュリティ > Bluetooth で M2R Console を許可してください。";
        case CBManagerStatePoweredOff:
            return @"Bluetooth がオフになっています。";
        case CBManagerStateUnsupported:
            return @"この Mac では Bluetooth LE が利用できません。";
        default:
            return @"Bluetooth の初期化待機がタイムアウトしました（権限ダイアログを確認してください）。";
    }
}

- (NSArray<CBPeripheral *> *)retrieveConnectedPeripheralsLocked {
    NSMutableArray<CBPeripheral *> *result = [NSMutableArray array];
    NSMutableSet<NSString *> *seen = [NSMutableSet set];
    NSArray<NSString *> *serviceUuidStrings = @[
        kUuidM2rService,
        kUuidStudioService,
        kUuidBasService,
        kUuidHidService,
    ];
    for (NSString *uuidStr in serviceUuidStrings) {
        CBUUID *u = [CBUUID UUIDWithString:uuidStr];
        NSArray<CBPeripheral *> *found = [self.central retrieveConnectedPeripheralsWithServices:@[u]];
        for (CBPeripheral *p in found) {
            NSString *ident = p.identifier.UUIDString;
            if (ident && ![seen containsObject:ident]) {
                [seen addObject:ident];
                [result addObject:p];
            }
        }
    }
    return result;
}

- (void)failAllWaitersWithError:(NSError *)err {
    [self.waiterLock lock];
    NSArray<NSMutableDictionary *> *maps = @[
        self.readWaiters,
        self.descWaiters,
        self.writeWaiters,
        self.notifyWaiters,
    ];
    for (NSMutableDictionary *map in maps) {
        for (NSMutableArray<M2RWaiter *> *arr in [map allValues]) {
            for (M2RWaiter *w in arr) {
                w.error = err;
                dispatch_semaphore_signal(w.sem);
            }
        }
        [map removeAllObjects];
    }
    [self.waiterLock unlock];
}

// 切断されると購読はすべて失われ、再接続しても戻らない。購読を無効にして、使っている側へ知らせる
- (void)linkLost {
    self.discoveredReady = NO;
    self.layerSubActive = NO;
    uint64_t session = self.studioSession;
    self.studioSession = 0;
    m2r_disconnect_cb_t cb = self.onDisconnectCb;
    if (cb) cb(session);
}

// 切断の通知より後に登録した待ち合わせは、誰も終わらせない。要求を出す直前に bleQueue 上で確かめる
- (BOOL)failWaitersIfDisconnected:(CBPeripheral *)peripheral {
    if (peripheral.state == CBPeripheralStateConnected) return NO;
    [self failAllWaitersWithError:[NSError errorWithDomain:@"M2RBle"
                                                      code:-5
                                                  userInfo:@{NSLocalizedDescriptionKey: @"Peripheral disconnected"}]];
    return YES;
}

// session の購読が続いている間だけ opLock を取る。ほかの処理が再接続を待っていても、切断済みならすぐに NO を返す
- (BOOL)lockForStudioSession:(uint64_t)session {
    while (self.studioSession == session) {
        if (![self.opLock lockBeforeDate:[NSDate dateWithTimeIntervalSinceNow:0.1]]) continue;
        if (self.studioSession == session) return YES;
        [self.opLock unlock];
    }
    return NO;
}

- (BOOL)ensureConnectedAndDiscoveredLocked:(CBPeripheral *)peripheral error:(NSString **)errOut {
    if (!peripheral) {
        if (errOut) *errOut = @"BLE デバイスが見つかりません。";
        return NO;
    }

    if (self.activePeripheral &&
        [self.activePeripheral.identifier isEqual:peripheral.identifier] &&
        self.activePeripheral.state == CBPeripheralStateConnected &&
        self.discoveredReady) {
        return YES;
    }

    // 既存と別デバイスなら切断
    if (self.activePeripheral &&
        ![self.activePeripheral.identifier isEqual:peripheral.identifier]) {
        CBPeripheral *oldP = self.activePeripheral;
        oldP.delegate = nil;
        dispatch_async(self.bleQueue, ^{
            [self.central cancelPeripheralConnection:oldP];
        });
        self.activePeripheral = nil;
        [self linkLost];
    }

    self.activePeripheral = peripheral;
    peripheral.delegate = self;
    self.discoveredReady = NO;

    if (peripheral.state != CBPeripheralStateConnected) {
        [self.connectCond lock];
        self.connectFinished = NO;
        self.connectError = nil;
        [self.connectCond unlock];

        dispatch_async(self.bleQueue, ^{
            [self.central connectPeripheral:peripheral options:nil];
        });

        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:8.0];
        [self.connectCond lock];
        while (!self.connectFinished) {
            if (![self.connectCond waitUntilDate:deadline]) {
                break;
            }
        }
        BOOL finished = self.connectFinished;
        NSError *cErr = self.connectError;
        [self.connectCond unlock];

        if (!finished || cErr || peripheral.state != CBPeripheralStateConnected) {
            if (errOut) {
                *errOut = cErr
                    ? [NSString stringWithFormat:@"BLE 接続に失敗しました: %@", cErr.localizedDescription]
                    : @"BLE 接続がタイムアウトしました。";
            }
            return NO;
        }
    }

    // サービス・キャラクタリスティック・BAS ディスクリプタを一括発見
    [self.discoverCond lock];
    self.pendingDiscoverOps = 1;
    self.discoverDone = NO;
    [self.discoverCond unlock];

    NSArray<CBUUID *> *wantedServices = @[
        [CBUUID UUIDWithString:kUuidBasService],
        [CBUUID UUIDWithString:kUuidM2rService],
        [CBUUID UUIDWithString:kUuidStudioService],
    ];
    dispatch_async(self.bleQueue, ^{
        [peripheral discoverServices:wantedServices];
    });

    NSDate *discDeadline = [NSDate dateWithTimeIntervalSinceNow:6.0];
    [self.discoverCond lock];
    while (!self.discoverDone) {
        if (![self.discoverCond waitUntilDate:discDeadline]) {
            break;
        }
    }
    BOOL done = self.discoverDone;
    [self.discoverCond unlock];

    if (!done || peripheral.state != CBPeripheralStateConnected) {
        if (errOut) {
            *errOut = done ? @"GATT サービス探索中に BLE が切断されました。" : @"GATT サービス探索がタイムアウトしました。";
        }
        return NO;
    }

    self.discoveredReady = YES;
    return YES;
}

- (CBPeripheral *)findPeripheralByIdLocked:(NSString *)deviceId {
    if (self.activePeripheral &&
        [self.activePeripheral.identifier.UUIDString caseInsensitiveCompare:deviceId] == NSOrderedSame) {
        return self.activePeripheral;
    }
    NSUUID *uuid = [[NSUUID alloc] initWithUUIDString:deviceId];
    if (uuid) {
        NSArray<CBPeripheral *> *known = [self.central retrievePeripheralsWithIdentifiers:@[uuid]];
        if (known.count > 0) {
            return known.firstObject;
        }
    }
    for (CBPeripheral *p in [self retrieveConnectedPeripheralsLocked]) {
        if ([p.identifier.UUIDString caseInsensitiveCompare:deviceId] == NSOrderedSame) {
            return p;
        }
    }
    return nil;
}

- (CBCharacteristic *)findCharacteristicLocked:(NSString *)serviceUuid charUuid:(NSString *)charUuid {
    if (!self.activePeripheral) return nil;
    for (CBService *svc in self.activePeripheral.services) {
        if (uuidMatches(svc.UUID, serviceUuid)) {
            for (CBCharacteristic *ch in svc.characteristics) {
                if (uuidMatches(ch.UUID, charUuid)) {
                    return ch;
                }
            }
        }
    }
    return nil;
}

- (NSData *)readCharacteristicSyncLocked:(CBCharacteristic *)ch
                                 timeout:(NSTimeInterval)timeoutSec
                                   error:(NSError **)errOut {
    if (!self.activePeripheral || !ch) return nil;
    NSValue *key = [NSValue valueWithPointer:(__bridge const void *)ch];
    M2RWaiter *w = [[M2RWaiter alloc] init];

    [self.waiterLock lock];
    NSMutableArray<M2RWaiter *> *arr = self.readWaiters[key];
    if (!arr) {
        arr = [NSMutableArray array];
        self.readWaiters[key] = arr;
    }
    [arr addObject:w];
    [self.waiterLock unlock];

    CBPeripheral *p = self.activePeripheral;
    dispatch_async(self.bleQueue, ^{
        if ([self failWaitersIfDisconnected:p]) return;
        [p readValueForCharacteristic:ch];
    });

    long timedOut = dispatch_semaphore_wait(
        w.sem,
        dispatch_time(DISPATCH_TIME_NOW, (int64_t)(timeoutSec * NSEC_PER_SEC)));
    if (timedOut != 0) {
        [self.waiterLock lock];
        [self.readWaiters[key] removeObject:w];
        [self.waiterLock unlock];
        if (errOut) {
            *errOut = [NSError errorWithDomain:@"M2RBle"
                                          code:-1
                                      userInfo:@{NSLocalizedDescriptionKey: @"GATT read timeout"}];
        }
        return nil;
    }
    if (w.error) {
        if (errOut) *errOut = w.error;
        return nil;
    }
    return w.data;
}

- (NSString *)readDescriptorTextSyncLocked:(CBDescriptor *)desc timeout:(NSTimeInterval)timeoutSec {
    if (!self.activePeripheral || !desc) return nil;
    NSValue *key = [NSValue valueWithPointer:(__bridge const void *)desc];
    M2RWaiter *w = [[M2RWaiter alloc] init];

    [self.waiterLock lock];
    NSMutableArray<M2RWaiter *> *arr = self.descWaiters[key];
    if (!arr) {
        arr = [NSMutableArray array];
        self.descWaiters[key] = arr;
    }
    [arr addObject:w];
    [self.waiterLock unlock];

    CBPeripheral *p = self.activePeripheral;
    dispatch_async(self.bleQueue, ^{
        if ([self failWaitersIfDisconnected:p]) return;
        [p readValueForDescriptor:desc];
    });

    long timedOut = dispatch_semaphore_wait(
        w.sem,
        dispatch_time(DISPATCH_TIME_NOW, (int64_t)(timeoutSec * NSEC_PER_SEC)));
    if (timedOut != 0) {
        [self.waiterLock lock];
        [self.descWaiters[key] removeObject:w];
        [self.waiterLock unlock];
        return nil;
    }
    return w.text;
}

- (BOOL)writeCharacteristicSyncLocked:(CBCharacteristic *)ch
                                 data:(NSData *)data
                              timeout:(NSTimeInterval)timeoutSec
                                error:(NSError **)errOut {
    if (!self.activePeripheral || !ch) return NO;
    NSValue *key = [NSValue valueWithPointer:(__bridge const void *)ch];
    M2RWaiter *w = [[M2RWaiter alloc] init];

    [self.waiterLock lock];
    NSMutableArray<M2RWaiter *> *arr = self.writeWaiters[key];
    if (!arr) {
        arr = [NSMutableArray array];
        self.writeWaiters[key] = arr;
    }
    [arr addObject:w];
    [self.waiterLock unlock];

    CBPeripheral *p = self.activePeripheral;
    dispatch_async(self.bleQueue, ^{
        if ([self failWaitersIfDisconnected:p]) return;
        [p writeValue:data forCharacteristic:ch type:CBCharacteristicWriteWithResponse];
    });

    long timedOut = dispatch_semaphore_wait(
        w.sem,
        dispatch_time(DISPATCH_TIME_NOW, (int64_t)(timeoutSec * NSEC_PER_SEC)));
    if (timedOut != 0) {
        [self.waiterLock lock];
        [self.writeWaiters[key] removeObject:w];
        [self.waiterLock unlock];
        if (errOut) {
            *errOut = [NSError errorWithDomain:@"M2RBle"
                                          code:-2
                                      userInfo:@{NSLocalizedDescriptionKey: @"GATT write timeout"}];
        }
        return NO;
    }
    if (w.error) {
        if (errOut) *errOut = w.error;
        return NO;
    }
    return YES;
}

- (BOOL)setNotifySyncLocked:(CBCharacteristic *)ch
                    enabled:(BOOL)enabled
                    timeout:(NSTimeInterval)timeoutSec
                      error:(NSError **)errOut {
    if (!self.activePeripheral || !ch) return NO;
    NSValue *key = [NSValue valueWithPointer:(__bridge const void *)ch];
    M2RWaiter *w = [[M2RWaiter alloc] init];

    [self.waiterLock lock];
    NSMutableArray<M2RWaiter *> *arr = self.notifyWaiters[key];
    if (!arr) {
        arr = [NSMutableArray array];
        self.notifyWaiters[key] = arr;
    }
    [arr addObject:w];
    [self.waiterLock unlock];

    CBPeripheral *p = self.activePeripheral;
    dispatch_async(self.bleQueue, ^{
        if ([self failWaitersIfDisconnected:p]) return;
        [p setNotifyValue:enabled forCharacteristic:ch];
    });

    long timedOut = dispatch_semaphore_wait(
        w.sem,
        dispatch_time(DISPATCH_TIME_NOW, (int64_t)(timeoutSec * NSEC_PER_SEC)));
    if (timedOut != 0) {
        [self.waiterLock lock];
        [self.notifyWaiters[key] removeObject:w];
        [self.waiterLock unlock];
        if (errOut) {
            *errOut = [NSError errorWithDomain:@"M2RBle"
                                          code:-3
                                      userInfo:@{NSLocalizedDescriptionKey: @"GATT notify timeout"}];
        }
        return NO;
    }
    if (w.error) {
        if (errOut) *errOut = w.error;
        return NO;
    }
    return YES;
}

#pragma mark - CBCentralManagerDelegate

- (void)centralManagerDidUpdateState:(CBCentralManager *)central {
    [self.stateCond lock];
    self.managerState = central.state;
    [self.stateCond broadcast];
    [self.stateCond unlock];

    if (central.state != CBManagerStatePoweredOn) {
        if (self.activePeripheral) [self linkLost];
        [self failAllWaitersWithError:[NSError errorWithDomain:@"M2RBle"
                                                          code:-10
                                                      userInfo:@{NSLocalizedDescriptionKey: @"Bluetooth not powered on"}]];
    }
}

- (void)centralManager:(CBCentralManager *)central didConnectPeripheral:(CBPeripheral *)peripheral {
    [self.connectCond lock];
    self.connectFinished = YES;
    self.connectError = nil;
    [self.connectCond broadcast];
    [self.connectCond unlock];
}

- (void)centralManager:(CBCentralManager *)central
    didFailToConnectPeripheral:(CBPeripheral *)peripheral
                         error:(NSError *)error {
    [self.connectCond lock];
    self.connectFinished = YES;
    self.connectError = error ?: [NSError errorWithDomain:@"M2RBle"
                                                     code:-4
                                                 userInfo:@{NSLocalizedDescriptionKey: @"Failed to connect"}];
    [self.connectCond broadcast];
    [self.connectCond unlock];
}

- (void)centralManager:(CBCentralManager *)central
    didDisconnectPeripheral:(CBPeripheral *)peripheral
                      error:(NSError *)error {
    // 別のデバイスへ移ったあとに届いた、前のデバイスの切断は無視する
    if (![peripheral.identifier isEqual:self.activePeripheral.identifier]) return;
    [self linkLost];
    [self.discoverCond lock];
    self.pendingDiscoverOps = 0;
    self.discoverDone = YES;
    [self.discoverCond broadcast];
    [self.discoverCond unlock];

    [self failAllWaitersWithError:error ?: [NSError errorWithDomain:@"M2RBle"
                                                               code:-5
                                                           userInfo:@{NSLocalizedDescriptionKey: @"Peripheral disconnected"}]];
}

#pragma mark - CBPeripheralDelegate

- (void)finishOneDiscoverOp {
    [self.discoverCond lock];
    self.pendingDiscoverOps -= 1;
    if (self.pendingDiscoverOps <= 0) {
        self.pendingDiscoverOps = 0;
        self.discoverDone = YES;
        [self.discoverCond broadcast];
    }
    [self.discoverCond unlock];
}

- (void)peripheral:(CBPeripheral *)peripheral didDiscoverServices:(NSError *)error {
    if (!error && peripheral.services.count > 0) {
        [self.discoverCond lock];
        NSInteger added = 0;
        for (CBService *svc in peripheral.services) {
            if (uuidMatches(svc.UUID, kUuidBasService) ||
                uuidMatches(svc.UUID, kUuidM2rService) ||
                uuidMatches(svc.UUID, kUuidStudioService)) {
                added += 1;
            }
        }
        self.pendingDiscoverOps += added;
        [self.discoverCond unlock];

        for (CBService *svc in peripheral.services) {
            if (uuidMatches(svc.UUID, kUuidBasService)) {
                [peripheral discoverCharacteristics:@[[CBUUID UUIDWithString:kUuidBatteryLevel]]
                                         forService:svc];
            } else if (uuidMatches(svc.UUID, kUuidM2rService)) {
                [peripheral discoverCharacteristics:nil forService:svc];
            } else if (uuidMatches(svc.UUID, kUuidStudioService)) {
                [peripheral discoverCharacteristics:@[[CBUUID UUIDWithString:kUuidStudioRpcChar]]
                                         forService:svc];
            }
        }
    }
    [self finishOneDiscoverOp];
}

- (void)peripheral:(CBPeripheral *)peripheral
    didDiscoverCharacteristicsForService:(CBService *)service
                                   error:(NSError *)error {
    if (!error && uuidMatches(service.UUID, kUuidBasService) && service.characteristics.count > 0) {
        [self.discoverCond lock];
        self.pendingDiscoverOps += service.characteristics.count;
        [self.discoverCond unlock];

        for (CBCharacteristic *ch in service.characteristics) {
            [peripheral discoverDescriptorsForCharacteristic:ch];
        }
    }
    [self finishOneDiscoverOp];
}

- (void)peripheral:(CBPeripheral *)peripheral
    didDiscoverDescriptorsForCharacteristic:(CBCharacteristic *)characteristic
                                      error:(NSError *)error {
    [self finishOneDiscoverOp];
}

- (void)peripheral:(CBPeripheral *)peripheral
    didUpdateValueForCharacteristic:(CBCharacteristic *)characteristic
                              error:(NSError *)error {
    NSData *val = characteristic.value;
    NSValue *key = [NSValue valueWithPointer:(__bridge const void *)characteristic];

    M2RWaiter *waiter = nil;
    [self.waiterLock lock];
    NSMutableArray<M2RWaiter *> *arr = self.readWaiters[key];
    if (arr.count > 0) {
        waiter = arr.firstObject;
        [arr removeObjectAtIndex:0];
    }
    [self.waiterLock unlock];

    if (waiter) {
        waiter.data = val;
        waiter.error = error;
        dispatch_semaphore_signal(waiter.sem);
        return;
    }

    if (error || !val || val.length == 0) {
        return;
    }

    if (uuidMatches(characteristic.UUID, kUuidM2rLayerChar)) {
        m2r_layer_cb_t cb = self.onLayerCb;
        if (cb && self.layerSubActive) {
            const uint8_t *bytes = (const uint8_t *)val.bytes;
            cb(bytes[0] | (val.length < 2 ? 0 : bytes[1] == 1 ? 0x80 : bytes[1] == 2 ? 0x40 : 0));
        }
    } else if (uuidMatches(characteristic.UUID, kUuidM2rStatusChar)) {
        m2r_bytes_cb_t cb = self.onStatusCb;
        if (cb && self.layerSubActive) {
            cb((const uint8_t *)val.bytes, val.length);
        }
    } else if (uuidMatches(characteristic.UUID, kUuidM2rHostOsChar)) {
        m2r_bytes_cb_t cb = self.onHostOsCb;
        if (cb && self.layerSubActive) {
            cb((const uint8_t *)val.bytes, val.length);
        }
    } else if (uuidMatches(characteristic.UUID, kUuidStudioRpcChar)) {
        m2r_bytes_cb_t cb = self.onStudioCb;
        if (cb && self.studioSession) {
            cb((const uint8_t *)val.bytes, val.length);
        }
    }
}

- (void)peripheral:(CBPeripheral *)peripheral
    didUpdateValueForDescriptor:(CBDescriptor *)descriptor
                          error:(NSError *)error {
    NSValue *key = [NSValue valueWithPointer:(__bridge const void *)descriptor];
    M2RWaiter *waiter = nil;
    [self.waiterLock lock];
    NSMutableArray<M2RWaiter *> *arr = self.descWaiters[key];
    if (arr.count > 0) {
        waiter = arr.firstObject;
        [arr removeObjectAtIndex:0];
    }
    [self.waiterLock unlock];

    if (waiter) {
        if (!error && descriptor.value) {
            if ([descriptor.value isKindOfClass:[NSString class]]) {
                waiter.text = (NSString *)descriptor.value;
            } else if ([descriptor.value isKindOfClass:[NSData class]]) {
                waiter.text = [[NSString alloc] initWithData:(NSData *)descriptor.value
                                                    encoding:NSUTF8StringEncoding];
            }
        }
        waiter.error = error;
        dispatch_semaphore_signal(waiter.sem);
    }
}

- (void)peripheral:(CBPeripheral *)peripheral
    didWriteValueForCharacteristic:(CBCharacteristic *)characteristic
                             error:(NSError *)error {
    NSValue *key = [NSValue valueWithPointer:(__bridge const void *)characteristic];
    M2RWaiter *waiter = nil;
    [self.waiterLock lock];
    NSMutableArray<M2RWaiter *> *arr = self.writeWaiters[key];
    if (arr.count > 0) {
        waiter = arr.firstObject;
        [arr removeObjectAtIndex:0];
    }
    [self.waiterLock unlock];

    if (waiter) {
        waiter.error = error;
        dispatch_semaphore_signal(waiter.sem);
    }
}

- (void)peripheral:(CBPeripheral *)peripheral
    didUpdateNotificationStateForCharacteristic:(CBCharacteristic *)characteristic
                                          error:(NSError *)error {
    NSValue *key = [NSValue valueWithPointer:(__bridge const void *)characteristic];
    M2RWaiter *waiter = nil;
    [self.waiterLock lock];
    NSMutableArray<M2RWaiter *> *arr = self.notifyWaiters[key];
    if (arr.count > 0) {
        waiter = arr.firstObject;
        [arr removeObjectAtIndex:0];
    }
    [self.waiterLock unlock];

    if (waiter) {
        waiter.error = error;
        dispatch_semaphore_signal(waiter.sem);
    }
}

@end

static NSString *toJsonString(id obj) {
    NSError *err = nil;
    NSData *data = [NSJSONSerialization dataWithJSONObject:obj options:0 error:&err];
    if (!data || err) return nil;
    return [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
}

void m2r_ble_free_str(char *s) {
    if (s) free(s);
}

void m2r_ble_free_buf(uint8_t *buf) {
    if (buf) free(buf);
}

void m2r_ble_set_callbacks(
    m2r_layer_cb_t on_layer,
    m2r_bytes_cb_t on_status,
    m2r_bytes_cb_t on_studio) {
    @autoreleasepool {
        M2RBleManager *mgr = [M2RBleManager shared];
        mgr.onLayerCb = on_layer;
        mgr.onStatusCb = on_status;
        mgr.onStudioCb = on_studio;
    }
}

void m2r_ble_set_host_os_callback(m2r_bytes_cb_t on_host_os) {
    @autoreleasepool {
        M2RBleManager *mgr = [M2RBleManager shared];
        mgr.onHostOsCb = on_host_os;
    }
}

void m2r_ble_set_disconnect_callback(m2r_disconnect_cb_t on_disconnect) {
    @autoreleasepool {
        [M2RBleManager shared].onDisconnectCb = on_disconnect;
    }
}

char *m2r_ble_list_devices(char **err_out) {
    @autoreleasepool {
        M2RBleManager *mgr = [M2RBleManager shared];
        NSString *btErr = [mgr waitForPoweredOn:5.0];
        if (btErr) {
            m2r_set_err(err_out, btErr);
            return NULL;
        }

        [mgr.opLock lock];
        NSArray<CBPeripheral *> *peripherals = [mgr retrieveConnectedPeripheralsLocked];
        NSMutableArray *out = [NSMutableArray arrayWithCapacity:peripherals.count];
        for (CBPeripheral *p in peripherals) {
            [out addObject:@{
                @"id": p.identifier.UUIDString ?: @"",
                @"name": p.name ?: @"",
                @"connected": @YES,
            }];
        }
        [mgr.opLock unlock];

        return m2r_strdup_ns(toJsonString(out) ?: @"[]");
    }
}

char *m2r_ble_poll_status(const char *name_filter) {
    @autoreleasepool {
        NSString *filter = name_filter ? [NSString stringWithUTF8String:name_filter] : @"";
        NSString *filterTrim = [[filter stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]] lowercaseString];

        M2RBleManager *mgr = [M2RBleManager shared];
        NSString *btErr = [mgr waitForPoweredOn:5.0];
        if (btErr) {
            NSDictionary *res = @{
                @"found": @NO,
                @"connected": @NO,
                @"deviceName": filter,
                @"deviceId": @"",
                @"bluetoothAddress": @"",
                @"channels": @[],
                @"studioAvailable": @NO,
                @"encoderLiveAvailable": @NO,
                @"lastError": btErr,
            };
            return m2r_strdup_ns(toJsonString(res));
        }

        [mgr.opLock lock];

        NSArray<CBPeripheral *> *peripherals = [mgr retrieveConnectedPeripheralsLocked];
        CBPeripheral *matched = nil;
        for (CBPeripheral *p in peripherals) {
            NSString *pname = p.name ?: @"";
            if (filterTrim.length == 0 ||
                [[pname lowercaseString] containsString:filterTrim]) {
                matched = p;
                break;
            }
        }

        if (!matched) {
            // 接続切れ時はキャッシュをリセット
            if (mgr.activePeripheral) {
                mgr.discoveredReady = NO;
            }
            [mgr.opLock unlock];
            NSDictionary *res = @{
                @"found": @NO,
                @"connected": @NO,
                @"deviceName": filter,
                @"deviceId": @"",
                @"bluetoothAddress": @"",
                @"channels": @[],
                @"studioAvailable": @NO,
                @"encoderLiveAvailable": @NO,
                @"lastError": [NSString stringWithFormat:@"接続中の BLE デバイス '%@' が見つかりません", filter],
            };
            return m2r_strdup_ns(toJsonString(res));
        }

        NSString *devId = matched.identifier.UUIDString ?: @"";
        NSString *devName = matched.name ?: filter;
        NSString *shortAddr = devId.length >= 13 ? [devId substringToIndex:13] : devId;

        NSString *connErr = nil;
        if (![mgr ensureConnectedAndDiscoveredLocked:matched error:&connErr]) {
            [mgr.opLock unlock];
            NSDictionary *res = @{
                @"found": @YES,
                @"connected": @NO,
                @"deviceName": devName,
                @"deviceId": devId,
                @"bluetoothAddress": shortAddr,
                @"channels": @[],
                @"studioAvailable": @NO,
                @"encoderLiveAvailable": @NO,
                @"lastError": connErr ?: @"BLE 接続に失敗しました",
            };
            return m2r_strdup_ns(toJsonString(res));
        }

        BOOL studioAvail = ([mgr findCharacteristicLocked:kUuidStudioService charUuid:kUuidStudioRpcChar] != nil);
        BOOL encoderAvail = ([mgr findCharacteristicLocked:kUuidM2rService charUuid:kUuidM2rEncoderChar] != nil);

        NSMutableArray<NSNumber *> *statusBytesArr = nil;
        CBCharacteristic *statusCh = [mgr findCharacteristicLocked:kUuidM2rService charUuid:kUuidM2rStatusChar];
        if (statusCh) {
            NSData *sdata = [mgr readCharacteristicSyncLocked:statusCh timeout:3.0 error:nil];
            if (sdata && sdata.length > 0) {
                statusBytesArr = [NSMutableArray arrayWithCapacity:sdata.length];
                const uint8_t *b = (const uint8_t *)sdata.bytes;
                for (NSUInteger i = 0; i < sdata.length; i++) {
                    [statusBytesArr addObject:@(b[i])];
                }
            }
        }

        NSMutableArray<NSNumber *> *hostOsBytesArr = nil;
        CBCharacteristic *hostOsCh = [mgr findCharacteristicLocked:kUuidM2rService charUuid:kUuidM2rHostOsChar];
        if (hostOsCh) {
            NSData *odata = [mgr readCharacteristicSyncLocked:hostOsCh timeout:3.0 error:nil];
            if (odata && odata.length > 0) {
                hostOsBytesArr = [NSMutableArray arrayWithCapacity:odata.length];
                const uint8_t *b = (const uint8_t *)odata.bytes;
                for (NSUInteger i = 0; i < odata.length; i++) {
                    [hostOsBytesArr addObject:@(b[i])];
                }
            }
        }

        NSMutableArray *channels = [NSMutableArray array];
        NSUInteger chIdx = 0;
        for (CBService *svc in mgr.activePeripheral.services) {
            if (!uuidMatches(svc.UUID, kUuidBasService)) continue;
            for (CBCharacteristic *ch in svc.characteristics) {
                if (!uuidMatches(ch.UUID, kUuidBatteryLevel)) continue;
                NSString *label = (chIdx == 0)
                    ? @"Right (Central)"
                    : [NSString stringWithFormat:@"Left (Peripheral %lu)", (unsigned long)chIdx];

                for (CBDescriptor *desc in ch.descriptors) {
                    if ([desc.UUID.UUIDString caseInsensitiveCompare:CBUUIDCharacteristicUserDescriptionString] == NSOrderedSame ||
                        [desc.UUID.UUIDString caseInsensitiveCompare:@"2901"] == NSOrderedSame) {
                        NSString *txt = [mgr readDescriptorTextSyncLocked:desc timeout:2.0];
                        if (txt) {
                            NSString *trimmed = [txt stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
                            if (trimmed.length > 0) {
                                label = trimmed;
                            }
                        }
                        break;
                    }
                }

                NSData *bdata = [mgr readCharacteristicSyncLocked:ch timeout:3.0 error:nil];
                if (bdata && bdata.length >= 1) {
                    uint8_t pct = ((const uint8_t *)bdata.bytes)[0];
                    if (pct > 100) pct = 100;
                    [channels addObject:@{
                        @"index": @(chIdx),
                        @"label": label,
                        @"percent": @(pct),
                        @"serviceHandle": @(chIdx),
                    }];
                    chIdx += 1;
                }
            }
        }

        [mgr.opLock unlock];

        NSMutableDictionary *res = [@{
            @"found": @YES,
            @"connected": @YES,
            @"deviceName": devName,
            @"deviceId": devId,
            @"bluetoothAddress": shortAddr,
            @"channels": channels,
            @"studioAvailable": @(studioAvail),
            @"encoderLiveAvailable": @(encoderAvail),
        } mutableCopy];
        if (statusBytesArr) {
            res[@"statusBytes"] = statusBytesArr;
        }
        if (hostOsBytesArr) {
            res[@"hostOsBytes"] = hostOsBytesArr;
        }
        return m2r_strdup_ns(toJsonString(res));
    }
}

int m2r_ble_subscribe_layer(
    const char *device_id,
    uint8_t *out_initial_layer,
    uint8_t *out_has_status,
    uint8_t *out_has_encoder,
    uint8_t **out_status_buf,
    size_t *out_status_len,
    char **err_out) {
    @autoreleasepool {
        if (out_initial_layer) *out_initial_layer = 0;
        if (out_has_status) *out_has_status = 0;
        if (out_has_encoder) *out_has_encoder = 0;
        if (out_status_buf) *out_status_buf = NULL;
        if (out_status_len) *out_status_len = 0;

        M2RBleManager *mgr = [M2RBleManager shared];
        NSString *btErr = [mgr waitForPoweredOn:5.0];
        if (btErr) {
            m2r_set_err(err_out, btErr);
            return -1;
        }

        NSString *devId = device_id ? [NSString stringWithUTF8String:device_id] : @"";
        [mgr.opLock lock];
        CBPeripheral *p = [mgr findPeripheralByIdLocked:devId];
        NSString *connErr = nil;
        if (![mgr ensureConnectedAndDiscoveredLocked:p error:&connErr]) {
            [mgr.opLock unlock];
            m2r_set_err(err_out, connErr ?: @"BLE connect failed");
            return -1;
        }

        CBCharacteristic *layerCh = [mgr findCharacteristicLocked:kUuidM2rService charUuid:kUuidM2rLayerChar];
        if (!layerCh) {
            [mgr.opLock unlock];
            m2r_set_err(err_out, @"M2R layer notify characteristic not found");
            return -1;
        }

        NSData *initLayer = [mgr readCharacteristicSyncLocked:layerCh timeout:2.5 error:nil];
        if (initLayer && initLayer.length >= 1 && out_initial_layer) {
            const uint8_t *bytes = initLayer.bytes;
            *out_initial_layer = bytes[0] | (initLayer.length < 2 ? 0 : bytes[1] == 1 ? 0x80 : bytes[1] == 2 ? 0x40 : 0);
        }

        mgr.layerSubActive = YES;
        NSError *nErr = nil;
        if (![mgr setNotifySyncLocked:layerCh enabled:YES timeout:4.0 error:&nErr]) {
            mgr.layerSubActive = NO;
            [mgr.opLock unlock];
            m2r_set_err(err_out, [NSString stringWithFormat:@"Layer Notify enable failed: %@", nErr.localizedDescription ?: @"timeout"]);
            return -1;
        }

        CBCharacteristic *statusCh = [mgr findCharacteristicLocked:kUuidM2rService charUuid:kUuidM2rStatusChar];
        if (statusCh) {
            NSData *sdata = [mgr readCharacteristicSyncLocked:statusCh timeout:2.5 error:nil];
            if (sdata && sdata.length > 0 && out_status_buf && out_status_len) {
                uint8_t *copy = (uint8_t *)malloc(sdata.length);
                if (copy) {
                    memcpy(copy, sdata.bytes, sdata.length);
                    *out_status_buf = copy;
                    *out_status_len = sdata.length;
                }
            }
            if ([mgr setNotifySyncLocked:statusCh enabled:YES timeout:4.0 error:nil]) {
                if (out_has_status) *out_has_status = 1;
            }
        }

        CBCharacteristic *encCh = [mgr findCharacteristicLocked:kUuidM2rService charUuid:kUuidM2rEncoderChar];
        if (encCh && out_has_encoder) {
            *out_has_encoder = 1;
        }

        CBCharacteristic *hostOsCh = [mgr findCharacteristicLocked:kUuidM2rService charUuid:kUuidM2rHostOsChar];
        if (hostOsCh) {
            [mgr setNotifySyncLocked:hostOsCh enabled:YES timeout:4.0 error:nil];
        }

        [mgr.opLock unlock];
        return 0;
    }
}

/// レイヤー・ステータス・ホスト OS の購読が続いているか。切断されると 0 になる
int m2r_ble_layer_sub_active(void) {
    return [M2RBleManager shared].layerSubActive;
}

void m2r_ble_unsubscribe_layer(void) {
    @autoreleasepool {
        M2RBleManager *mgr = [M2RBleManager shared];
        mgr.layerSubActive = NO;
        [mgr.opLock lock];
        if (mgr.activePeripheral && mgr.activePeripheral.state == CBPeripheralStateConnected) {
            CBCharacteristic *layerCh = [mgr findCharacteristicLocked:kUuidM2rService charUuid:kUuidM2rLayerChar];
            CBCharacteristic *statusCh = [mgr findCharacteristicLocked:kUuidM2rService charUuid:kUuidM2rStatusChar];
            CBCharacteristic *hostOsCh = [mgr findCharacteristicLocked:kUuidM2rService charUuid:kUuidM2rHostOsChar];
            CBPeripheral *p = mgr.activePeripheral;
            dispatch_async(mgr.bleQueue, ^{
                if (layerCh) [p setNotifyValue:NO forCharacteristic:layerCh];
                if (statusCh) [p setNotifyValue:NO forCharacteristic:statusCh];
                if (hostOsCh) [p setNotifyValue:NO forCharacteristic:hostOsCh];
            });
        }
        [mgr.opLock unlock];
    }
}

int m2r_ble_read_char(
    const char *device_id,
    const char *service_uuid,
    const char *char_uuid,
    uint8_t **out_buf,
    size_t *out_len,
    char **err_out) {
    @autoreleasepool {
        if (out_buf) *out_buf = NULL;
        if (out_len) *out_len = 0;

        M2RBleManager *mgr = [M2RBleManager shared];
        NSString *btErr = [mgr waitForPoweredOn:5.0];
        if (btErr) {
            m2r_set_err(err_out, btErr);
            return -1;
        }

        NSString *devId = device_id ? [NSString stringWithUTF8String:device_id] : @"";
        NSString *svcStr = service_uuid ? [NSString stringWithUTF8String:service_uuid] : @"";
        NSString *chStr = char_uuid ? [NSString stringWithUTF8String:char_uuid] : @"";

        [mgr.opLock lock];
        CBPeripheral *p = [mgr findPeripheralByIdLocked:devId];
        NSString *connErr = nil;
        if (![mgr ensureConnectedAndDiscoveredLocked:p error:&connErr]) {
            [mgr.opLock unlock];
            m2r_set_err(err_out, connErr ?: @"BLE connect failed");
            return -1;
        }

        CBCharacteristic *ch = [mgr findCharacteristicLocked:svcStr charUuid:chStr];
        if (!ch) {
            [mgr.opLock unlock];
            m2r_set_err(err_out, @"対象の GATT キャラクタリスティックが見つかりません。");
            return -1;
        }

        NSError *rErr = nil;
        NSData *data = [mgr readCharacteristicSyncLocked:ch timeout:4.0 error:&rErr];
        [mgr.opLock unlock];

        if (!data || rErr) {
            m2r_set_err(err_out, [NSString stringWithFormat:@"GATT 読み取りに失敗しました: %@", rErr.localizedDescription ?: @"empty"]);
            return -1;
        }

        if (out_buf && out_len && data.length > 0) {
            uint8_t *copy = (uint8_t *)malloc(data.length);
            if (!copy) {
                m2r_set_err(err_out, @"Memory allocation failed");
                return -1;
            }
            memcpy(copy, data.bytes, data.length);
            *out_buf = copy;
            *out_len = data.length;
        }
        return 0;
    }
}

int m2r_ble_write_char(
    const char *device_id,
    const char *service_uuid,
    const char *char_uuid,
    const uint8_t *data,
    size_t len,
    char **err_out) {
    @autoreleasepool {
        M2RBleManager *mgr = [M2RBleManager shared];
        NSString *btErr = [mgr waitForPoweredOn:5.0];
        if (btErr) {
            m2r_set_err(err_out, btErr);
            return -1;
        }

        NSString *devId = device_id ? [NSString stringWithUTF8String:device_id] : @"";
        NSString *svcStr = service_uuid ? [NSString stringWithUTF8String:service_uuid] : @"";
        NSString *chStr = char_uuid ? [NSString stringWithUTF8String:char_uuid] : @"";
        NSData *payload = [NSData dataWithBytes:data length:len];

        [mgr.opLock lock];
        CBPeripheral *p = [mgr findPeripheralByIdLocked:devId];
        NSString *connErr = nil;
        if (![mgr ensureConnectedAndDiscoveredLocked:p error:&connErr]) {
            [mgr.opLock unlock];
            m2r_set_err(err_out, connErr ?: @"BLE connect failed");
            return -1;
        }

        CBCharacteristic *ch = [mgr findCharacteristicLocked:svcStr charUuid:chStr];
        if (!ch) {
            [mgr.opLock unlock];
            m2r_set_err(err_out, @"対象の GATT キャラクタリスティックが見つかりません。");
            return -1;
        }

        NSError *wErr = nil;
        BOOL ok = [mgr writeCharacteristicSyncLocked:ch data:payload timeout:5.0 error:&wErr];
        [mgr.opLock unlock];

        if (!ok) {
            m2r_set_err(err_out, [NSString stringWithFormat:@"GATT 書き込みに失敗しました: %@", wErr.localizedDescription ?: @"timeout"]);
            return -1;
        }
        return 0;
    }
}

int m2r_ble_subscribe_studio(const char *device_id, uint64_t session, char **err_out) {
    @autoreleasepool {
        M2RBleManager *mgr = [M2RBleManager shared];
        NSString *btErr = [mgr waitForPoweredOn:5.0];
        if (btErr) {
            m2r_set_err(err_out, btErr);
            return -1;
        }

        NSString *devId = device_id ? [NSString stringWithUTF8String:device_id] : @"";
        [mgr.opLock lock];
        CBPeripheral *p = [mgr findPeripheralByIdLocked:devId];
        NSString *connErr = nil;
        if (![mgr ensureConnectedAndDiscoveredLocked:p error:&connErr]) {
            [mgr.opLock unlock];
            m2r_set_err(err_out, connErr ?: @"BLE connect failed");
            return -1;
        }

        CBCharacteristic *rpcCh = [mgr findCharacteristicLocked:kUuidStudioService charUuid:kUuidStudioRpcChar];
        if (!rpcCh) {
            [mgr.opLock unlock];
            m2r_set_err(err_out, @"ZMK Studio サービスが見つかりません。CONFIG_ZMK_STUDIO=y のファームウェアを書き込んで再ペアリングしてください。");
            return -1;
        }

        mgr.studioSession = session;
        NSError *nErr = nil;
        BOOL ok = [mgr setNotifySyncLocked:rpcCh enabled:YES timeout:5.0 error:&nErr];
        if (!ok) {
            mgr.studioSession = 0;
            [mgr.opLock unlock];
            m2r_set_err(err_out, [NSString stringWithFormat:@"Studio Indicate 購読失敗: %@", nErr.localizedDescription ?: @"timeout"]);
            return -1;
        }

        [mgr.opLock unlock];
        return 0;
    }
}

/// Studio の要求を送る。再接続はせず、session の購読が失われていれば送らない
int m2r_ble_write_studio(uint64_t session, const uint8_t *data, size_t len, char **err_out) {
    @autoreleasepool {
        M2RBleManager *mgr = [M2RBleManager shared];
        if (![mgr lockForStudioSession:session]) {
            m2r_set_err(err_out, kStudioLinkLost);
            return -1;
        }
        CBCharacteristic *rpcCh = [mgr findCharacteristicLocked:kUuidStudioService charUuid:kUuidStudioRpcChar];
        NSError *wErr = nil;
        BOOL ok = [mgr writeCharacteristicSyncLocked:rpcCh
                                                data:[NSData dataWithBytes:data length:len]
                                             timeout:5.0
                                               error:&wErr];
        BOOL lost = !rpcCh || mgr.studioSession != session;
        [mgr.opLock unlock];

        if (!ok) {
            m2r_set_err(err_out, lost
                ? kStudioLinkLost
                : [NSString stringWithFormat:@"GATT 書き込みに失敗しました: %@", wErr.localizedDescription ?: @"timeout"]);
            return -1;
        }
        return 0;
    }
}

/// session の購読だけを解除する。切断済みか、新しいセッションに替わっていれば何もしない
void m2r_ble_unsubscribe_studio(uint64_t session) {
    @autoreleasepool {
        M2RBleManager *mgr = [M2RBleManager shared];
        if (![mgr lockForStudioSession:session]) return;
        mgr.studioSession = 0;
        if (mgr.activePeripheral && mgr.activePeripheral.state == CBPeripheralStateConnected) {
            CBCharacteristic *rpcCh = [mgr findCharacteristicLocked:kUuidStudioService charUuid:kUuidStudioRpcChar];
            CBPeripheral *p = mgr.activePeripheral;
            dispatch_async(mgr.bleQueue, ^{
                if (rpcCh) [p setNotifyValue:NO forCharacteristic:rpcCh];
            });
        }
        [mgr.opLock unlock];
    }
}
