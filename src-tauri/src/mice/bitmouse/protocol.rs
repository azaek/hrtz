// From OpenMouse's mouse-protocol (https://github.com/OpenMouse-Project/mouse-protocol), commit
// d2b86affbfef125f9a3cac310931b872416c9d16: src/bitmouse/index.ts and src/drivers/atk/bitmouse-hid.ts.
// Translated to Rust and modified for hrtz, 2026-12-16. Copyright (C) the OpenMouse contributors.
// AGPL-3.0-or-later.

//! ATK's BITMOUSE frames and what hrtz reads with them.
//!
//! A request is report 8, 63 bytes after its ID: `[0]` the low byte of the sum of bytes 1 to 62,
//! `[1]` 0x72, `[2]` the request's length, `[3]` a sequence (0), `[4]` the target, `[5]` the
//! command, `[6]` the length of the answer's data, then its own data from `[7]`. ATK's app sends
//! each command with its own two lengths, and the mouse turns down a pair it doesn't expect, so
//! they're copied, not worked out.
//!
//! An answer is report 8 too, without the sum, so each field sits a byte earlier: `[0]` 0x72, `[1]`
//! its status (0xFF turned down), `[2]` 0x3A so far, `[3]` the target, `[4]` the command, `[5]` how
//! many bytes of data, then the data from `[6]`. The mouse doesn't clear the rest of the report:
//! past that length are the last answer's bytes, so they're cut off.
//!
//! On a cable everything goes to target 0. Through a receiver, ATK's app sends to target 1, the
//! mouse behind it, except the receiver's own commands, sent to target 0; the receiver may answer
//! on target 0 either way, so an answer is matched by its command.

use anyhow::{Result, bail};

pub const REPORT_ID: u8 = 0x08;
/// A request after its report ID.
pub const FRAME: usize = 63;
pub const CODE: u8 = 0x72;
/// Where a request's own data starts.
pub const PAYLOAD: usize = 7;
const ANSWER_DATA: usize = 6;
pub const TURNED_DOWN: u8 = 0xFF;

/// The mouse, on its cable or through its receiver; the receiver itself.
pub const TARGET_DEVICE: u8 = 0;
pub const TARGET_MOUSE: u8 = 1;

/// A command and the two lengths ATK's app sends it with: the request's, then the answer's data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub id: u8,
    pub request_len: u8,
    pub answer_len: u8,
    /// One of the receiver's own: sent to target 0 even with a mouse behind it.
    pub receiver: bool,
}

const fn command(id: u8, request_len: u8, answer_len: u8, receiver: bool) -> Command {
    Command { id, request_len, answer_len, receiver }
}

// What hrtz sends: questions only. Each changes nothing on the mouse.
pub const BATTERY: Command = command(7, 2, 1, false);
pub const CONFIG: Command = command(9, 19, 17, false);
pub const CHARGING: Command = command(15, 2, 1, false);
pub const ADDRESS: Command = command(23, 10, 13, false);
/// How it's connected; ATK's app asks the receiver, or the mouse on its cable.
pub const DEVICE_TYPE: Command = command(26, 2, 1, true);
pub const VERSION: Command = command(28, 5, 3, false);
/// Who the mouse is, with `[0]`: 0 asks. ATK's app sends 1, with a request 7 long, to set it; hrtz
/// never does.
pub const WHO: Command = command(74, 8, 6, false);
pub const LINKED: Command = command(129, 3, 1, true);
pub const RECEIVER_VERSION: Command = command(136, 5, 3, true);

/// Every command hrtz may send.
pub const ASKED: [Command; 9] =
    [BATTERY, CONFIG, CHARGING, ADDRESS, DEVICE_TYPE, VERSION, WHO, LINKED, RECEIVER_VERSION];

/// The most data one address read gives.
pub const ADDRESS_CHUNK: usize = 10;
/// An address read's answer repeats the address (2 bytes) and the length before the data.
pub const ADDRESS_ECHO: usize = 3;

/// The low byte of the sum of every byte but the first.
pub fn checksum(frame: &[u8]) -> u8 {
    frame[1..].iter().fold(0u8, |sum, b| sum.wrapping_add(*b))
}

/// `cmd` for `target`, with `data`: report 8 whole, its ID first.
pub fn request(cmd: Command, target: u8, data: &[u8]) -> [u8; FRAME + 1] {
    let mut frame = [0u8; FRAME];
    frame[1] = CODE;
    frame[2] = cmd.request_len;
    frame[4] = target;
    frame[5] = cmd.id;
    frame[6] = cmd.answer_len;
    frame[PAYLOAD..PAYLOAD + data.len()].copy_from_slice(data);
    frame[0] = checksum(&frame);
    let mut report = [0u8; FRAME + 1];
    report[0] = REPORT_ID;
    report[1..].copy_from_slice(&frame);
    report
}

