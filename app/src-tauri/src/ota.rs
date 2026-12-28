//! 左右のファームウェアの無線更新。UF2 の検査、2.4GHz ドングル経由の送信、進み具合の計算を行う。
//! 受信側は firmware/zmk-config/m2r-rf/core/rf_ota.c、中継はドングルの feature report 8。
//! Bluetooth での更新 (dfu.py) も、UF2 の検査と進み具合の計算はここを使う。

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const LEFT: u8 = 1;
pub const RIGHT: u8 = 2;
const APP: u32 = 0x27000;
/// アプリ領域の半分。動作中のアプリと受信した内容を、別々の半分に置く
const SLOT: usize = 0x62000;
const PAGE: usize = 0x1000;
const CHUNK: usize = 24;
/// 受領を待たずに送る数。受信側のキュー (32) より少なくする
const WINDOW: usize = 24;
const PROTO: u8 = 1;
/// 動作中のアプリの SHA-256 を聞き直す間隔
const DIGEST_EVERY: Duration = Duration::from_secs(4);
const MIN_BATTERY: u8 = 20;
/// 進まないまま、この時間が過ぎたら止める
const STALL: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 15 });
const MAGIC: [u8; 16] = *b"M2R-OTA-TAG\x9d\x31\xc7\x5e\xa2";
pub const CANCELLED: &str = "更新を中止しました。元のファームウェアのまま使えます。";

pub fn side_id(side: &str) -> Result<u8, String> {
    match side {
        "left" => Ok(LEFT),
        "right" => Ok(RIGHT),
        _ => Err(format!("左右の指定が不正です: {side}")),
    }
}

pub fn side_name(side: u8) -> &'static str {
    if side == LEFT { "左" } else { "右" }
}

// ---------- UF2 の検査 ----------

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// XIAO nRF52840 のアプリ領域 (0x27000 から) へ連続して書く UF2 だけを受け付け、内容を取り出す
pub fn parse_uf2(raw: &[u8]) -> Result<Vec<u8>, String> {
    let count = raw.len() / 512;
    if count == 0 || raw.len() % 512 != 0 || count * 256 > 0xc5000 {
        return Err("UF2 ファイルの大きさが正しくありません".into());
    }
    let mut image = Vec::with_capacity(count * 256);
    for (i, b) in raw.chunks_exact(512).enumerate() {
        let want = [0x0a324655, 0x9e5d5157, 0x2000, APP + i as u32 * 256, 256, i as u32,
                    count as u32, 0xada52840];
        if (0..8).any(|k| le32(b, k * 4) != want[k]) || le32(b, 508) != 0x0ab16f30 {
            return Err(format!("M2R の左右用の UF2 ではありません ({} 番目のブロック)", i + 1));
        }
        image.extend_from_slice(&b[32..288]);
    }
    let (stack, reset) = (le32(&image, 0), le32(&image, 4));
    if stack <= 0x2000_0000 || stack > 0x2004_0000 || reset & 1 == 0 || reset <= APP
        || reset >= APP + image.len() as u32
    {
        return Err("UF2 の内容が、XIAO で動くファームウェアではありません".into());
    }
    Ok(image)
}

/// 埋め込まれた判別情報から左右を読む。2.4GHz での更新に対応していなければ `None`
pub fn image_side(image: &[u8]) -> Option<u8> {
    (0..image.len().saturating_sub(23)).step_by(4).find_map(|i| {
        let t = &image[i..i + 24];
        (t[..16] == MAGIC && t[16] >= PROTO && matches!(t[17], LEFT | RIGHT) && le32(t, 20) == APP)
            .then_some(t[17])
    })
}

/// 書き込む前の検査。`wireless` は 2.4GHz での更新
pub fn check(image: &[u8], side: u8, wireless: bool) -> Result<(), String> {
    match image_side(image) {
        Some(s) if s != side => Err(format!(
            "選んだファイルは{}用です。{}には書き込みません。", side_name(s), side_name(side))),
        None if wireless => Err("選んだファイルは、2.4GHz での更新に対応していません。新しいファームウェアをビルドするか、新しい Release のファイルを選んでください。".into()),
        _ if wireless && image.len() > SLOT => Err(describe(2).into()),
        _ => Ok(()),
    }
}

