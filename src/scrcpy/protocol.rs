//! Giao thức nhị phân chuẩn Scrcpy v3.1 (Video Stream + Control Injection + Device Messages)
#![allow(dead_code)]

use bytes::{BufMut, BytesMut};

// =============================================================================
// Scrcpy v3.1 Control Message Type IDs (khớp 100% ControlMessage.java)
// =============================================================================
pub const TYPE_INJECT_KEYCODE: u8 = 0;
pub const TYPE_INJECT_TEXT: u8 = 1;
pub const TYPE_INJECT_TOUCH_EVENT: u8 = 2;
pub const TYPE_INJECT_SCROLL_EVENT: u8 = 3;
pub const TYPE_BACK_OR_SCREEN_ON: u8 = 4;
pub const TYPE_EXPAND_NOTIFICATION_PANEL: u8 = 5;
pub const TYPE_EXPAND_SETTINGS_PANEL: u8 = 6;
pub const TYPE_COLLAPSE_PANELS: u8 = 7;
pub const TYPE_SET_CLIPBOARD: u8 = 9;
pub const TYPE_SET_DISPLAY_POWER: u8 = 10;
pub const TYPE_ROTATE_DEVICE: u8 = 11;
pub const TYPE_START_APP: u8 = 16;
pub const TYPE_RESET_VIDEO: u8 = 17;

// Video packet header flags
pub const PACKET_FLAG_CONFIG: u64 = 1u64 << 63;
pub const PACKET_FLAG_KEY_FRAME: u64 = 1u64 << 62;
pub const PACKET_PTS_MASK: u64 = !(PACKET_FLAG_CONFIG | PACKET_FLAG_KEY_FRAME);

// MotionEvent buttons
const BUTTON_PRIMARY: i32 = 1;

// Android KeyEvent actions
pub const KEY_ACTION_DOWN: u8 = 0;
pub const KEY_ACTION_UP: u8 = 1;

/// Tạo gói tin `INJECT_TOUCH_EVENT` (32 bytes) gửi thẳng vào Android InputManager (<1ms)
pub fn build_inject_touch(
    action: u8,
    pointer_id: i64,
    x: i32,
    y: i32,
    screen_width: u16,
    screen_height: u16,
    pressure_u16: u16,
) -> BytesMut {
    let is_up = action == 1 || action == 6; // ACTION_UP / ACTION_POINTER_UP
    let buttons = if is_up { 0 } else { BUTTON_PRIMARY };
    let action_button = if action == 0 || action == 1 {
        BUTTON_PRIMARY
    } else {
        0
    };
    let pressure = if is_up { 0 } else { pressure_u16.max(0x8000) };

    let mut buf = BytesMut::with_capacity(32);
    buf.put_u8(TYPE_INJECT_TOUCH_EVENT);
    buf.put_u8(action);
    buf.put_i64(pointer_id);
    buf.put_i32(x);
    buf.put_i32(y);
    buf.put_u16(screen_width);
    buf.put_u16(screen_height);
    buf.put_u16(pressure);
    buf.put_i32(action_button);
    buf.put_i32(buttons);
    buf
}

/// Tạo gói tin `INJECT_KEYCODE` (14 bytes)
pub fn build_inject_keycode(action: u8, keycode: i32, repeat: i32, meta_state: i32) -> BytesMut {
    let mut buf = BytesMut::with_capacity(14);
    buf.put_u8(TYPE_INJECT_KEYCODE);
    buf.put_u8(action);
    buf.put_i32(keycode);
    buf.put_i32(repeat);
    buf.put_i32(meta_state);
    buf
}