/// An answer, past its report ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub command: u8,
    pub target: u8,
    /// The mouse turned the command down.
    pub turned_down: bool,
    /// The data, cut to the length it gives.
    pub data: Vec<u8>,
    /// The answer as it came, up to the end of its data.
    pub frame: Vec<u8>,
}

/// The answer in `frame` (past its report ID); `None` for anything that isn't one.
pub fn answer(frame: &[u8]) -> Option<Answer> {
    if frame.len() < ANSWER_DATA || frame[0] != CODE {
        return None;
    }
    let len = (frame[5] as usize).min(frame.len() - ANSWER_DATA);
    Some(Answer {
        command: frame[4],
        target: frame[3],
        turned_down: frame[1] == TURNED_DOWN,
        data: frame[ANSWER_DATA..ANSWER_DATA + len].to_vec(),
        frame: frame[..ANSWER_DATA + len].to_vec(),
    })
}

/// An address read's request data: `len` bytes from `at`.
pub fn address(at: u16, len: usize) -> [u8; 3] {
    let [lo, hi] = at.to_le_bytes();
    [lo, hi, len as u8]
}

/// What an address read gave, past its echo.
pub fn address_data(data: &[u8], len: usize) -> Result<&[u8]> {
    match data.get(ADDRESS_ECHO..ADDRESS_ECHO + len) {
        Some(bytes) => Ok(bytes),
        None => bail!("it gave {} bytes for {len}", data.len().saturating_sub(ADDRESS_ECHO)),
    }
}

/// The polling rate by its code.
pub fn polling(code: u8) -> Option<u16> {
    Some(match code {
        0 => 1000,
        1 => 500,
        2 => 250,
        3 => 125,
        4 => 8000,
        5 => 4000,
        6 => 2000,
        _ => return None,
    })
}

/// How it's connected, by ATK's app's names for the codes.
pub fn device_type(code: u8) -> Option<&'static str> {
    Some(match code {
        0 => "dongle1K",
        1 => "dongle4K",
        2 => "wired1K",
        3 => "wired8K",
        4 => "dongle2K",
        5 => "dongle8K",
        6 => "wired2K",
        7 => "wired4K",
        _ => return None,
    })
}

/// A firmware version: three bytes, as ATK's app shows them.
pub fn version(data: &[u8]) -> Option<String> {
    (data.len() >= 3).then(|| format!("{}.{}.{}", data[0], data[1], data[2]))
}

/// Who the mouse says it is: its maker ID (CID) and model ID (MID).
pub fn who(data: &[u8]) -> Option<(u8, u32)> {
    (data.len() >= 6).then(|| (data[1], u32::from_le_bytes([data[2], data[3], data[4], data[5]])))
}

/// The settings `CONFIG` gives, as ATK's app reads them. Bytes 3 and 4 are left: ATK's app reads
/// both a DPI and a lift-off there, and an ATK ZERO gave zeros.
pub fn config(data: &[u8]) -> Option<serde_json::Value> {
    (data.len() >= 12).then(|| {
        serde_json::json!({
            "profile": data[0],
            "configVersion": data[1],
            "pollingHz": polling(data[2]),
            "pollingCode": data[2],
            // ATK's app takes this byte plus one as the lift-off level.
            "liftOffLevel": data[5] as u16 + 1,
            "motionSync": data[6] == 1,
            "angleSnapping": data[7] == 1,
            "rippleControl": data[8] == 1,
            "sleepSeconds": u16::from_le_bytes([data[9], data[10]]),
            "debounceMs": data[11],
        })
    })
}

/// The DPI table: the stage in use, how many, then 8 stages of 8 bytes (X and Y little-endian,
/// then blue, green, red and a byte that reads 0).
pub fn dpi(bytes: &[u8]) -> Option<serde_json::Value> {
    (bytes.len() >= 2 + 8 * 8).then(|| {
        let stages: Vec<_> = bytes[2..2 + 64]
            .as_chunks::<8>()
            .0
            .iter()
            .map(|s| {
                serde_json::json!({
                    "x": u16::from_le_bytes([s[0], s[1]]),
                    "y": u16::from_le_bytes([s[2], s[3]]),
                    "rgb": format!("{:02X}{:02X}{:02X}", s[6], s[5], s[4]),
                })
            })
            .collect();
        serde_json::json!({ "current": bytes[0], "count": bytes[1], "stages": stages })
    })
}
