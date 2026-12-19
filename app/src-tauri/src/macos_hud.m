#import <Foundation/Foundation.h>
#import <IOKit/hid/IOHIDLib.h>
#import <IOKit/hidsystem/IOHIDLib.h>

// アプリの起動中はメインスレッドで F24 のみを監視します。
static IOHIDManagerRef manager;
static void (*onChange)(uintptr_t, bool);

static void input(void *context, IOReturn result, void *sender, IOHIDValueRef value) {
    (void)context;
    (void)sender;
    if (result != kIOReturnSuccess || !value) return;
    IOHIDElementRef element = IOHIDValueGetElement(value);
    if (IOHIDElementGetUsagePage(element) != kHIDPage_KeyboardOrKeypad ||
        IOHIDElementGetUsage(element) != kHIDUsage_KeyboardF24) return;
    onChange((uintptr_t)IOHIDElementGetDevice(element), IOHIDValueGetIntegerValue(value) != 0);
}

static void removed(void *context, IOReturn result, void *sender, IOHIDDeviceRef device) {
    (void)context;
    (void)result;
    (void)sender;
    onChange((uintptr_t)device, false);
}

bool m2r_start_hud(void (*callback)(uintptr_t, bool)) {
    if (@available(macOS 10.15, *)) {
        if (IOHIDCheckAccess(kIOHIDRequestTypeListenEvent) == kIOHIDAccessTypeUnknown)
            IOHIDRequestAccess(kIOHIDRequestTypeListenEvent);
        if (IOHIDCheckAccess(kIOHIDRequestTypeListenEvent) != kIOHIDAccessTypeGranted)
            return false;
    }
    manager = IOHIDManagerCreate(kCFAllocatorDefault, kIOHIDOptionsTypeNone);
    if (!manager) return false;
    onChange = callback;
    IOHIDManagerSetDeviceMatching(manager, (__bridge CFDictionaryRef)@{
        @kIOHIDDeviceUsagePageKey: @(kHIDPage_GenericDesktop),
        @kIOHIDDeviceUsageKey: @(kHIDUsage_GD_Keyboard)
    });
    IOHIDManagerSetInputValueMatching(manager, (__bridge CFDictionaryRef)@{
        @kIOHIDElementUsagePageKey: @(kHIDPage_KeyboardOrKeypad),
        @kIOHIDElementUsageKey: @(kHIDUsage_KeyboardF24)
    });
    IOHIDManagerRegisterInputValueCallback(manager, input, NULL);
    IOHIDManagerRegisterDeviceRemovalCallback(manager, removed, NULL);
    IOHIDManagerScheduleWithRunLoop(manager, CFRunLoopGetMain(), kCFRunLoopCommonModes);
    IOReturn result = IOHIDManagerOpen(manager, kIOHIDOptionsTypeNone);
    if (result != kIOReturnSuccess) NSLog(@"M2R HUD: IOHIDManagerOpen 0x%x", result);
    return result == kIOReturnSuccess;
}
