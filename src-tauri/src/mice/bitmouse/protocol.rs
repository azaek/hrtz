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
//! its status (0xFF turned down), `[2]` a length that isn't checked (0x3A from an ATK ZERO, 0x3B from
//! an R1 S on its cable and its receiver, and the data's length plus 4 from the R1 S through its
//! receiver), `[3]` the target, `[4]` the command, `[5]` how many bytes of data, then the data from
//! `[6]`. The mouse doesn't clear the rest of the report:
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
/// An answer's status while the mouse is still at it: ATK's app waits on for the real one.
pub const BUSY: u8 = 2;
/// What the mouse tells by itself, on report 8, in `[1]` (past the report ID), with what it is in
/// `[2]`: its DPI stage changed (`TOLD_DPI`), its profile, it fell asleep or woke.
pub const TOLD: u8 = 0x73;
pub const TOLD_DPI: u8 = 1;
pub const TOLD_PROFILE: u8 = 2;
pub const TOLD_ASLEEP: u8 = 4;
pub const TOLD_AWAKE: u8 = 5;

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

// Questions: each changes nothing on the mouse. Inspect a mouse's check sends only these.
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

/// Every question hrtz may ask.
pub const ASKED: [Command; 9] =
    [BATTERY, CONFIG, CHARGING, ADDRESS, DEVICE_TYPE, VERSION, WHO, LINKED, RECEIVER_VERSION];

// Writes, as ATK's app sends them, for a model hrtz runs: each with its value from `[0]`.
pub const SET_POLLING: Command = command(1, 3, 1, false);
/// One DPI stage: `dpi_stage`'s ten bytes.
pub const SET_DPI: Command = command(2, 12, 10, false);
/// The lift-off: 0, then the level less one.
pub const SET_LIFT_OFF: Command = command(3, 4, 2, false);
/// ATK's "straight line correction".
pub const SET_ANGLE_SNAPPING: Command = command(11, 3, 1, false);
pub const SET_RIPPLE: Command = command(12, 3, 1, false);
pub const SET_MOTION_SYNC: Command = command(13, 3, 1, false);
/// Seconds without movement before it sleeps, little-endian.
pub const SET_SLEEP: Command = command(21, 5, 2, false);
pub const SET_DEBOUNCE: Command = command(22, 3, 1, false);
/// The DPI light: `light`'s three bytes. ATK's app sends it with these lengths, not the usual pair.
pub const SET_LIGHT: Command = command(20, 6, 3, false);
/// The sensor mode, by its code (`SENSOR_MODE`).
pub const SET_SENSOR_MODE: Command = command(31, 3, 1, false);

/// Every write hrtz may send.
pub const WRITES: [Command; 10] = [
    SET_POLLING,
    SET_DPI,
    SET_LIFT_OFF,
    SET_ANGLE_SNAPPING,
    SET_RIPPLE,
    SET_MOTION_SYNC,
    SET_SLEEP,
    SET_DEBOUNCE,
    SET_LIGHT,
    SET_SENSOR_MODE,
];

/// Where the sensor mode is kept (one byte), and the DPI light (mode, brightness, speed).
pub const SENSOR_MODE_AT: u16 = 74;
pub const LIGHT_AT: u16 = 76;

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
    /// The mouse is still at it: the answer is to come.
    pub busy: bool,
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
        busy: frame[1] == BUSY,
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

/// The code for a polling rate.
pub fn polling_code(hz: u32) -> Option<u8> {
    (0..=6).find(|&c| polling(c).is_some_and(|r| u32::from(r) == hz))
}

/// The highest polling rate a connection carries, by its code, as ATK's app offers rates: up to
/// 1,000 Hz on any, and more only on a receiver that says 2K, 4K or 8K or a cable that says 8K (it
/// offers no more on a cable that says 2K or 4K).
pub fn top_rate(code: u8) -> u32 {
    match code {
        4 => 2000,
        1 => 4000,
        3 | 5 => 8000,
        _ => 1000,
    }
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

/// What `CONFIG` gives that hrtz sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub polling_code: u8,
    /// The lift-off level, as ATK's app counts it: the byte plus one.
    pub lift_off: u8,
    pub motion_sync: bool,
    pub angle_snapping: bool,
    pub ripple: bool,
    pub sleep_s: u16,
    pub debounce_ms: u8,
}

impl Config {
    pub fn parse(data: &[u8]) -> Option<Self> {
        (data.len() >= 12).then(|| Self {
            polling_code: data[2],
            lift_off: data[5].wrapping_add(1),
            motion_sync: data[6] == 1,
            angle_snapping: data[7] == 1,
            ripple: data[8] == 1,
            sleep_s: u16::from_le_bytes([data[9], data[10]]),
            debounce_ms: data[11],
        })
    }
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

/// Where the DPI table starts, and how long it is: the stage in use, the table's size (8), then 8
/// stages of 8 bytes. ATK's app reads it in seven reads of ten.
pub const TABLE_AT: u16 = 1;
pub const TABLE_LEN: usize = 2 + STAGES * STAGE_LEN;
pub const STAGES: usize = 8;
const STAGE_LEN: usize = 8;

/// One stage of the DPI table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stage {
    pub x: u16,
    pub y: u16,
    /// Red, green and blue (the table keeps them the other way round).
    pub rgb: [u8; 3],
}

/// The DPI table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// The stage in use, from 0.
    pub current: u8,
    pub stages: Vec<Stage>,
}

impl Table {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let stages = bytes
            .get(2..TABLE_LEN)?
            .as_chunks::<STAGE_LEN>()
            .0
            .iter()
            .map(|s| Stage {
                x: u16::from_le_bytes([s[0], s[1]]),
                y: u16::from_le_bytes([s[2], s[3]]),
                rgb: [s[6], s[5], s[4]],
            })
            .collect();
        Some(Self { current: bytes[0], stages })
    }

    /// How many stages the DPI button goes through: those with a DPI, which come first (ATK's app
    /// keeps them so). The table's own count byte is its size, 8, however many are set.
    pub fn count(&self) -> usize {
        self.stages.iter().take_while(|s| s.x != 0 && s.y != 0).count()
    }
}

/// `SET_DPI`'s data: stage `index` set to `x` and `y` in `rgb`; `apply` moves the mouse onto it, as
/// ATK's app does for the stage in use and only for it.
pub fn dpi_stage(index: u8, stage: Stage, apply: bool) -> [u8; 10] {
    let [xl, xh] = stage.x.to_le_bytes();
    let [yl, yh] = stage.y.to_le_bytes();
    let [r, g, b] = stage.rgb;
    [index, xl, xh, yl, yh, b, g, r, 0, u8::from(apply)]
}

/// The DPI light as the mouse keeps it: its mode (0 off, 1 breathing, 2 steady), its brightness
/// (85, 170 or 255 in ATK's app) and its breathing speed (10, 15 or 20: slow to fast).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Light {
    pub mode: u8,
    pub brightness: u8,
    pub speed: u8,
}

impl Light {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        (bytes.len() >= 3).then(|| Self { mode: bytes[0], brightness: bytes[1], speed: bytes[2] })
    }

    pub fn bytes(self) -> [u8; 3] {
        [self.mode, self.brightness, self.speed]
    }
}
