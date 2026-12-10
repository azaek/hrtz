//! Holtek's gaming-mouse chip (USB vendor 04D9), which several makers build on: Redragon's M612 and
//! M724, Medion's ERAZER Wizard P20. hrtz runs none of them yet. It finds them by their settings
//! channel and leaves them alone; Inspect a mouse reads one once its owner starts its check, with
//! nothing written, so the report has what adding it takes.
//!
//! The channel is a vendor collection (usage page 0xFFA0, usage 1) with a 16-byte feature report 2.
//! What it says, from OpenMouse's notes on the Redragon M612 and M724 (mouse-protocol's
//! `docs/redragon-m612-testing.md`, `docs/redragon-m724-testing.md`):
//!
//! - Report 2 got with nothing asked first is its header, `02 08 … FA FA`: it's there.
//! - A read is report 2 set as `02 F2 addrLo addrHi len`, then got: `02 08 addrLo 32+addrHi len 00 FA FA`
//!   and `len` bytes, up to 8.
//! - A write (`F3`) is made inside a session (`F5 00` … `F5 01`), and a session left open hangs the
//!   mouse until it's plugged in again. hrtz writes nothing to these mice.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use hidapi::{HidApi, HidDevice};
use serde_json::{Value, json};

use super::{Board, DeviceState, Driver, Family, Finder};

pub const VENDOR_ID: u16 = 0x04D9;
const CONFIG_USAGE_PAGE: u16 = 0xFFA0;
const CONFIG_USAGE: u16 = 0x01;
const REPORT_ID: u8 = 2;
/// Report 2 with its ID in front: the descriptor's 15 bytes and one.
const REPORT_LEN: usize = 16;
const READ: u8 = 0xF2;
/// The second byte of every answer.
const ANSWER: u8 = 0x08;
/// The last two bytes of every answer's header.
const MARK: [u8; 2] = [0xFA, 0xFA];
/// The header before an answer's data.
const HEADER: usize = 8;
/// The most one read gives: the rest of the report.
const CHUNK: usize = REPORT_LEN - HEADER;
/// How much memory is read: the M612 keeps its five profiles' settings below 0x3C2.
pub const MEMORY: usize = 0x400;
/// How long after asking the answer is got, and how many times it's got again when it isn't the
/// answer yet.
const WAIT: Duration = Duration::from_millis(4);
const TRIES: usize = 3;
/// How much memory is read between two words on how far it is.
const TOLD_EVERY: usize = 128;

/// The channel's two ways of talking: feature reports out and in.
pub trait Features: Send {
    /// Set report `report[0]`.
    fn set(&mut self, report: &[u8]) -> Result<()>;
    /// Get report `buf[0]` into `buf`; how many bytes came.
    fn get(&mut self, buf: &mut [u8]) -> Result<usize>;
}

impl Features for HidDevice {
    fn set(&mut self, report: &[u8]) -> Result<()> {
        self.send_feature_report(report)?;
        Ok(())
    }

    fn get(&mut self, buf: &mut [u8]) -> Result<usize> {
        Ok(self.get_feature_report(buf)?)
    }
}

fn is_config_collection(d: &hidapi::DeviceInfo) -> bool {
    d.vendor_id() == VENDOR_ID && d.usage_page() == CONFIG_USAGE_PAGE && d.usage() == CONFIG_USAGE
}

/// Holtek's mice: each one's settings channel is a connection.
pub struct Holtek;

impl Family for Holtek {
    fn connections(&self, devices: &[hidapi::DeviceInfo]) -> Vec<String> {
        let pointer = |vid: u16, pid: u16| {
            devices
                .iter()
                .any(|o| o.vendor_id() == vid && o.product_id() == pid && o.usage_page() == 0x01 && o.usage() == 0x02)
        };
        devices
            .iter()
            .filter(|d| is_config_collection(d))
            // A mouse's: its device has a pointer's collection too. Holtek's chips are in keyboards
            // and other things as well.
            .filter(|d| pointer(d.vendor_id(), d.product_id()))
            .map(|d| d.path().to_string_lossy().into_owned())
            .collect()
    }

    fn finder(&self, id: &str) -> Box<dyn Finder> {
        Box::new(HidFinder { api: None, path: id.to_string(), refused: None })
    }
}

/// One Holtek mouse's settings channel, at `path`.
struct HidFinder {
    api: Option<HidApi>,
    path: String,
    /// Why it's left alone, once met: it isn't looked at again while it stays plugged in.
    refused: Option<String>,
}