fn describe(err: u8) -> &'static str {
    match err {
        1 => "左右が違うファームウェアなので、受け付けませんでした。",
        2 => "ファームウェアが大きすぎるため、2.4GHz では更新できません。USB で書き込んでください。",
        3 => "受信した内容が、XIAO で動くファームウェアではありません。",
        4 => "2.4GHz での更新に対応していないファームウェアなので、受け付けませんでした。",
        5 => "受信した内容が元のファイルと一致しません。もう一度更新してください。",
        6 => "フラッシュへの書き込みに失敗しました。もう一度更新し、同じ結果なら USB で書き込んでください。",
        7 => "電池の残量が少ないため、入れ替えません。USB で給電するか、充電してからやり直してください。",
        8 => "ブートローダーの設定により、2.4GHz では入れ替えられません。Bluetooth で更新するか、リセットを 2 回押して USB (UF2) で書き込んでください。次からは 2.4GHz で更新できます。",
        9 => "動作中のファームウェアが大きすぎるため、2.4GHz では更新できません。USB で書き込んでください。",
        _ => "原因の分からないエラーです。左右と Console の版をそろえてください。",
    }
}

// ---------- 進み具合 ----------

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// "rf" または "ota"
    pub method: String,
    pub side: String,
    /// prepare / search / reboot / connect / erase / transfer / verify / swap / reconnect / done / failed
    pub phase: String,
    pub done: u32,
    pub total: u32,
    pub bytes_per_sec: Option<u32>,
    pub eta_sec: Option<u32>,
    pub cancellable: bool,
    /// 待ち受け中の AdaDFU へ、もう一度送れる
    pub retry: bool,
    pub message: String,
}

pub struct Tracker<F: FnMut(&Progress)> {
    emit: F,
    pub now: Progress,
    since: (Instant, u32),
    emitted: Instant,
}

impl<F: FnMut(&Progress)> Tracker<F> {
    pub fn new(method: &str, side: &str, emit: F) -> Self {
        let now = Progress { method: method.into(), side: side.into(), ..Default::default() };
        Self { emit, now, since: (Instant::now(), 0), emitted: Instant::now() }
    }

    pub fn update(&mut self, phase: &str, done: u32, total: u32) {
        let changed = phase != self.now.phase;
        if changed {
            self.since = (Instant::now(), done);
            self.now.phase = phase.into();
        }
        (self.now.done, self.now.total) = (done, total);
        let sec = self.since.0.elapsed().as_secs_f64();
        let sent = done.saturating_sub(self.since.1);
        let rate = (phase == "transfer" && sec >= 1.0 && sent > 0).then(|| sent as f64 / sec);
        self.now.bytes_per_sec = rate.map(|r| r as u32);
        self.now.eta_sec = rate.map(|r| (total.saturating_sub(done) as f64 / r).ceil() as u32);
        // Bluetooth では、消去を始めると元のファームウェアに戻れない
        self.now.cancellable = matches!(phase, "prepare" | "search" | "reboot" | "connect")
            || self.now.method == "rf" && matches!(phase, "erase" | "transfer" | "verify");
        if changed || self.emitted.elapsed() >= Duration::from_millis(150) {
            self.emitted = Instant::now();
            (self.emit)(&self.now);
        }
    }

    pub fn finish(&mut self, result: &Result<(), String>, retry: bool) {
        self.now.phase = if result.is_ok() { "done" } else { "failed" }.into();
        self.now.message = result.as_ref().err().cloned().unwrap_or_default();
        self.now.retry = retry;
        self.now.cancellable = false;
        (self.now.bytes_per_sec, self.now.eta_sec) = (None, None);
        (self.emit)(&self.now);
    }
}

// ---------- 2.4GHz での更新 ----------

/// ドングルの feature report 8 の内容
#[derive(Debug, Clone, Default)]
pub struct Relay {
    /// 送り先が、いまドングルとつながっているか
    pub up: bool,
    /// 送り先からの状態を受け取った回数
    pub count: u8,
    pub record: Vec<u8>,
}

