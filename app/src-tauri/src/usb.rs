use crate::ble::{self, KeyboardStatus};
use serialport::{SerialPort, SerialPortType};
use std::{sync::Mutex, time::Duration};

struct Usb {
    port: Box<dyn SerialPort>,
    studio: Option<String>,
}
static USB: Mutex<Option<Usb>> = Mutex::new(None);

fn exchange(
    port: &mut (impl std::io::Read + std::io::Write + ?Sized),
    op: u8,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    if data.len() > 64 {
        return Err("USB request too long".into());
    }
    let mut request = vec![b'M', b'2', b'R', op, data.len() as u8];
    request.extend(data);
    port.write_all(&request).map_err(|e| e.to_string())?;
    let mut header = [0; 6];
    port.read_exact(&mut header)
        .map_err(|e| format!("USB 応答エラー {e}"))?;
    let n = u16::from_le_bytes([header[4], header[5]]) as usize;
    if header[..4] != request[..4] || n > 512 || (!data.is_empty() && n != 0) {
        return Err("M2R が USB 要求を拒否しました。接続先と設定を確認してください".into());
    }
    let mut bytes = vec![0; n];
    port.read_exact(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

pub fn select(enabled: bool) -> Result<(), String> {
    let mut guard = USB.lock().unwrap();
    *guard = None;
    if enabled {
        *guard = Some(discover()?);
    }
    Ok(())
}

fn discover() -> Result<Usb, String> {
    let ports: Vec<_> = serialport::available_ports().map_err(|e| e.to_string())?
        .into_iter().filter(|p| !p.port_name.starts_with("/dev/tty.") &&
            matches!(&p.port_type, SerialPortType::UsbPort(u) if u.vid == 0x1d50 && u.pid == 0x615e))
        .map(|p| p.port_name).collect();
    if ports.len() != 2 {
        return Err(
            "USB ライブ対応の右手側を1台だけ接続してください（ZMK のシリアルポートが2つ必要です）"
                .into(),
        );
    }
    for (idx, name) in ports.iter().enumerate() {
        let Ok(mut port) = open(name) else { continue };
        if let Ok(answer) = exchange(&mut *port, 0, &[]) {
            if answer.len() == 1 {
                return Ok(Usb {
                    port,
                    studio: (answer[0] == 1).then(|| ports[1 - idx].clone()),
                });
            }
        }
    }
    Err(
        "USB ライブ接続に失敗しました。右手側のファームウェアとポートの使用状況を確認してください"
            .into(),
    )
}

fn open(name: &str) -> Result<Box<dyn SerialPort>, String> {
    let mut port = serialport::new(name, 115200)
        .timeout(Duration::from_millis(1500))
        .open()
        .map_err(|e| e.to_string())?;
    port.write_data_terminal_ready(true)
        .map_err(|e| e.to_string())?;
    port.clear(serialport::ClearBuffer::Input)
        .map_err(|e| e.to_string())?;
    Ok(port)
}

// Do not switch the live-control port or the keyboard output. The dongle and
// the USB control port must report the same output and BT profile table.
pub fn studio_for_dongle(expected: &[u8]) -> Result<Box<dyn SerialPort>, String> {
    let mut usb = discover()?;
    if exchange(&mut *usb.port, 1, &[])? != expected {
        return Err("ドングルと USB の接続先が一致しません。右側の接続を確認してください".into());
    }
    open(usb.studio.as_deref().ok_or("右側の USB 接続では本体を編集できません")?)
}

pub fn studio_port() -> Result<Box<dyn SerialPort>, String> {
    let guard = USB.lock().unwrap();
    open(
        guard
            .as_ref()
            .and_then(|u| u.studio.as_deref())
            .ok_or("右側が USB で接続されていません")?,
    )
}

pub fn request(op: u8, data: &[u8]) -> Result<Vec<u8>, String> {
    let mut guard = USB.lock().unwrap();
    let usb = guard.as_mut().ok_or("USB 未接続")?;
    exchange(&mut *usb.port, op, data)
}

pub fn telemetry() -> Option<[u8; 4]> {
    let mut guard = USB.try_lock().ok()?;
    exchange(&mut *guard.as_mut()?.port, 5, &[]).ok()?.try_into().ok()
}

pub fn poll() -> Option<KeyboardStatus> {
    let mut guard = USB.lock().unwrap();
    let usb = guard.as_mut()?;
    let mut st = KeyboardStatus {
        device_id: "usb".into(),
        device_name: "M2R USB".into(),
        updated_at: ble::now_unix_sec(),
        ..Default::default()
    };
    let result = (|| -> Result<(), String> {
        st.transport_bt =
            ble::parse_transport_bt_full(&exchange(&mut *usb.port, 1, &[])?).ok_or("USB status")?;
        st.host_os =
            ble::parse_host_os_state(&exchange(&mut *usb.port, 3, &[])?).ok_or("USB host OS")?;
        st.connected = true;
        st.found = true;
        st.encoder_live_available = true;
        st.studio_available = usb.studio.is_some();
        // Older firmware rejects op 5; retain live editing without telemetry.
        if let Ok(bytes) = exchange(&mut *usb.port, 5, &[]) {
            if let [_, right, left, game] = bytes[..] {
                st.layer_notify_available = true;
                st.right_battery = (right <= 100).then_some(right);
                st.left_battery = (left <= 100).then_some(left);
                st.game_mode = game & 1 != 0;
                st.alternate_layout = game & 0x10 != 0;
            }
        }
        Ok(())
    })();
    if result.is_err() {
        // Switching radio modes reboots the right half. A dead CDC handle
        // must not mask the newly connected dongle or Bluetooth device.
        *guard = None;
        return None;
    }
    Some(st)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    #[test]
    fn usb_checks_opcode_and_reply_length() {
        for (reply, ok) in [
            (b"M2R\x02\x01\0a", true),
            (b"M2R\x03\x01\0a", false),
            (b"M2R\x02\xff\xffa", false),
            (b"M2R\x02\x02\0a", false),
        ] {
            let mut port = Cursor::new([vec![0; 5], reply.to_vec()].concat());
            assert_eq!(exchange(&mut port, 2, &[]).is_ok(), ok);
            assert_eq!(&port.get_ref()[..5], b"M2R\x02\0");
        }
    }
}
