//! The BITMOUSE models hrtz runs, each with what ATK's app offers on it. ATK HUB 3.2.33 gives a
//! model its settings from its entry (by product ID, and behind a receiver by the CID and MID the
//! mouse answers with), its sensor's own, and defaults for the rest; each list below is what it
//! comes to, from that app.

use crate::mice::model::{Lod, SensorMode, Supported};

/// A BITMOUSE model hrtz runs.
#[derive(Debug, PartialEq)]
pub struct Model {
    pub cid: u8,
    pub mid: u32,
    /// As ATK's app names it: ATK or VXE.
    pub brand: &'static str,
    pub name: &'static str,
    /// The DPI it has: from, to, and the step between.
    pub dpi: (u32, u32, u32),
    /// The lift-off distances offered, lowest first, each with its level in the mouse's settings:
    /// none where ATK's app shows no lift-off for its sensor.
    pub lift_off: &'static [(Lod, u8)],
    /// The sensor modes offered, each with its code: ATK's "basic" and "competitive firmware"
    /// (low power and high performance here), and its "MAX" where the model has it.
    pub sensor_modes: &'static [(SensorMode, u8)],
    /// The debounce times offered, in milliseconds, lowest first.
    pub debounce_ms: &'static [u8],
    /// The sleep times offered, in seconds, shortest first.
    pub sleep_s: &'static [u32],
    /// Tried on the real mouse.
    pub tested: bool,
}

pub const MODELS: [Model; 1] = [Model {
    cid: 2,
    mid: 9,
    brand: "VXE",
    name: "R1 S NK",
    // The PAW3311's, as ATK's app gives it, the same across and up.
    dpi: (200, 15000, 100),
    // ATK's app shows no lift-off for the PAW3311.
    lift_off: &[],
    // Its entry has no "MAX" mode.
    sensor_modes: &[(SensorMode::Lp, 0), (SensorMode::Hp, 4)],
    // Its entry has no 0 ms.
    debounce_ms: &[1, 2, 4, 8, 15, 20],
    sleep_s: &[30, 60, 120, 180, 300, 1200, 1500, 1800],
    tested: false,
}];

pub fn model(cid: u8, mid: u32) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.cid == cid && m.mid == mid)
}

pub fn supported() -> Vec<Supported> {
    MODELS
        .iter()
        .map(|m| Supported {
            family: "bitmouse",
            brand: m.brand,
            model: m.name,
            key: format!("bitmouse/{}-{}", m.cid, m.mid),
            tested: m.tested,
        })
        .collect()
}