pub trait Link {
    /// 送信待ちが多いか、つながっていなければ false。後で送り直す
    fn send(&mut self, record: &[u8]) -> bool;
    /// 読めなければ None
    fn read(&mut self) -> Option<Relay>;
}

const POLL: u8 = 1;
const BEGIN: u8 = 2;
const BEGIN2: u8 = 3;
const DATA: u8 = 4;
const SWAP: u8 = 5;
const ABORT: u8 = 6;
const DIGEST: u8 = 7;

const IDLE: u8 = 0;
const ERASING: u8 = 1;
const RECEIVING: u8 = 2;
const VERIFYING: u8 = 3;
const READY: u8 = 4;
const SWAPPING: u8 = 5;
const FAILED: u8 = 6;

/// 左右から届く状態 (rf_ota.h の struct rf_ota_state)
#[derive(Debug, Clone, Copy, Default)]
struct State {
    proto: u8,
    session: u8,
    phase: u8,
    err: u8,
    battery: u8,
    blocked: u8,
    next: usize,
    work: u32,
    up_ms: u32,
}

struct Remote<'a> {
    link: &'a mut dyn Link,
    session: u8,
    count: Option<u8>,
    up: bool,
    state: State,
    digest: Option<[u8; 16]>,
}

impl Remote<'_> {
    fn send(&mut self, op: u8, body: &[u8]) -> bool {
        let mut b = vec![op, self.session];
        b.extend_from_slice(body);
        self.link.send(&b)
    }

    /// 新しい状態が届いていれば true
    fn read(&mut self) -> bool {
        let Some(r) = self.link.read() else {
            self.up = false;
            return false;
        };
        self.up = r.up;
        let first = self.count.is_none();
        if self.count.replace(r.count) == Some(r.count) || first {
            return false; // 前回の更新の残りは使わない
        }
        let b = &r.record;
        if b.len() == 20 && b[0] == 1 {
            self.state = State {
                proto: b[1], session: b[2], phase: b[3], err: b[4], battery: b[6], blocked: b[7],
                next: u16::from_le_bytes([b[12], b[13]]) as usize,
                work: u16::from_le_bytes([b[14], b[15]]) as u32,
                up_ms: le32(b, 16),
            };
            return true;
        }
        if b.len() == 22 && b[0] == 2 && b[1] == self.session {
            self.digest = b[6..22].try_into().ok();
            return true;
        }
        false
    }

    /// `every` ごとに `ask` を送り、`ok` になるまで待つ
    fn wait(&mut self, limit: Duration, every: Duration, cancel: &AtomicBool,
            mut ask: impl FnMut(&mut Self), ok: impl Fn(&Self) -> bool) -> Result<bool, String> {
        let start = Instant::now();
        let mut asked: Option<Instant> = None;
        while start.elapsed() < limit {
            if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED.into());
            }
            if asked.is_none_or(|t| t.elapsed() >= every) {
                ask(self);
                asked = Some(Instant::now());
            }
            if self.read() && ok(self) {
                return Ok(true);
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        Ok(false)
    }
}

