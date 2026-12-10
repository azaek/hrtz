//! Holtek's gaming-mouse chip (USB vendor 04D9), which several makers build on: Redragon's M612 and
//! M724, Medion's ERAZER Wizard P20. hrtz runs none of them yet. It finds them by their settings
//! channel and leaves them alone; Inspect a mouse reads one once its owner starts its check, with
//! nothing written, so the report has what adding it takes.
//!
//! The channel is a vendor collection (usage page 0xFFA0, usage 1) with a 16-byte feature report 2.
//! A read is report 2 set as `02 F2 addrLo addrHi len 00 00 00`, then got: its data is from byte 8,
//! up to 8 bytes. That's how Medion's app for the P20 reads every setting back (its `hid.exe`, read
//! but never run), and how OpenMouse read the Redragon M612 (mouse-protocol's
//! `docs/redragon-m612-testing.md`), whose answers' first 8 bytes were `02 08 addrLo 32+addrHi len
//! 00 FA FA`. Medion's app never looks at those 8 bytes, so they're kept for the report, not trusted.
//!
//! Medion's app reads inside a session (`F5 00` … `F5 01`, with 100 ms after each), as it writes. A
//! session left open hangs the mouse until it's plugged in again (OpenMouse's M724 notes), so hrtz
//! reads without one first, opens one only when the mouse doesn't answer, and always closes it.
//! Writes (`F3`), and the `F1` that keeps them, are never sent.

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
const SESSION: u8 = 0xF5;
/// The answer's first 8 bytes, before its data.
const HEADER: usize = 8;
/// The most one read gives: the rest of the report.
const CHUNK: usize = REPORT_LEN - HEADER;
/// How much memory is read: the P20's settings and lighting, up to its macros (`0x478`), which can
/// hold what its owner types and aren't read.
pub const MEMORY: usize = 0x478;
/// Where the polling rate is kept, as 1000 / Hz: it's always one of these, so it tells whether the
/// mouse answers reads.
const POLLING_AT: u16 = 0x32;
const POLLING_CODES: [u8; 4] = [1, 2, 4, 8];
/// How long after asking the answer is got.
const WAIT: Duration = Duration::from_millis(4);
/// How long Medion's app waits after opening or closing a session.
const SESSION_WAIT: Duration = Duration::from_millis(100);
/// Where each of the P20's five profiles starts.
const PROFILES: [u16; 5] = [0x40, 0x100, 0x1B0, 0x260, 0x310];
/// How many answers whose first 8 bytes aren't as the M612's are kept for the report.
const ODD_KEPT: usize = 8;
/// How much memory is read between two words on how far it is.
const TOLD_EVERY: usize = 128;

/// Reads Medion's app makes, each as it makes it (where and how long), read before the rest of its
/// memory with each answer kept whole: what's kept outside the profiles, and the first profile's
/// current DPI stage, seven stages, nine buttons and two bytes the app writes on a timer. The
/// other profiles are read with the rest of the memory.
fn named() -> Vec<(String, u16, usize)> {
    let mut reads = vec![
        ("profile".to_string(), 0x2C, 1),
        ("liftOffAndAngleSnap".to_string(), 0x2A, 1),
        ("polling".to_string(), POLLING_AT, 6),
        ("polling2".to_string(), 0x38, 4),
        ("unknown3E".to_string(), 0x3E, 2),
        ("lightingEffect".to_string(), 0x446, 1),
        ("lighting471".to_string(), 0x471, 1),
    ];
    reads.extend((0..6).map(|i| (format!("lighting{i}"), 0x448 + 8 * i, 8)));
    let base = PROFILES[0];
    reads.push(("p0.stage".to_string(), base + 2, 1));
    reads.extend((0..7).map(|n| (format!("p0.stage{n}"), base + 4 + 6 * n, 5)));
    reads.extend((0..9).map(|b| (format!("p0.button{b}"), base + 0x42 + 4 * b, 4)));
    reads.push(("p0.unknownAA".to_string(), base + 0xAA, 2));
    reads
}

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
        // Medion's `hid.exe` writes to the P20 on a timer: running, its answers and hrtz's could
        // cross. Noted for the report.
        #[cfg(windows)]
        let medion = crate::win::exe_running("hid.exe");
        #[cfg(not(windows))]
        let medion = false;
        let mut v = read(&mut dev, progress)?;
        v["medionAppRunning"] = json!(medion);
        Ok(v)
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

/// Report 2 as got.
fn get(link: &mut dyn Features) -> Result<[u8; REPORT_LEN]> {
    let mut buf = [0u8; REPORT_LEN];
    buf[0] = REPORT_ID;
    let n = link.get(&mut buf)?;
    if n < HEADER {
        bail!("report 2 came back {n} bytes long");
    }
    Ok(buf)
}

