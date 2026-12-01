use bytes::{BufMut, Bytes, BytesMut};
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::QualityPreset;

// =============================================================================
// Server -> Client Binary Message Tags
// =============================================================================
pub const S2C_H264_CONFIG: u8 = 0x01;
pub const S2C_H264_FRAME: u8 = 0x02;
pub const S2C_JPEG_FRAME: u8 = 0x03;
pub const S2C_PONG: u8 = 0x04;

// =============================================================================
// Client -> Server Binary Message Tags
// =============================================================================
pub const C2S_TOUCH: u8 = 0x10;
pub const C2S_KEY: u8 = 0x11;
pub const C2S_SCROLL: u8 = 0x12;
pub const C2S_PING: u8 = 0x13;
pub const C2S_ACTION: u8 = 0x14;
pub const C2S_TEXT: u8 = 0x15;
pub const C2S_QUALITY: u8 = 0x16;

// Touch actions (khớp chuẩn Android MotionEvent)
pub const TOUCH_ACTION_DOWN: u8 = 0;
pub const TOUCH_ACTION_UP: u8 = 1;
pub const TOUCH_ACTION_MOVE: u8 = 2;
#[allow(dead_code)]
pub const TOUCH_ACTION_POINTER_DOWN: u8 = 5;
#[allow(dead_code)]
pub const TOUCH_ACTION_POINTER_UP: u8 = 6;

// Quick action IDs
pub const ACTION_BACK: u8 = 1;
pub const ACTION_HOME: u8 = 2;
pub const ACTION_RECENTS: u8 = 3;
pub const ACTION_NOTIFICATIONS: u8 = 4;
pub const ACTION_QUICK_SETTINGS: u8 = 5;
pub const ACTION_COLLAPSE: u8 = 6;
pub const ACTION_ROTATE: u8 = 7;
pub const ACTION_POWER: u8 = 8;
pub const ACTION_VOL_UP: u8 = 9;
pub const ACTION_VOL_DOWN: u8 = 10;
pub const ACTION_RESET_VIDEO: u8 = 11;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Đóng gói bản tin SPS/PPS H.264 gửi tới WebCodecs client
pub fn encode_h264_config(width: u16, height: u16, config_nal: &[u8]) -> Bytes {
    let mut buf = BytesMut::with_capacity(6 + config_nal.len());
    buf.put_u8(S2C_H264_CONFIG);
    buf.put_u16(width);
    buf.put_u16(height);
    buf.put_u8(0); // reserved flags
    buf.put_slice(config_nal);
    buf.freeze()
}

/// Đóng gói khung hình H.264 (keyframe / delta) gửi tới WebCodecs client
pub fn encode_h264_frame(is_keyframe: bool, pts_us: u64, nal: &[u8]) -> Bytes {
    let mut buf = BytesMut::with_capacity(18 + nal.len());
    buf.put_u8(S2C_H264_FRAME);
    buf.put_u8(if is_keyframe { 1 } else { 0 });
    buf.put_u64(pts_us);
    buf.put_u64(now_ms());
    buf.put_slice(nal);
    buf.freeze()
}

/// Đóng gói khung hình JPEG siêu nhẹ cho fallback / virtual simulator
pub fn encode_jpeg_frame(width: u16, height: u16, seq: u32, jpeg: &[u8]) -> Bytes {
    let mut buf = BytesMut::with_capacity(17 + jpeg.len());
    buf.put_u8(S2C_JPEG_FRAME);
    buf.put_u16(width);
    buf.put_u16(height);
    buf.put_u32(seq);
    buf.put_u64(now_ms());
    buf.put_slice(jpeg);
    buf.freeze()
}

/// Đóng gói gói Pong phản hồi đo RTT chính xác từng mili-giây
pub fn encode_pong(client_ts_ms: u64) -> Bytes {
    let mut buf = BytesMut::with_capacity(17);
    buf.put_u8(S2C_PONG);
    buf.put_u64(client_ts_ms);
    buf.put_u64(now_ms());
    buf.freeze()
}

/// Lệnh điều khiển đã giải mã từ Client WebSocket
#[derive(Debug, Clone)]
pub enum ClientMessage {
    Touch {
        action: u8,
        pointer_id: u8,
        x_norm: u16,
        y_norm: u16,
        pressure: u16,
    },
    Key {
        action: u8,
        keycode: i32,
        meta: u8,
    },
    Scroll {
        x_norm: u16,
        y_norm: u16,
        h_scroll: f32,
        v_scroll: f32,
    },
    Ping {
        client_ts_ms: u64,
    },
    Action {
        action_id: u8,
    },
    Text {
        paste: bool,
        text: String,
    },
    Quality {
        preset: QualityPreset,
    },
}