/// 送信・検証・入れ替えを行い、新しいファームウェアで動いていることを確かめて終わる
pub fn update_over_dongle(link: &mut dyn Link, image: &[u8], side: u8, session: u8,
                          cancel: &AtomicBool, step: &mut dyn FnMut(&str, u32, u32),
) -> Result<(), String> {
    let name = side_name(side);
    let size = image.len() as u32;
    let sha: [u8; 32] = Sha256::digest(image).into();
    let mut r = Remote { link, session, count: None, up: false, state: State::default(), digest: None };

    step("connect", 0, 0);
    r.read();
    if !r.up {
        return Err(format!("{name}がドングルにつながっていません。キーを押して接続を確かめてください。"));
    }
    let sec = Duration::from_secs;
    let ms = Duration::from_millis;
    if !r.wait(sec(3), ms(300), cancel, |r| { r.send(POLL, &[]); }, |r| r.state.proto != 0)? {
        return Err(format!("{name}のファームウェアは、2.4GHz での更新に対応していません。リセットを 2 回押し、USB で 1 回書き込んでください。次からは無線で更新できます。"));
    }
    if r.state.proto != PROTO {
        return Err("左右のファームウェアと Console の版が合いません。Console を更新してください。".into());
    }
    if r.state.blocked != 0 {
        return Err(describe(r.state.blocked).into());
    }
    if r.state.battery < MIN_BATTERY {
        return Err(describe(7).into());
    }
    if r.state.session == r.session {
        r.session = r.session.wrapping_add(1);
    }

    let mut head = vec![side, 0];
    head.extend_from_slice(&size.to_le_bytes());
    head.extend_from_slice(&sha[..16]);
    let begun = r.wait(sec(5), ms(700), cancel, |r| {
        r.send(BEGIN, &head);
        r.send(BEGIN2, &sha[16..]);
    }, |r| r.state.session == r.session && r.state.phase != IDLE)?;
    if !begun {
        return Err(format!("{name}が更新の開始に応答しません。もう一度始めてください。"));
    }
    transfer(&mut r, image, cancel, step)?;

    // ここから先は中止できない
    let swapped_at = Instant::now();
    step("swap", 0, 0);
    let never = AtomicBool::new(false);
    let mut down = false;
    while !down && r.state.phase != SWAPPING {
        if swapped_at.elapsed() > sec(5) {
            return Err(format!("{name}が入れ替えの要求に応答しません。元のファームウェアのままです。"));
        }
        r.send(SWAP, &[]);
        r.wait(ms(500), sec(9), &never, |_| {}, |_| true)?;
        if r.state.phase == FAILED || r.state.phase == READY && r.state.err != 0 {
            return Err(describe(r.state.err).into());
        }
        down = !r.up;
    }

    // 消去とコピーに 1 ページ約 130ms かかる見込み。その後の起動と再接続を待つ
    let expected = ms((image.len().div_ceil(PAGE) * 130) as u64);
    let mut rebooted = false;
    r.digest = None;
    let mut asked = Instant::now();
    let mut digest_asked = false;
    while swapped_at.elapsed() < expected + sec(60) {
        step(if swapped_at.elapsed() < expected { "swap" } else { "reconnect" }, 0, 0);
        if r.read() {
            // 入れ替えの要求より後に起動していれば、再起動した後の返事
            rebooted |= r.state.up_ms < swapped_at.elapsed().as_millis() as u32 + 1000;
            match r.digest.take() {
                Some(d) if rebooted && d == sha[..16] => return Ok(()),
                Some(_) if rebooted => {
                    return Err(format!("{name}は再起動しましたが、新しいファームウェアで動いていません。もう一度更新してください。"));
                }
                _ => {}
            }
        }
        // SHA-256 の計算には 1 秒ほどかかる。v0.18.0 より前の試作版は、計算中に聞かれると最初からやり直す
        if r.up && asked.elapsed() > if digest_asked { DIGEST_EVERY } else { ms(500) } {
            asked = Instant::now();
            digest_asked = rebooted;
            // ドングルは最後の返事だけを残すので、1 つずつ聞く
            if rebooted {
                r.send(DIGEST, &size.to_le_bytes());
            } else {
                r.send(POLL, &[]);
            }
        }
        std::thread::sleep(ms(20));
    }
    if rebooted {
        return Err(format!("{name}は再起動して動いていますが、新しいファームウェアかどうかを確認できませんでした。もう一度更新してください。"));
    }
    Err(format!("{name}の再接続を確認できませんでした。リセットを 1 回押してください。それでも動かなければ、リセットを 2 回押し、USB で書き込んでください。"))
}