/// A command on report 2: its byte, then `args`, the rest zero.
fn command(cmd: u8, args: &[u8]) -> [u8; REPORT_LEN] {
    let mut r = [0u8; REPORT_LEN];
    r[0] = REPORT_ID;
    r[1] = cmd;
    r[2..2 + args.len()].copy_from_slice(args);
    r
}

/// `len` bytes at `at`, asked once and got once, as Medion's app does: the answer whole.
fn ask(link: &mut dyn Features, at: u16, len: usize) -> Result<[u8; REPORT_LEN]> {
    let [lo, hi] = at.to_le_bytes();
    link.set(&command(READ, &[lo, hi, len as u8])).with_context(|| format!("asking for 0x{at:04X}"))?;
    std::thread::sleep(WAIT);
    get(link).with_context(|| format!("getting 0x{at:04X}"))
}

/// Whether an answer's first 8 bytes are as the M612's were for a read of `len` bytes at `at`.
fn as_the_m612s(r: &[u8; REPORT_LEN], at: u16, len: usize) -> bool {
    let [lo, hi] = at.to_le_bytes();
    r[1] == 0x08 && r[2] == lo && r[3] == hi.wrapping_add(0x20) && r[4] as usize == len && r[6..8] == [0xFA, 0xFA]
}

/// Whether the polling rate read back as one: the mouse answers reads.
fn answers(link: &mut dyn Features, asked: &mut Vec<Value>, what: &str) -> Result<bool> {
    let r = ask(link, POLLING_AT, 6)?;
    asked.push(json!({ "what": what, "at": POLLING_AT, "len": 6, "got": hex(&r) }));
    Ok(POLLING_CODES.contains(&r[HEADER]))
}

/// What a read found.
struct Found {
    answered: bool,
    session: bool,
    /// Medion's own reads, each answer whole, by what each is.
    named: serde_json::Map<String, Value>,
    memory: Vec<u8>,
    /// How many memory reads' first 8 bytes were as the M612's.
    as_m612: usize,
    /// The first few that weren't, each answer whole.
    odd: Vec<Value>,
    stopped: Option<String>,
}

/// Read the mouse on `link`: whether it answers reads (inside Medion's session if only there),
/// Medion's own reads, then its memory up to its macros. Nothing but reads and that session is
/// sent, and a session opened is always closed.
pub(crate) fn read(link: &mut dyn Features, progress: &mut dyn FnMut(usize, usize)) -> Result<Value> {
    let mut asked = Vec::new();
    // Got with nothing asked: the M612 and M724 answer with a header. Kept for the report only.
    let at = Instant::now();
    let hello = get(link);
    asked.push(json!({
        "what": "header",
        "got": hello.as_ref().ok().map(|r| hex(r)),
        "error": hello.as_ref().err().map(|e| format!("{e:#}")),
        "ms": at.elapsed().as_millis() as u64,
    }));

    let mut found = Found {
        answered: false,
        session: false,
        named: serde_json::Map::new(),
        memory: Vec::new(),
        as_m612: 0,
        odd: Vec::new(),
        stopped: None,
    };
    if let Err(e) = read_inside(link, &mut asked, &mut found, progress) {
        found.stopped = Some(format!("{e:#}"));
    }
    if found.session {
        let closed = link.set(&command(SESSION, &[1]));
        asked.push(json!({ "what": "closeSession", "error": closed.err().map(|e| format!("{e:#}")) }));
        std::thread::sleep(SESSION_WAIT);
    }
    if !found.answered && found.stopped.is_none() {
        found.stopped = Some("It didn't answer reads as Holtek's mice do.".to_string());
    }
    // Memory that didn't come as answers isn't its memory.
    let memory = if found.answered { found.memory } else { Vec::new() };

    Ok(json!({
        "protocol": "holtek",
        "answered": found.answered,
        "session": found.session,
        "asleep": false,
        "wired": true,
        "answeredAs": null,
        "asked": asked,
        "named": found.named,
        "memoryWanted": MEMORY,
        "memorySize": memory.len(),
        "memory": base64::engine::general_purpose::STANDARD.encode(&memory),
        "answersAsM612": found.as_m612,
        "oddAnswers": found.odd,
        "stopped": found.stopped,
        "fellAsleep": false,
        "picture": null,
    }))
}