impl HidFinder {
    fn open(&mut self) -> Result<(HidDevice, u16)> {
        if self.api.is_none() {
            self.api = Some(HidApi::new()?);
        }
        let api = self.api.as_mut().unwrap();
        api.refresh_devices()?;
        let info = api
            .device_list()
            .find(|d| is_config_collection(d) && d.path().to_string_lossy() == self.path)
            .ok_or_else(|| anyhow!("It isn't plugged in any more."))?
            .clone();
        Ok((info.open_device(api).context("open HID device")?, info.product_id()))
    }
}

impl Finder for HidFinder {
    /// Never a mouse hrtz runs: it's left alone, marked as one Inspect a mouse can read where its
    /// channel has report 2. Opening it and asking Windows for its descriptor sends it nothing.
    fn find(&mut self, board: &Board) -> Result<Box<dyn Driver>> {
        if let Some(why) = &self.refused {
            bail!("{why}");
        }
        let (dev, pid) = self.open()?;
        let mut buf = [0u8; 4096];
        let speaks = dev.get_report_descriptor(&mut buf).is_ok_and(|n| feature_ids(&buf[..n]).contains(&REPORT_ID));
        board.set(|s| *s = DeviceState { foreign: true, speaks, protocol: Some("holtek"), ..DeviceState::default() });
        let why = format!(
            "a mouse on Holtek's chip ({VENDOR_ID:04X}:{pid:04X}), which hrtz doesn't run yet, so it's left alone"
        );
        self.refused = Some(why.clone());
        bail!("{why}");
    }

    fn count(&mut self) -> usize {
        0
    }

    fn read_only(&mut self, progress: &mut dyn FnMut(usize, usize)) -> Result<Value> {
        let (mut dev, _) = self.open()?;
        read(&mut dev, progress)
    }
}

/// The IDs of the feature reports a descriptor declares.
fn feature_ids(descriptor: &[u8]) -> Vec<u8> {
    let mut ids = Vec::new();
    let mut id = 0;
    let mut i = 0;
    while i < descriptor.len() {
        let prefix = descriptor[i];
        // A long item: its size is in the next byte.
        if prefix == 0xFE {
            i += 3 + descriptor.get(i + 1).copied().unwrap_or(0) as usize;
            continue;
        }
        let size = [0, 1, 2, 4][(prefix & 0x03) as usize];
        match prefix & 0xFC {
            // Report ID
            0x84 => id = descriptor.get(i + 1).copied().unwrap_or(0),
            // Feature
            0xB0 if !ids.contains(&id) => ids.push(id),
            _ => {}
        }
        i += 1 + size;
    }
    ids
}