fn transfer(r: &mut Remote, image: &[u8], cancel: &AtomicBool,
            step: &mut dyn FnMut(&str, u32, u32)) -> Result<(), String> {
    let size = image.len() as u32;
    let total = image.len().div_ceil(CHUNK);
    let pages = image.len().div_ceil(PAGE) as u32;
    let ms = Duration::from_millis;
    let mut sent = r.state.next;
    let mut at = (0, 0, 0);
    let mut moved = Instant::now(); // 最後に進んだ時刻
    let mut asked = Instant::now();

    loop {
        if cancel.load(Ordering::Relaxed) {
            r.send(ABORT, &[]);
            return Err(CANCELLED.into());
        }
        let s = r.state;
        if s.session != r.session {
            return Err("更新の途中で再起動したため、中止しました。元のファームウェアのままです。もう一度始めてください。".into());
        }
        if at != (s.phase, s.next, s.work) {
            at = (s.phase, s.next, s.work);
            moved = Instant::now();
        }
        if moved.elapsed() > STALL {
            return Err("無線が途切れました。元のファームウェアのまま動いています。もう一度始めると、続きから送ります。".into());
        }
        let mut pause = ms(3);
        match s.phase {
            ERASING => step("erase", s.work, pages),
            VERIFYING => step("verify", s.work, pages),
            READY => return Ok(()),
            FAILED => return Err(describe(s.err).into()),
            RECEIVING => {
                step("transfer", ((s.next * CHUNK) as u32).min(size), size);
                if sent < total && sent < s.next + WINDOW {
                    let from = sent * CHUNK;
                    let mut b = (sent as u16).to_le_bytes().to_vec();
                    b.extend_from_slice(&image[from..(from + CHUNK).min(image.len())]);
                    if r.send(DATA, &b) {
                        sent += 1;
                        if sent % 4 != 0 {
                            continue;
                        }
                        pause = Duration::ZERO;
                    }
                }
                if moved.elapsed() > ms(200) && asked.elapsed() > ms(200) {
                    // 進まないので、次に必要な位置を聞いて送り直す
                    r.wait(ms(200), Duration::from_secs(9), cancel, |r| { r.send(POLL, &[]); }, |_| true)?;
                    sent = r.state.next;
                    asked = Instant::now();
                    continue;
                }
            }
            _ => return Err("更新が中止されました。もう一度始めてください。".into()),
        }
        if s.phase != RECEIVING && asked.elapsed() > ms(250) {
            asked = Instant::now();
            r.send(POLL, &[]);
        }
        r.read();
        if !pause.is_zero() {
            std::thread::sleep(pause);
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub struct Dongle {
    device: Option<hidapi::HidDevice>,
    side: u8,
    opened: Instant,
}

#[cfg(any(windows, target_os = "macos"))]
impl Dongle {
    pub fn open(side: u8) -> Result<Self, String> {
        let device = crate::dongle::open_device()
            .ok_or("ドングルが見つかりません。この PC に挿してください。")?;
        let mut link = Self { device: Some(device), side, opened: Instant::now() };
        link.read().ok_or("ドングルのファームウェアが、2.4GHz での更新に対応していません。先にドングルを更新してください。")?;
        Ok(link)
    }
}

#[cfg(any(windows, target_os = "macos"))]
impl Link for Dongle {
    fn send(&mut self, record: &[u8]) -> bool {
        let mut b = [0u8; 45];
        (b[0], b[1], b[2]) = (8, self.side, record.len() as u8);
        b[3..3 + record.len()].copy_from_slice(record);
        self.device.as_ref().is_some_and(|d| d.send_feature_report(&b).is_ok())
    }

    fn read(&mut self) -> Option<Relay> {
        if self.device.is_none() {
            // 挿し直したときのために、1 秒ごとに探す
            if self.opened.elapsed() < Duration::from_secs(1) {
                return None;
            }
            self.opened = Instant::now();
            self.device = crate::dongle::open_device();
        }
        let mut b = [0u8; 45];
        b[0] = 8;
        let ok = self.device.as_ref()?.get_feature_report(&mut b).is_ok_and(|n| n >= 6);
        if !ok || b[0] != 8 || b[1] != 1 || b[5] as usize > b.len() - 6 {
            self.device = None;
            return None;
        }
        let record = if b[3] == self.side { b[6..6 + b[5] as usize].to_vec() } else { vec![] };
        Some(Relay { up: b[2] & self.side != 0, count: b[4], record })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(len: usize, side: u8) -> Vec<u8> {
        let mut b: Vec<u8> = (0..len).map(|i| (i * 7 + i / 251) as u8).collect();
        b[..4].copy_from_slice(&0x2000_8000u32.to_le_bytes());
        b[4..8].copy_from_slice(&(APP + 0x101).to_le_bytes());
        // rf_ota.c の検査で使う magic (情報の本体ではない) が前にあっても、読み飛ばす
        b[0x100..0x110].copy_from_slice(&MAGIC);
        b[0x110..0x118].fill(0);
        b[0x200..0x210].copy_from_slice(&MAGIC);
        b[0x210..0x214].copy_from_slice(&[PROTO, side, 0, 0]);
        b[0x214..0x218].copy_from_slice(&APP.to_le_bytes());
        b
    }

    fn uf2(image: &[u8]) -> Vec<u8> {
        let count = image.len().div_ceil(256) as u32;
        let mut out = vec![];
        for (i, c) in image.chunks(256).enumerate() {
            let mut b = [0u8; 512];
            for (k, v) in [0x0a324655u32, 0x9e5d5157, 0x2000, APP + i as u32 * 256, 256, i as u32,
                           count, 0xada52840].iter().enumerate() {
                b[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
            b[32..32 + c.len()].copy_from_slice(c);
            b[508..].copy_from_slice(&0x0ab16f30u32.to_le_bytes());
            out.extend_from_slice(&b);
        }
        out
    }

    /// 左右とドングルの代わり。rf_ota.c と同じ順序の決まりで動く
    struct Fake {
        side: u8,
        state: State,
        want: Vec<u8>,
        begun: bool,
        got: Vec<u8>,
        running: Vec<u8>,
        size: usize,
        relay: Relay,
        sends: usize,
        lose_every: usize,
        answers: bool,
        keeps_old: bool,
        corrupt: bool,
        cut_at: usize,
        swap_done: Option<Instant>,
        booted: Instant,
        /// 計算中の SHA-256 の返事と、返す時刻
        digest: Option<(Instant, Vec<u8>)>,
    }

    impl Fake {
        fn new(side: u8) -> Self {
            Fake {
                side, want: vec![], begun: false, got: vec![], running: vec![1; 0x1000], size: 0,
                state: State { proto: 1, battery: 80, ..Default::default() },
                relay: Relay { up: true, count: 250, record: vec![1; 20] },
                sends: 0, lose_every: 0, answers: true, keeps_old: false, corrupt: false, cut_at: 0,
                swap_done: None, booted: Instant::now() - Duration::from_secs(100), digest: None,
            }
        }
        fn reply(&mut self) {
            let s = self.state;
            let mut b = vec![1, s.proto, s.session, s.phase, s.err, self.side, s.battery, s.blocked];
            b.extend_from_slice(&(self.size as u32).to_le_bytes());
            b.extend_from_slice(&(s.next as u16).to_le_bytes());
            b.extend_from_slice(&(s.work as u16).to_le_bytes());
            b.extend_from_slice(&(self.booted.elapsed().as_millis() as u32).to_le_bytes());
            self.push(b);
        }
        fn push(&mut self, b: Vec<u8>) {
            if self.answers {
                self.relay.record = b;
                self.relay.count = self.relay.count.wrapping_add(1);
            }
        }
    }

    impl Link for Fake {
        fn send(&mut self, b: &[u8]) -> bool {
            self.sends += 1;
            if !self.relay.up || self.sends % 13 == 0 {
                return false; // 送信待ちが多い
            }
            let (op, d) = (b[0], &b[2..]);
            match op {
                POLL => self.reply(),
                BEGIN => {
                    self.size = le32(d, 2) as usize;
                    self.want = d[6..22].to_vec();
                    self.begun = true;
                    self.state.err = (d[0] != self.side) as u8;
                }
                // 前半が届いていなければ、rf_ota.c と同じく読み飛ばす
                BEGIN2 if self.begun => {
                    self.begun = false;
                    self.want.extend_from_slice(d);
                    self.state.session = b[1];
                    if self.state.err != 0 {
                        self.state.phase = FAILED;
                    } else if self.state.phase != RECEIVING {
                        self.got.clear();
                        (self.state.phase, self.state.next, self.state.work) = (ERASING, 0, 0);
                    }
                    self.reply();
                }
                _ if b[1] != self.state.session && op != DIGEST => {}
                DATA if self.state.phase == RECEIVING => {
                    let i = u16::from_le_bytes([d[0], d[1]]) as usize;
                    if self.lose_every != 0 && self.sends % self.lose_every == 0 || i != self.state.next {
                        return true; // 途中で失われた、または抜けの後のデータ
                    }
                    self.got.extend_from_slice(&d[2..]);
                    self.state.next += 1;
                    if self.cut_at != 0 && self.state.next == self.cut_at {
                        self.relay.up = false;
                    }
                    if self.got.len() == self.size {
                        let mut got = self.got.clone();
                        got[0x300] ^= self.corrupt as u8;
                        let ok = Sha256::digest(&got).as_slice() == self.want;
                        self.state.phase = if ok { READY } else { FAILED };
                        self.state.err = if ok { 0 } else { 5 };
                    }
                    if self.state.next % 8 == 0 || self.state.phase != RECEIVING {
                        self.reply();
                    }
                }
                SWAP => {
                    self.state.phase = SWAPPING;
                    self.reply();
                    self.swap_done = Some(Instant::now() + Duration::from_millis(100));
                }
                ABORT => {
                    self.state.phase = IDLE;
                    self.reply();
                }
                DIGEST => {
                    let mut r = vec![2, b[1]];
                    r.extend_from_slice(d);
                    let n = (le32(d, 0) as usize).min(self.running.len());
                    r.extend_from_slice(&Sha256::digest(&self.running[..n])[..16]);
                    // 実機と同じく時間がかかり、途中で聞かれると最初からやり直す
                    self.digest = Some((Instant::now() + Duration::from_millis(900), r));
                }
                _ => {}
            }
            true
        }
        fn read(&mut self) -> Option<Relay> {
            if self.state.phase == ERASING {
                self.state.work += 1;
                if self.state.work as usize >= self.size.div_ceil(PAGE) {
                    self.state.phase = RECEIVING;
                }
                self.reply();
            }
            if self.digest.as_ref().is_some_and(|(t, _)| Instant::now() > *t) {
                let (_, r) = self.digest.take().unwrap();
                self.push(r);
            }
            if let Some(t) = self.swap_done {
                self.relay.up = Instant::now() > t;
                if self.relay.up {
                    self.swap_done = None;
                    self.booted = Instant::now();
                    self.state = State { proto: 1, battery: 80, ..Default::default() };
                    if !self.keeps_old {
                        self.running = self.got.clone();
                    }
                }
            }
            Some(self.relay.clone())
        }
    }

    fn update(f: &mut Fake, image: &[u8], side: u8) -> (Result<(), String>, Vec<String>) {
        let mut phases: Vec<String> = vec![];
        let cancel = AtomicBool::new(false);
        let result = update_over_dongle(f, image, side, 7, &cancel, &mut |p, done, total| {
            assert!(done <= total);
            if phases.last().is_none_or(|l| l != p) {
                phases.push(p.into());
            }
        });
        (result, phases)
    }

    #[test]
    fn uf2_is_checked_before_sending() {
        let left = image(0x2000, LEFT);
        assert_eq!(parse_uf2(&uf2(&left)).unwrap(), left);
        assert_eq!(image_side(&left), Some(LEFT));
        assert!(check(&left, LEFT, true).is_ok());
        assert!(check(&left, RIGHT, true).unwrap_err().contains("左用"));
        assert!(check(&left, RIGHT, false).is_err());
        let mut old = left.clone();
        old[0x210] = 0; // 判別情報なし
        assert!(check(&old, LEFT, true).is_err());
        assert!(check(&old, LEFT, false).is_ok());
        assert!(check(&image(SLOT + 256, LEFT), LEFT, true).unwrap_err().contains("大きすぎる"));

        let good = uf2(&left);
        assert!(parse_uf2(&good[..good.len() - 1]).is_err());
        assert!(parse_uf2(&good[512..]).is_err());
        for at in [0, 8, 12, 28, 508] {
            let mut bad = good.clone();
            bad[at] ^= 1;
            assert!(parse_uf2(&bad).is_err(), "{at}");
        }
        assert!(parse_uf2(&[]).is_err());
    }

    #[test]
    fn update_finishes_only_on_the_new_firmware() {
        let img = image(0x5000, RIGHT);
        for lose in [0, 97] {
            let mut f = Fake::new(RIGHT);
            f.lose_every = lose;
            let (result, phases) = update(&mut f, &img, RIGHT);
            result.unwrap();
            assert_eq!(f.running, img);
            assert_eq!(phases, ["connect", "erase", "transfer", "swap", "reconnect"]
                .into_iter().filter(|p| phases.iter().any(|x| x == p)).collect::<Vec<_>>());
        }
        let mut f = Fake::new(RIGHT);
        f.keeps_old = true;
        assert!(update(&mut f, &img, RIGHT).0.unwrap_err().contains("新しいファームウェアで動いていません"));
    }

    #[test]
    fn update_reports_why_it_stopped() {
        let img = image(0x2000, LEFT);
        let fails = |f: &mut Fake, text: &str| {
            let e = update(f, &img, LEFT).0.unwrap_err();
            assert!(e.contains(text), "{e}");
            assert_ne!(f.running, img);
        };
        let mut f = Fake::new(LEFT);
        f.answers = false;
        fails(&mut f, "対応していません");
        f = Fake::new(LEFT);
        f.relay.up = false;
        fails(&mut f, "つながっていません");
        f = Fake::new(LEFT);
        f.state.battery = 19;
        fails(&mut f, "電池");
        f = Fake::new(LEFT);
        f.state.blocked = 8;
        fails(&mut f, "UF2");
        f = Fake::new(RIGHT);
        fails(&mut f, "左右が違う");
        f = Fake::new(LEFT);
        f.corrupt = true;
        fails(&mut f, "一致しません");
    }

    #[test]
    fn interrupted_update_resumes() {
        let img = image(0x2000, LEFT);
        let mut f = Fake::new(LEFT);
        f.cut_at = 100;
        assert!(update(&mut f, &img, LEFT).0.unwrap_err().contains("途切れ"));
        (f.cut_at, f.relay.up) = (0, true);
        update(&mut f, &img, LEFT).0.unwrap();
        assert_eq!(f.running, img);
    }

    #[test]
    fn cancel_keeps_the_old_firmware() {
        let img = image(0x5000, LEFT);
        let mut f = Fake::new(LEFT);
        let cancel = AtomicBool::new(false);
        let e = update_over_dongle(&mut f, &img, LEFT, 7, &cancel, &mut |p, done, _| {
            if p == "transfer" && done > 1000 {
                cancel.store(true, Ordering::Relaxed);
            }
        }).unwrap_err();
        assert_eq!(e, CANCELLED);
        assert_ne!(f.running, img);
    }

    #[test]
    fn progress_shows_speed_and_what_can_be_cancelled() {
        let mut seen = vec![];
        let mut t = Tracker::new("ota", "left", |p: &Progress| seen.push(p.clone()));
        t.update("connect", 0, 0);
        t.update("transfer", 1000, 5000);
        t.since.0 -= Duration::from_secs(2);
        t.emitted -= Duration::from_secs(1);
        t.update("transfer", 3000, 5000);
        t.finish(&Err("x".into()), true);
        assert!(seen[0].cancellable && !seen[1].cancellable);
        assert_eq!(seen[1].bytes_per_sec, None);
        assert!((900..=1000).contains(&seen[2].bytes_per_sec.unwrap()));
        assert!((2..=3).contains(&seen[2].eta_sec.unwrap()));
        assert!(seen[3].retry && seen[3].phase == "failed" && seen[3].message == "x");
    }

    /// 手動確認用: 環境変数 M2R_UF2 のファイルを検査し、左右を表示する
    #[test]
    #[ignore]
    fn inspect_real_uf2() {
        for path in std::env::var("M2R_UF2").expect("M2R_UF2").split(';') {
            let image = parse_uf2(&std::fs::read(path).unwrap()).unwrap();
            println!("{path}: {} バイト、左右 {:?}", image.len(), image_side(&image).map(side_name));
        }
    }
}