/// The reading, past the header: `found.session` says whether a session was opened, for the caller
/// to close whatever happened here.
fn read_inside(
    link: &mut dyn Features,
    asked: &mut Vec<Value>,
    found: &mut Found,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<()> {
    found.answered = answers(link, asked, "polling")?;
    if !found.answered {
        // Medion's app reads inside a session: one is opened, as it opens one.
        found.session = true;
        link.set(&command(SESSION, &[0])).context("opening a session")?;
        std::thread::sleep(SESSION_WAIT);
        asked.push(json!({ "what": "openSession" }));
        found.answered = answers(link, asked, "pollingInSession")?;
    }

    // Medion's own reads, each answer whole: even from a mouse that didn't answer as expected,
    // they show how it answers.
    for (what, at, len) in named() {
        let r = ask(link, at, len)?;
        found.named.insert(what, json!(hex(&r)));
    }
    if !found.answered {
        return Ok(());
    }

    progress(0, MEMORY);
    while found.memory.len() < MEMORY {
        let at = found.memory.len();
        let len = CHUNK.min(MEMORY - at);
        let r = ask(link, at as u16, len)?;
        if as_the_m612s(&r, at as u16, len) {
            found.as_m612 += 1;
        } else if found.odd.len() < ODD_KEPT {
            found.odd.push(json!({ "at": at, "len": len, "got": hex(&r) }));
        }
        found.memory.extend_from_slice(&r[HEADER..HEADER + len]);
        if found.memory.len().is_multiple_of(TOLD_EVERY) || found.memory.len() == MEMORY {
            progress(found.memory.len(), MEMORY);
        }
    }
    Ok(())
}

/// Simulated Holtek mice: for the tests, and beside the real mice in a dev build
/// (`HRTZ_SIM=holtek`, or `holtek-silent` for one that doesn't answer reads, as the M724 doesn't).
#[cfg(any(test, debug_assertions))]
pub mod sim {
    use std::sync::Arc;

    use anyhow::{Result, bail};
    use parking_lot::Mutex;
    use serde_json::Value;

    use super::{MEMORY, POLLING_AT, READ, REPORT_ID, REPORT_LEN, SESSION};
    use crate::mice::{Board, DeviceState, Driver, Family, Finder};

    /// A Holtek mouse: its header when nothing was asked (with an offset that goes up each time,
    /// as the M724's does), its memory when a read was, answered as the M612 answered.
    pub struct Sim {
        pub memory: Vec<u8>,
        /// It answers reads; only inside a session, with `needs_session`.
        pub reads: bool,
        pub needs_session: bool,
        /// A session is open.
        pub open: bool,
        /// Its connection fails after this many reports set.
        pub fails_after: Option<usize>,
        pub(super) asked: Option<(u16, usize)>,
        pub(super) offset: u8,
        /// Every report set, as sent.
        pub sent: Vec<Vec<u8>>,
    }

    impl Sim {
        pub fn new(reads: bool) -> Self {
            let mut memory: Vec<u8> = (0..MEMORY + 0x100).map(|i| (i * 7 % 251) as u8).collect();
            // 500 Hz, as Medion's app sets it out of the box.
            memory[POLLING_AT as usize] = 2;
            Self {
                memory,
                reads,
                needs_session: false,
                open: false,
                fails_after: None,
                asked: None,
                offset: 0,
                sent: Vec::new(),
            }
        }
    }

    impl super::Features for Sim {
        fn set(&mut self, report: &[u8]) -> Result<()> {
            assert_eq!(report.len(), REPORT_LEN, "report 2 is set whole");
            if self.fails_after.is_some_and(|n| self.sent.len() >= n) {
                bail!("the device was unplugged");
            }
            self.sent.push(report.to_vec());
            match report[1] {
                READ if self.reads && (self.open || !self.needs_session) => {
                    self.asked = Some((u16::from_le_bytes([report[2], report[3]]), report[4] as usize))
                }
                READ => {}
                SESSION => self.open = report[2] == 0,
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
                    buf[1..8].copy_from_slice(&[0x08, lo, hi + 0x20, len as u8, 0, 0xFA, 0xFA]);
                    buf[8..8 + len].copy_from_slice(&self.memory[at as usize..at as usize + len]);
                }
                None => {
                    buf[1..8].copy_from_slice(&[0x08, self.offset, 0, 0, 0, 0xFA, 0xFA]);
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

    /// The commands sent, by their byte: every one a read, a session's opening or its closing.
    fn commands(m: &Sim) -> Vec<(u8, u8)> {
        m.sent.iter().map(|r| (r[1], if r[1] == SESSION { r[2] } else { 0 })).collect()
    }

    #[test]
    fn a_mouse_that_answers_reads_gives_its_settings_and_memory() {
        let mut m = Sim::new(true);
        let mut told = Vec::new();
        let v = read(&mut m, &mut |done, total| told.push((done, total))).unwrap();
        assert_eq!(v["answered"], true);
        assert_eq!(v["session"], false);
        assert!(v["stopped"].is_null(), "{}", v["stopped"]);
        assert_eq!(memory_of(&v), m.memory[..MEMORY]);
        assert_eq!(v["memorySize"], MEMORY);
        assert_eq!(v["answersAsM612"], MEMORY / CHUNK);
        assert_eq!(v["oddAnswers"].as_array().unwrap().len(), 0);
        assert_eq!(told.first(), Some(&(0, MEMORY)));
        assert_eq!(told.last(), Some(&(MEMORY, MEMORY)));
        // Medion's reads, each answer whole: profile 0's first stage, as its app asks for it.
        assert!(v["named"]["p0.stage0"].as_str().unwrap().starts_with("02 08 44 20 05 00 FA FA"));
        assert!(commands(&m).iter().all(|&(c, _)| c == READ), "nothing but reads, and no session");
    }

    #[test]
    fn its_macros_arent_read() {
        let mut m = Sim::new(true);
        read(&mut m, &mut |_, _| {}).unwrap();
        let farthest = m.sent.iter().map(|r| u16::from_le_bytes([r[2], r[3]]) as usize + r[4] as usize).max().unwrap();
        assert!(farthest <= 0x478, "read up to 0x{farthest:X}");
    }

    #[test]
    fn a_session_is_opened_only_when_reads_need_one_and_then_closed() {
        let mut m = Sim { needs_session: true, ..Sim::new(true) };
        let v = read(&mut m, &mut |_, _| {}).unwrap();
        assert_eq!(v["answered"], true);
        assert_eq!(v["session"], true);
        assert_eq!(memory_of(&v), m.memory[..MEMORY]);
        let c = commands(&m);
        assert_eq!(c[0], (READ, 0), "a read without a session first");
        assert_eq!(c[1], (SESSION, 0));
        assert_eq!(c.last(), Some(&(SESSION, 1)));
        assert!(!m.open);
        assert!(c[2..c.len() - 1].iter().all(|&(cmd, _)| cmd == READ));
    }

    #[test]
    fn a_mouse_that_doesnt_answer_reads_is_left_as_it_was() {
        let mut m = Sim::new(false);
        let v = read(&mut m, &mut |_, _| {}).unwrap();
        assert_eq!(v["answered"], false);
        assert_eq!(v["memorySize"], 0);
        assert_eq!(v["stopped"], "It didn't answer reads as Holtek's mice do.");
        // Medion's reads still went, so the report shows how it answers.
        assert_eq!(v["named"].as_object().unwrap().len(), named().len());
        assert_eq!(commands(&m).last(), Some(&(SESSION, 1)), "the session it opened is closed");
        assert!(!m.open);
    }

    #[test]
    fn a_session_is_closed_when_the_reading_fails() {
        let mut m = Sim { needs_session: true, fails_after: Some(20), ..Sim::new(true) };
        let v = read(&mut m, &mut |_, _| {}).unwrap();
        assert!(v["stopped"].as_str().unwrap().contains("unplugged"), "{}", v["stopped"]);
        assert_eq!(v["asked"].as_array().unwrap().last().unwrap()["what"], "closeSession");
    }

    #[test]
    fn a_mouse_that_isnt_one_is_left_as_it_was() {
        struct Quiet(usize);
        impl Features for Quiet {
            fn set(&mut self, _: &[u8]) -> Result<()> {
                self.0 += 1;
                bail!("stalled")
            }
            fn get(&mut self, _: &mut [u8]) -> Result<usize> {
                bail!("no such report")
            }
        }
        let mut q = Quiet(0);
        let v = read(&mut q, &mut |_, _| {}).unwrap();
        assert_eq!(q.0, 1, "one read asked, and no session");
        assert_eq!(v["memorySize"], 0);
        assert!(v["asked"][0]["error"].as_str().is_some());
        assert!(v["stopped"].as_str().unwrap().contains("asking for 0x0032"), "{}", v["stopped"]);
    }

    #[test]
    fn the_p20s_channel_declares_report_2() {
        // From an owner's report (issue #58): interface 2's vendor collection.
        let d = "06 A0 FF 09 01 A1 01 85 07 09 07 15 00 26 FF 00 75 08 95 07 81 00 85 08 09 08 15 00 26 FF 00 75 08 95 07 81 00 85 02 09 02 15 00 26 FF 00 75 08 95 0F B1 02 85 03 09 03 15 00 26 FF 00 75 08 95 3F B1 02 85 04 09 04 15 00 26 FF 00 75 08 95 FF B1 02 85 05 09 05 15 00 26 FF 00 75 08 96 FF 03 B1 02 85 06 09 06 15 00 26 FF 00 75 08 96 FF 07 B1 02 C0";
        let bytes: Vec<u8> = d.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect();
        assert_eq!(feature_ids(&bytes), [2, 3, 4, 5, 6], "inputs 7 and 8 aren't features");
    }
}