/// Tạo gói tin `INJECT_SCROLL_EVENT` (21 bytes) cho cuộn chuột siêu mượt
pub fn build_inject_scroll(
    x: i32,
    y: i32,
    screen_width: u16,
    screen_height: u16,
    h_scroll: f32,
    v_scroll: f32,
) -> BytesMut {
    // Scrcpy i16 fixed point [-1.0, 1.0] -> [-32768, 32767]
    let to_i16 = |v: f32| -> i16 {
        let clamped = (v / 16.0).clamp(-1.0, 1.0);
        (clamped * 32767.0) as i16
    };
    let mut buf = BytesMut::with_capacity(21);
    buf.put_u8(TYPE_INJECT_SCROLL_EVENT);
    buf.put_i32(x);
    buf.put_i32(y);
    buf.put_u16(screen_width);
    buf.put_u16(screen_height);
    buf.put_i16(to_i16(h_scroll));
    buf.put_i16(to_i16(v_scroll));
    buf.put_i32(0); // buttons
    buf
}

/// Tạo gói tin `SET_CLIPBOARD` (hỗ trợ 100% tiếng Việt có dấu UTF-8 + tự động dán!)
pub fn build_set_clipboard(sequence: u64, paste: bool, text: &str) -> BytesMut {
    let raw = text.as_bytes();
    let max_len = raw.len().min(200_000);
    let mut buf = BytesMut::with_capacity(14 + max_len);
    buf.put_u8(TYPE_SET_CLIPBOARD);
    buf.put_u64(sequence);
    buf.put_u8(if paste { 1 } else { 0 });
    buf.put_u32(max_len as u32);
    buf.put_slice(&raw[..max_len]);
    buf
}

/// Tạo gói tin `INJECT_TEXT` cho ASCII nhanh
pub fn build_inject_text(text: &str) -> BytesMut {
    let raw = text.as_bytes();
    let len = raw.len().min(300);
    let mut buf = BytesMut::with_capacity(5 + len);
    buf.put_u8(TYPE_INJECT_TEXT);
    buf.put_u32(len as u32);
    buf.put_slice(&raw[..len]);
    buf
}

/// Tạo gói tin `BACK_OR_SCREEN_ON` (2 bytes)
pub fn build_back_or_screen_on(action: u8) -> BytesMut {
    let mut buf = BytesMut::with_capacity(2);
    buf.put_u8(TYPE_BACK_OR_SCREEN_ON);
    buf.put_u8(action);
    buf
}

/// Tạo gói tin 1 byte (expand notifications, quick settings, collapse, rotate, reset video)
pub fn build_empty_command(msg_type: u8) -> BytesMut {
    let mut buf = BytesMut::with_capacity(1);
    buf.put_u8(msg_type);
    buf
}

/// Tạo gói tin `SET_DISPLAY_POWER` (2 bytes)
pub fn build_set_display_power(on: bool) -> BytesMut {
    let mut buf = BytesMut::with_capacity(2);
    buf.put_u8(TYPE_SET_DISPLAY_POWER);
    buf.put_u8(if on { 1 } else { 0 });
    buf
}

/// Tạo gói tin `START_APP` (scrcpy v3.1+)
pub fn build_start_app(package_or_name: &str) -> BytesMut {
    let raw = package_or_name.as_bytes();
    let len = raw.len().min(255);
    let mut buf = BytesMut::with_capacity(2 + len);
    buf.put_u8(TYPE_START_APP);
    buf.put_u8(len as u8);
    buf.put_slice(&raw[..len]);
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_touch_packet_size_and_fields() {
        let pkt = build_inject_touch(0, 1, 540, 1200, 1080, 2400, 0xFFFF);
        assert_eq!(pkt.len(), 32);
        assert_eq!(pkt[0], TYPE_INJECT_TOUCH_EVENT);
        assert_eq!(pkt[1], 0);
    }

    #[test]
    fn test_clipboard_vietnamese_utf8() {
        let msg = "Xin chào Việt Nam 🇻🇳";
        let pkt = build_set_clipboard(42, true, msg);
        assert_eq!(pkt[0], TYPE_SET_CLIPBOARD);
        assert_eq!(pkt[9], 1);
        let len = u32::from_be_bytes([pkt[10], pkt[11], pkt[12], pkt[13]]) as usize;
        assert_eq!(len, msg.as_bytes().len());
        assert_eq!(&pkt[14..], msg.as_bytes());
    }
}