fn hex(r: &[u8]) -> String {
    r.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

/// Report 2 as got: its header, or an answer.
fn get(link: &mut dyn Features) -> Result<[u8; REPORT_LEN]> {
    let mut buf = [0u8; REPORT_LEN];
    buf[0] = REPORT_ID;
    let n = link.get(&mut buf)?;
    if n < HEADER {
        bail!("report 2 came back {n} bytes long");
    }
    Ok(buf)
}

/// Whether `r` is the answer to a read of `len` bytes at `at`.
fn answers(r: &[u8; REPORT_LEN], at: u16, len: usize) -> bool {
    let [lo, hi] = at.to_le_bytes();
    r[0] == REPORT_ID
        && r[1] == ANSWER
        && r[2] == lo
        && r[3] == hi.wrapping_add(0x20)
        && r[4] as usize == len
        && r[6..8] == MARK
}

/// `len` bytes of its memory at `at`, and what was said for them.
fn read_at(link: &mut dyn Features, at: u16, len: usize) -> Result<(Vec<u8>, [u8; REPORT_LEN], [u8; REPORT_LEN])> {
    let mut ask = [0u8; REPORT_LEN];
    let [lo, hi] = at.to_le_bytes();
    ask[..5].copy_from_slice(&[REPORT_ID, READ, lo, hi, len as u8]);
    link.set(&ask).with_context(|| format!("asking for 0x{at:04X}"))?;
    let mut got = [0u8; REPORT_LEN];
    for _ in 0..TRIES {
        std::thread::sleep(WAIT);
        got = get(link).with_context(|| format!("getting 0x{at:04X}"))?;
        if answers(&got, at, len) {
            return Ok((got[HEADER..HEADER + len].to_vec(), ask, got));
        }
    }
    Err(anyhow!("At 0x{at:04X} it answered {} instead", hex(&got)))
}

/// Read the mouse on `link`: whether it's there (its header), then its memory as far as it gives it.
/// Every report sent asks for a read: nothing is written.
pub(crate) fn read(link: &mut dyn Features, progress: &mut dyn FnMut(usize, usize)) -> Result<Value> {
    let mut asked = Vec::new();
    let at = Instant::now();
    let hello = get(link);
    let there = hello.as_ref().is_ok_and(|r| r[1] == ANSWER && r[6..8] == MARK);
    asked.push(json!({
        "what": "header",
        "sent": null,
        "got": hello.as_ref().ok().map(|r| hex(r)),
        "error": hello.as_ref().err().map(|e| format!("{e:#}")),
        "ms": at.elapsed().as_millis() as u64,
    }));

    let mut memory = Vec::with_capacity(MEMORY);
    let mut stopped = None;
    if there {
        progress(0, MEMORY);
        while memory.len() < MEMORY {
            let at = memory.len();
            let len = CHUNK.min(MEMORY - at);
            match read_at(link, at as u16, len) {
                Ok((data, ask, got)) => {
                    // The first read as said, for the report.
                    if at == 0 {
                        asked.push(json!({ "what": "read", "sent": hex(&ask), "got": hex(&got) }));
                    }
                    memory.extend(data);
                }
                Err(e) => {
                    stopped = Some(format!("{e:#}"));
                    break;
                }
            }
            if memory.len().is_multiple_of(TOLD_EVERY) || memory.len() == MEMORY {
                progress(memory.len(), MEMORY);
            }
        }
    } else {
        stopped = Some("It didn't answer as Holtek's mice do.".to_string());
    }

    Ok(json!({
        "protocol": "holtek",
        "answered": there,
        "asleep": false,
        "wired": true,
        "answeredAs": null,
        "asked": asked,
        "memoryWanted": MEMORY,
        "memorySize": memory.len(),
        "memory": base64::engine::general_purpose::STANDARD.encode(&memory),
        "stopped": stopped,
        "fellAsleep": false,
        "picture": null,
    }))
}

/// Simulated Holtek mice: for the tests, and beside the real mice in a dev build
/// (`HRTZ_SIM=holtek`, or `holtek-silent` for one that doesn't answer reads, as the M724 doesn't).
#[cfg(any(test, debug_assertions))]
pub mod sim {
    use std::sync::Arc;

    use anyhow::{Result, bail};
    use parking_lot::Mutex;
    use serde_json::Value;

    use super::{ANSWER, Features, MARK, MEMORY, READ, REPORT_ID, REPORT_LEN};
    use crate::mice::{Board, DeviceState, Driver, Family, Finder};

    /// A Holtek mouse as OpenMouse's notes describe it: its header when nothing was asked (with an
    /// offset that goes up each time, as the M724's does), its memory when a read was. One that
    /// doesn't answer reads (`reads: false`) gives the header for those too.
    pub struct Sim {
        pub memory: Vec<u8>,
        reads: bool,
        asked: Option<(u16, usize)>,
        offset: u8,
        /// Every report set, as sent.
        pub sent: Vec<Vec<u8>>,
    }

    impl Sim {
        pub fn new(reads: bool) -> Self {
            let memory = (0..MEMORY + 0x100).map(|i| (i * 7 % 251) as u8).collect();
            Self { memory, reads, asked: None, offset: 0, sent: Vec::new() }
        }
    }

    impl Features for Sim {
        fn set(&mut self, report: &[u8]) -> Result<()> {
            assert_eq!(report.len(), REPORT_LEN, "report 2 is set whole");
            self.sent.push(report.to_vec());
            match report[1] {
                READ if self.reads => {
                    self.asked = Some((u16::from_le_bytes([report[2], report[3]]), report[4] as usize))
                }
                READ => {}
                // It STALLs what it doesn't know.
                _ => bail!("stalled"),
            }
            Ok(())
        }

        fn get(&mut self, buf: &mut [u8]) -> Result<usize> {
            assert_eq!(buf[0], REPORT_ID);
            buf[1..].fill(0);
            match self.asked.take() {
                Some((at, len)) => {
                    let [lo, hi] = at.to_le_bytes();
                    buf[1..8].copy_from_slice(&[ANSWER, lo, hi + 0x20, len as u8, 0, MARK[0], MARK[1]]);
                    buf[8..8 + len].copy_from_slice(&self.memory[at as usize..at as usize + len]);
                }
                None => {
                    buf[1..8].copy_from_slice(&[ANSWER, self.offset, 0, 0, 0, MARK[0], MARK[1]]);
                    self.offset = self.offset.wrapping_add(8);
                }
            }
            Ok(REPORT_LEN)
        }
    }

    /// The simulated ones `HRTZ_SIM` names.
    pub struct SimFamily {
        mice: Vec<(String, Arc<Mutex<Sim>>)>,
    }

    impl SimFamily {
        pub fn from_env() -> Option<Self> {
            let names = std::env::var("HRTZ_SIM").ok()?;
            let mice: Vec<_> = names
                .split(',')
                .filter_map(|n| {
                    let reads = match n.trim() {
                        "holtek" => true,
                        "holtek-silent" => false,
                        _ => return None,
                    };
                    Some((format!("sim:{}", n.trim()), Arc::new(Mutex::new(Sim::new(reads)))))
                })
                .collect();
            (!mice.is_empty()).then_some(Self { mice })
        }
    }

    impl Family for SimFamily {
        fn connections(&self, _devices: &[hidapi::DeviceInfo]) -> Vec<String> {
            self.mice.iter().map(|(id, _)| id.clone()).collect()
        }

        fn finder(&self, id: &str) -> Box<dyn Finder> {
            let mouse = self.mice.iter().find(|(i, _)| i == id).map(|(_, m)| m.clone()).expect("a simulated mouse");
            Box::new(SimFinder(mouse))
        }
    }

    /// As the real one: left alone, and read only when asked.
    struct SimFinder(Arc<Mutex<Sim>>);

    impl Finder for SimFinder {
        fn find(&mut self, board: &Board) -> Result<Box<dyn Driver>> {
            board.set(|s| {
                *s = DeviceState { foreign: true, speaks: true, protocol: Some("holtek"), ..DeviceState::default() }
            });
            bail!("a simulated mouse on Holtek's chip, so it's left alone");
        }

        fn count(&mut self) -> usize {
            0
        }

        fn read_only(&mut self, progress: &mut dyn FnMut(usize, usize)) -> Result<Value> {
            super::read(&mut *self.0.lock(), progress)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sim::Sim;
    use super::*;

    fn memory_of(v: &Value) -> Vec<u8> {
        base64::engine::general_purpose::STANDARD.decode(v["memory"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn a_mouse_that_answers_reads_gives_its_memory() {
        let mut m = Sim::new(true);
        let mut told = Vec::new();
        let v = read(&mut m, &mut |done, total| told.push((done, total))).unwrap();
        assert_eq!(memory_of(&v), m.memory[..MEMORY]);
        assert_eq!(v["memorySize"], MEMORY);
        assert!(v["stopped"].is_null());
        assert_eq!(told.first(), Some(&(0, MEMORY)));
        assert_eq!(told.last(), Some(&(MEMORY, MEMORY)));
        assert_eq!(v["asked"][1]["sent"], "02 F2 00 00 08 00 00 00 00 00 00 00 00 00 00 00");
    }

    #[test]
    fn nothing_but_reads_is_sent() {
        let mut m = Sim::new(true);
        read(&mut m, &mut |_, _| {}).unwrap();
        assert_eq!(m.sent.len(), MEMORY / CHUNK);
        assert!(m.sent.iter().all(|r| r[0] == REPORT_ID && r[1] == READ && r[5..].iter().all(|&b| b == 0)));
    }

    #[test]
    fn a_mouse_that_doesnt_answer_reads_stops_at_the_first() {
        let mut m = Sim::new(false);
        let v = read(&mut m, &mut |_, _| {}).unwrap();
        assert_eq!(v["memorySize"], 0);
        assert!(v["stopped"].as_str().unwrap().starts_with("At 0x0000 it answered 02 08"), "{}", v["stopped"]);
        assert!(v["asked"][0]["got"].as_str().unwrap().ends_with("FA FA 00 00 00 00 00 00 00 00"));
        assert_eq!(m.sent.len(), 1, "one read asked, and no more");
    }

    #[test]
    fn a_mouse_that_isnt_one_is_asked_nothing() {
        struct Quiet(usize);
        impl Features for Quiet {
            fn set(&mut self, _: &[u8]) -> Result<()> {
                self.0 += 1;
                Ok(())
            }
            fn get(&mut self, _: &mut [u8]) -> Result<usize> {
                bail!("no such report")
            }
        }
        let mut q = Quiet(0);
        let v = read(&mut q, &mut |_, _| {}).unwrap();
        assert_eq!(q.0, 0);
        assert_eq!(v["memorySize"], 0);
        assert!(v["asked"][0]["error"].as_str().is_some());
    }

    #[test]
    fn the_p20s_channel_declares_report_2() {
        // From an owner's report (issue #58): interface 2's vendor collection.
        let d = "06 A0 FF 09 01 A1 01 85 07 09 07 15 00 26 FF 00 75 08 95 07 81 00 85 08 09 08 15 00 26 FF 00 75 08 95 07 81 00 85 02 09 02 15 00 26 FF 00 75 08 95 0F B1 02 85 03 09 03 15 00 26 FF 00 75 08 95 3F B1 02 85 04 09 04 15 00 26 FF 00 75 08 95 FF B1 02 85 05 09 05 15 00 26 FF 00 75 08 96 FF 03 B1 02 85 06 09 06 15 00 26 FF 00 75 08 96 FF 07 B1 02 C0";
        let bytes: Vec<u8> = d.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect();
        assert_eq!(feature_ids(&bytes), [2, 3, 4, 5, 6], "inputs 7 and 8 aren't features");
    }
}
