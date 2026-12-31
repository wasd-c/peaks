//! Fixed-buffer PIN request framing for the trusted native bridge only.
//! The caller owns and must wipe its editor; Python/OS pipe copies are not
//! controlled here. No logging, serde value, String, or reusable credential.
use crate::bridge_client::{BridgeError, MAX_ID};
use std::io::{self, Write};

const PIN_LEN: usize = 4;
const MAX_ID_LEN: usize = 16;
const PREFIX: &[u8] = b"{\"id\":";
const BEFORE_PIN: &[u8] = b",\"command\":\"pin\",\"payload\":{\"pin\":\"";
const END: &[u8] = b"\"}}\n";
const FRAME_LEN: usize = PREFIX.len() + MAX_ID_LEN + BEFORE_PIN.len() + PIN_LEN + END.len();

fn wipe(bytes: &mut [u8]) {
    // Without unsafe code, this is a best-effort overwrite, not a guarantee
    // against compiler spills, copies from a move, or a memory inspection.
    bytes.fill(0);
    std::hint::black_box(bytes);
}

/// Move-only PIN. Deliberately no Debug, Display, Clone, or extraction API.
pub struct PinDigits([u8; PIN_LEN]);

impl PinDigits {
    pub fn parse(input: &str) -> Option<Self> {
        let input = input.as_bytes();
        if input.len() != PIN_LEN || !input.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let mut digits = Self([0; PIN_LEN]);
        digits.0.copy_from_slice(input);
        Some(digits)
    }
}

impl Drop for PinDigits {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

/// Not Clone or Debug. There is only enough space for this command and ID.
pub(crate) struct PinFrame {
    bytes: [u8; FRAME_LEN],
    len: usize,
}

impl PinFrame {
    pub(crate) fn new(mut id: u64, pin: &PinDigits) -> Result<Self, BridgeError> {
        if id == 0 || id > MAX_ID {
            return Err(BridgeError::InvalidRequest);
        }
        let mut decimal = [0; MAX_ID_LEN];
        let mut start = decimal.len();
        while id != 0 {
            start -= 1;
            decimal[start] = b'0' + (id % 10) as u8;
            id /= 10;
        }
        let mut frame = Self {
            bytes: [0; FRAME_LEN],
            len: 0,
        };
        for part in [PREFIX, &decimal[start..], BEFORE_PIN, &pin.0, END] {
            let at = frame.len;
            frame.len += part.len();
            frame.bytes[at..frame.len].copy_from_slice(part);
        }
        Ok(frame)
    }

    /// Erase the local frame as soon as the byte transfer attempt returns,
    /// including when that write failed; do not retain it while flushing.
    pub(crate) fn write(self, writer: &mut impl Write) -> io::Result<()> {
        let result = writer.write_all(&self.bytes[..self.len]);
        drop(self);
        result?;
        writer.flush()
    }

    fn clear(&mut self) {
        wipe(&mut self.bytes);
        self.len = 0;
    }
}

impl Drop for PinFrame {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn only_a_fixed_four_ascii_digit_code_and_max_safe_wire_id_are_accepted() {
        for invalid in [
            "",
            "12",
            "12345",
            " 123",
            "123\n",
            "１２３４",
            "١٢٣٤",
            "1e07",
            "\"123",
        ] {
            assert!(PinDigits::parse(invalid).is_none());
        }
        let fixture = PinDigits::parse("0123").unwrap();
        for invalid in [0, MAX_ID + 1, u64::MAX] {
            assert!(matches!(
                PinFrame::new(invalid, &fixture),
                Err(BridgeError::InvalidRequest)
            ));
        }
        let mut fake_wire = Vec::new();
        PinFrame::new(MAX_ID, &fixture)
            .unwrap()
            .write(&mut fake_wire)
            .unwrap();
        assert_eq!(fake_wire.last(), Some(&b'\n'));
        let actual: Value = serde_json::from_slice(&fake_wire).unwrap();
        assert_eq!(
            actual,
            json!({"id":MAX_ID,"command":"pin","payload":{"pin":"0123"}})
        );
    }

    #[test]
    fn frame_clear_removes_every_byte_and_length() {
        let fixture = PinDigits::parse("0123").unwrap();
        let mut frame = PinFrame::new(1, &fixture).unwrap();
        frame.clear();
        assert_eq!(frame.len, 0);
        assert!(frame.bytes.iter().all(|n| *n == 0));
    }
}