/// Giải mã binary frame từ trình duyệt (zero-allocation ngoại trừ text)
pub fn decode_client_binary(data: &[u8]) -> Option<ClientMessage> {
    let &tag = data.first()?;
    match tag {
        C2S_TOUCH if data.len() >= 9 => {
            let action = data[1];
            let pointer_id = data[2];
            let x_norm = u16::from_be_bytes([data[3], data[4]]);
            let y_norm = u16::from_be_bytes([data[5], data[6]]);
            let pressure = u16::from_be_bytes([data[7], data[8]]);
            Some(ClientMessage::Touch {
                action,
                pointer_id,
                x_norm,
                y_norm,
                pressure,
            })
        }
        C2S_KEY if data.len() >= 7 => {
            let action = data[1];
            let keycode = i32::from_be_bytes([data[2], data[3], data[4], data[5]]);
            let meta = data[6];
            Some(ClientMessage::Key {
                action,
                keycode,
                meta,
            })
        }
        C2S_SCROLL if data.len() >= 9 => {
            let x_norm = u16::from_be_bytes([data[1], data[2]]);
            let y_norm = u16::from_be_bytes([data[3], data[4]]);
            let h_raw = i16::from_be_bytes([data[5], data[6]]);
            let v_raw = i16::from_be_bytes([data[7], data[8]]);
            Some(ClientMessage::Scroll {
                x_norm,
                y_norm,
                h_scroll: (h_raw as f32) / 100.0,
                v_scroll: (v_raw as f32) / 100.0,
            })
        }
        C2S_PING if data.len() >= 9 => {
            let client_ts_ms = u64::from_be_bytes([
                data[1], data[2], data[3], data[4], data[5], data[6], data[7], data[8],
            ]);
            Some(ClientMessage::Ping { client_ts_ms })
        }
        C2S_ACTION if data.len() >= 2 => Some(ClientMessage::Action { action_id: data[1] }),
        C2S_TEXT if data.len() >= 2 => {
            let paste = data[1] != 0;
            let text = String::from_utf8_lossy(&data[2..]).into_owned();
            Some(ClientMessage::Text { paste, text })
        }
        C2S_QUALITY if data.len() >= 2 => Some(ClientMessage::Quality {
            preset: QualityPreset::from_id(data[1]),
        }),
        _ => None,
    }
}

/// Sự kiện JSON gửi qua WebSocket text frame cho UI telemetry
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerTextEvent {
    StreamInfo {
        mode: String,
        codec: String,
        width: u32,
        height: u32,
        preset_id: u8,
        preset_label: String,
        device_label: String,
        server_node: String,
        android_version: String,
        is_demo: bool,
    },
    Telemetry {
        fps: f32,
        bitrate_kbps: u32,
        encode_ms: f32,
        clients: usize,
        uptime_secs: u64,
        battery: u8,
        current_app: String,
    },
    Clipboard {
        text: String,
    },
    #[allow(dead_code)]
    Toast {
        level: String,
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_touch_and_ping_packets() {
        let touch_buf = [
            C2S_TOUCH,
            TOUCH_ACTION_DOWN,
            1,
            0x80,
            0x00,
            0x40,
            0x00,
            0xFF,
            0xFF,
        ];
        match decode_client_binary(&touch_buf) {
            Some(ClientMessage::Touch {
                action,
                pointer_id,
                x_norm,
                y_norm,
                pressure,
            }) => {
                assert_eq!(action, TOUCH_ACTION_DOWN);
                assert_eq!(pointer_id, 1);
                assert_eq!(x_norm, 0x8000);
                assert_eq!(y_norm, 0x4000);
                assert_eq!(pressure, 0xFFFF);
            }
            other => panic!("Expected Touch message, got {:?}", other),
        }

        let mut ping_buf = [0u8; 9];
        ping_buf[0] = C2S_PING;
        ping_buf[1..9].copy_from_slice(&123456789u64.to_be_bytes());
        match decode_client_binary(&ping_buf) {
            Some(ClientMessage::Ping { client_ts_ms }) => assert_eq!(client_ts_ms, 123456789),
            other => panic!("Expected Ping, got {:?}", other),
        }

        let pong = encode_pong(123456789);
        assert_eq!(pong.len(), 17);
        assert_eq!(pong[0], S2C_PONG);
    }

    #[test]
    fn test_decode_vietnamese_text_and_quality() {
        let text = "Tiếng Việt siêu mượt";
        let mut buf = vec![C2S_TEXT, 1];
        buf.extend_from_slice(text.as_bytes());
        match decode_client_binary(&buf) {
            Some(ClientMessage::Text { paste, text: got }) => {
                assert!(paste);
                assert_eq!(got, text);
            }
            other => panic!("Expected Text, got {:?}", other),
        }

        let q_buf = [C2S_QUALITY, 2];
        match decode_client_binary(&q_buf) {
            Some(ClientMessage::Quality { preset }) => assert_eq!(preset, QualityPreset::Ultra),
            other => panic!("Expected Quality, got {:?}", other),
        }
    }
}
