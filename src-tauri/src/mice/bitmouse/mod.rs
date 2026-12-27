// From OpenMouse's mouse-protocol (https://github.com/OpenMouse-Project/mouse-protocol), commit
// d2b86affbfef125f9a3cac310931b872416c9d16: src/drivers/atk/bitmouse-hid.ts. Translated to Rust and
// modified for hrtz, 2026-12-16. Copyright (C) the OpenMouse contributors. AGPL-3.0-or-later.

//! ATK's newer mice (ATK, VXE), on its BITMOUSE protocol: the ATK ZERO, the A9 NK and 3.0 lines, the
//! VXE R1 S and V3, and more, on a cable or through their NearLink and 8K receivers. hrtz finds them
//! by their settings channel and asks who each is, as ATK's app does. One of `models` it runs
//! (`driver`); any other it leaves alone, and Inspect a mouse reads it once its owner starts its
//! check, with nothing written, so the report has what adding it takes.
//!
//! The channel is a vendor collection (usage page 0xFF05, usage 1) with report 8, out and in
//! (`protocol` has the frames). It isn't CompX's (0xFF02), which ATK's other mice use and hrtz
//! runs, so the two never meet on one collection. The check asks what ATK's own app asks when it
//! opens one of these mice, and nothing else: who the mouse is, its firmware and the receiver's,
//! how it's connected, its settings and battery, and the memory ATK's app reads (the DPI table,
//! the sensor mode, long range, lighting, the buttons and the sensor angle). It never asks for
//! macros, which hold what their owner types; ATK's app doesn't read them back either.
//! OpenMouse's mouse-protocol has run this protocol on an ATK ZERO and an ATK A9 Plus 2.0+, the
//! latter through the 0x1216 receiver (its `docs/atk-testing.md`).

mod catalog;
mod driver;
pub mod models;
pub mod protocol;
#[cfg(any(test, debug_assertions))]
pub mod sim;
#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use hidapi::{HidApi, HidDevice};
use serde_json::{Value, json};

use super::{Board, DeviceState, Driver, Family, Finder, Waiting};
use driver::Met;
use protocol::{self as p, Command};

pub const VENDOR_ID: u16 = 0x373B;
const CONFIG_USAGE_PAGE: u16 = 0xFF05;
const CONFIG_USAGE: u16 = 0x01;
/// How long an answer is waited for, as OpenMouse waits.
const ANSWER_WAIT: Duration = Duration::from_millis(700);
/// How long a write's answer is waited for, and how many times it's sent without one, as ATK's app
/// sends it.
const WRITE_WAIT: Duration = Duration::from_millis(500);
const WRITE_SENDS: usize = 4;
/// Questions in a row left unanswered before the mouse is taken to have fallen asleep.
const UNANSWERED_IN_A_ROW: usize = 3;
/// The longest input report read: report 8 is 126 bytes after its ID on the R1 S.
const READ_LEN: usize = 256;

/// The memory ATK's app reads from these mice, each read as it makes it (what, where, how long):
/// the DPI table in seven reads, the sensor mode, long range, lighting, the buttons in three reads
/// and the sensor angle.
pub const ADDRESS_READS: [(&str, u16, usize); 14] = [
    ("dpi0", 1, 10),
    ("dpi1", 11, 10),
    ("dpi2", 21, 10),
    ("dpi3", 31, 10),
    ("dpi4", 41, 10),
    ("dpi5", 51, 10),
    ("dpi6", 61, 10),
    ("sensorMode", 74, 1),
    ("longRange", 75, 1),
    ("lighting", 76, 3),
    ("buttons0", 82, 10),
    ("buttons1", 92, 10),
    ("buttons2", 102, 10),
    ("sensorAngle", 2692, 2),
];

/// How much memory the check reads: all of `ADDRESS_READS`.
pub const MEMORY: usize = {
    let mut n = 0;
    let mut i = 0;
    while i < ADDRESS_READS.len() {
        n += ADDRESS_READS[i].2;
        i += 1;
    }
    n
};

/// The channel's two ways of talking: output reports out, input reports in.
pub trait Link: Send {
    /// Send `report`, its ID first.
    fn write(&mut self, report: &[u8]) -> Result<()>;
    /// An input report into `buf`, its ID first, waiting up to `wait`; 0 when none came.
    fn read(&mut self, buf: &mut [u8], wait: Duration) -> Result<usize>;
}

impl Link for HidDevice {
    fn write(&mut self, report: &[u8]) -> Result<()> {
        HidDevice::write(self, report)?;
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8], wait: Duration) -> Result<usize> {
        Ok(self.read_timeout(buf, wait.as_millis().min(i32::MAX as u128) as i32)?)
    }
}

fn is_config_collection(d: &hidapi::DeviceInfo) -> bool {
    d.vendor_id() == VENDOR_ID && d.usage_page() == CONFIG_USAGE_PAGE && d.usage() == CONFIG_USAGE
}

/// A receiver, rather than a mouse on its cable: one ATK's app lists as one, or another it doesn't
/// list as a mouse, named as one.
fn is_receiver(product_id: u16, product: &str) -> bool {
    let name = product.to_ascii_lowercase();
    catalog::RECEIVERS.contains(&product_id)
        || (!catalog::WIRED.contains(&product_id) && (name.contains("dongle") || name.contains("receiver")))
}

fn model(cid: u8, mid: u32) -> Option<&'static catalog::Mouse> {
    catalog::MICE.iter().find(|m| m.cid == cid && m.mid == mid)
}

/// The model ATK's app gives these IDs, where it has named it.
pub fn named(cid: u8, mid: u32) -> Option<&'static str> {
    model(cid, mid).map(|m| m.name).filter(|n| *n != "Mouse")
}

/// ATK's BITMOUSE mice: each one's settings channel is a connection.
pub struct Bitmouse;

impl Family for Bitmouse {
    fn connections(&self, devices: &[hidapi::DeviceInfo]) -> Vec<String> {
        let pointer = |pid: u16| {
            devices.iter().any(|o| {
                o.vendor_id() == VENDOR_ID && o.product_id() == pid && o.usage_page() == 0x01 && o.usage() == 0x02
            })
        };
        devices
            .iter()
            .filter(|d| is_config_collection(d))
            // A mouse's or its receiver's: its device has a pointer's collection too.
            .filter(|d| pointer(d.product_id()))
            // One ATK's app runs on CompX's channel is that family's: the 0x12AF receiver is in both
            // of ATK's lists.
            .filter(|d| !super::compx::atk::listed(d.product_id()))
            .map(|d| d.path().to_string_lossy().into_owned())
            .collect()
    }

    fn finder(&self, id: &str) -> Box<dyn Finder> {
        Box::new(HidFinder { api: None, path: id.to_string(), refused: None, asleep: false })
    }
}

/// One BITMOUSE mouse's settings channel, at `path`.
struct HidFinder {
    api: Option<HidApi>,
    path: String,
    /// Why it's left alone, once met: it isn't looked at again while it stays plugged in.
    refused: Option<String>,
    /// Its receiver had no mouse awake behind it.
    asleep: bool,
}

impl HidFinder {
    /// The channel opened, its product ID and whether it's a receiver's.
    fn open(&mut self) -> Result<(HidDevice, u16, bool)> {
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
        let receiver = is_receiver(info.product_id(), info.product_string().unwrap_or_default());
        Ok((info.open_device(api).context("open HID device")?, info.product_id(), receiver))
    }
}

impl Finder for HidFinder {
    /// A channel with report 8 both ways is asked who its mouse is, as ATK's app asks: a model hrtz
    /// runs is run; any other is left alone, marked as one Inspect a mouse can read. One without
    /// report 8 both ways is sent nothing.
    fn find(&mut self, board: &Board) -> Result<Box<dyn Driver>> {
        if let Some(why) = &self.refused {
            bail!("{why}");
        }
        let (dev, pid, receiver) = self.open()?;
        let mut buf = [0u8; 4096];
        let speaks = dev.get_report_descriptor(&mut buf).is_ok_and(|n| {
            let d = &buf[..n];
            super::declared_ids(d, super::OUTPUT).contains(&p::REPORT_ID)
                && super::declared_ids(d, super::INPUT).contains(&p::REPORT_ID)
        });
        #[cfg(windows)]
        board.set(|s| s.port = crate::usb::port_of(&self.path));
        let met = if speaks { driver::meet(Box::new(dev), receiver, "bitmouse", board)? } else { Met::Other(None) };
        self.asleep = matches!(met, Met::Asleep);
        let who = match met {
            Met::Runs(d) => return Ok(d),
            Met::Asleep => return Err(Waiting.into()),
            Met::Other(who) => who,
        };
        board.set(|s| *s = left_alone(speaks, who));
        let why = format!(
            "an ATK mouse on its BITMOUSE protocol ({VENDOR_ID:04X}:{pid:04X}), which hrtz doesn't run yet, so it's left alone"
        );
        self.refused = Some(why.clone());
        bail!("{why}");
    }

    fn count(&mut self) -> usize {
        0
    }

    fn asleep(&self) -> bool {
        self.asleep
    }

    fn read_only(&mut self, progress: &mut dyn FnMut(usize, usize)) -> Result<Value> {
        let (mut dev, _, receiver) = self.open()?;
        read(&mut dev, receiver, progress)
    }
}

/// A mouse left alone: one Inspect a mouse can read where it `speaks`, with who it said it is.
fn left_alone(speaks: bool, who: Option<(u8, u32)>) -> DeviceState {
    let (cid, mid) = who.unwrap_or_default();
    DeviceState { foreign: true, speaks, protocol: Some("bitmouse"), cid, mid: mid as u8, ..DeviceState::default() }
}

fn hex(r: &[u8]) -> String {
    r.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

/// What came back for a request.
#[derive(Debug, PartialEq, Eq)]
enum Reply {
    Data(Vec<u8>),
    TurnedDown,
    Nothing,
}

/// Asking the mouse, one question at a time, with each question and its answer kept.
struct Asking<'a> {
    link: &'a mut dyn Link,
    /// Where the mouse's own questions go: 1 through its receiver, 0 on its cable.
    target: u8,
    asked: Vec<Value>,
    /// How many questions in a row went unanswered.
    unanswered: usize,
    /// The channel failed: the device is gone.
    failed: bool,
    /// What the mouse told by itself (`p::TOLD`) while an answer was waited for.
    told: Vec<u8>,
    /// The mouse itself answered something (not its receiver).
    answered: bool,
}

impl<'a> Asking<'a> {
    fn new(link: &'a mut dyn Link, receiver: bool) -> Self {
        let target = if receiver { p::TARGET_MOUSE } else { p::TARGET_DEVICE };
        Self { link, target, asked: Vec::new(), unanswered: 0, failed: false, told: Vec::new(), answered: false }
    }

    /// Input reports left from before: not answers to anything asked here.
    fn drain(&mut self) -> Result<()> {
        let mut buf = [0u8; READ_LEN];
        for _ in 0..64 {
            let n = self.link.read(&mut buf, Duration::ZERO);
            self.failed |= n.is_err();
            if n? == 0 {
                break;
            }
        }
        Ok(())
    }

    /// `cmd`, with `data`: its answer's data, or `None` when it went unanswered or was turned down.
    /// An error is the channel's, not the mouse's: it's gone.
    fn ask(&mut self, what: &str, cmd: Command, data: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(match self.exchange(what, cmd, data, ANSWER_WAIT, true)? {
            Reply::Data(d) => Some(d),
            _ => None,
        })
    }

    /// Write `cmd` with `data`, and wait for the mouse to answer, as ATK's app does: sent again
    /// while it doesn't, `WRITE_SENDS` times in all. It may turn it down.
    fn write(&mut self, what: &str, cmd: Command, data: &[u8]) -> Result<Reply> {
        for _ in 1..WRITE_SENDS {
            match self.exchange(what, cmd, data, WRITE_WAIT, false)? {
                Reply::Nothing => continue,
                answered => return Ok(answered),
            }
        }
        self.exchange(what, cmd, data, WRITE_WAIT, false)
    }

    /// `cmd` sent, and its answer waited for up to `wait`. A question unanswered is noted (`asked`
    /// says so, and `unanswered` counts it); a write unanswered is the usual.
    fn exchange(&mut self, what: &str, cmd: Command, data: &[u8], wait: Duration, question: bool) -> Result<Reply> {
        let target = if cmd.receiver { p::TARGET_DEVICE } else { self.target };
        let request = p::request(cmd, target, data);
        let at = Instant::now();
        let mut entry = json!({ "what": what, "sent": hex(&request[1..1 + p::PAYLOAD + data.len()]) });
        let sent = self.link.write(&request).with_context(|| format!("sending {what}"));
        self.failed |= sent.is_err();
        sent?;
        let mut buf = [0u8; READ_LEN];
        let answer = loop {
            let left = wait.saturating_sub(at.elapsed());
            if left.is_zero() {
                break None;
            }
            let n = self.link.read(&mut buf, left).with_context(|| format!("waiting for {what}"));
            self.failed |= n.is_err();
            let n = n?;
            // Nothing came in the time left.
            if n == 0 {
                break None;
            }
            // Another report, or an answer to something else (the receiver tells the mouse's
            // changes on report 8 too): not this one's.
            if n < 2 || buf[0] != p::REPORT_ID {
                continue;
            }
            // Something it told by itself, meanwhile: kept, so a sleep or a wake isn't missed.
            if n >= 4 && buf[2] == p::TOLD {
                self.told.push(buf[3]);
                continue;
            }
            match p::answer(&buf[1..n]) {
                // Still at it: the answer is to come.
                Some(a) if a.command == cmd.id && a.busy => continue,
                Some(a) if a.command == cmd.id => break Some(a),
                _ => continue,
            }
        };
        entry["ms"] = json!(at.elapsed().as_millis() as u64);
        let got = match answer {
            Some(a) => {
                entry["got"] = json!(hex(&a.frame));
                self.unanswered = 0;
                self.answered |= !cmd.receiver;
                if a.turned_down {
                    entry["error"] = json!("turned down");
                    Reply::TurnedDown
                } else {
                    Reply::Data(a.data)
                }
            }
            None if question => {
                entry["error"] = json!("no answer");
                self.unanswered += 1;
                Reply::Nothing
            }
            None => Reply::Nothing,
        };
        self.asked.push(entry);
        Ok(got)
    }
}

/// What a read found.
#[derive(Default)]
struct Found {
    answered: bool,
    asleep: bool,
    fell_asleep: bool,
    who: Option<(u8, u32)>,
    firmware: Option<String>,
    receiver_firmware: Option<String>,
    device_type: Option<u8>,
    linked: Option<u8>,
    config: Option<Value>,
    battery: Option<u8>,
    charging: Option<u8>,
    /// ATK's app's own memory reads, each answer whole, by what each is.
    named: serde_json::Map<String, Value>,
    /// Each one's data, in the order of `ADDRESS_READS`.
    memory: Vec<u8>,
    dpi: Vec<u8>,
    stopped: Option<String>,
}

/// Read the mouse on `link` (`receiver`: through its receiver): who it is and the rest of what
/// ATK's app asks when it opens it, then the memory ATK's app reads. Nothing but questions is sent.
pub(crate) fn read(link: &mut dyn Link, receiver: bool, progress: &mut dyn FnMut(usize, usize)) -> Result<Value> {
    let mut asking = Asking::new(link, receiver);
    let mut found = Found::default();
    if let Err(e) = read_inside(&mut asking, receiver, &mut found, progress) {
        found.stopped = Some(format!("{e:#}"));
    }
    let (cid_mid, known_as, sensor) = match found.who {
        Some((cid, mid)) => {
            (json!({ "cid": cid, "mid": mid }), json!(named(cid, mid)), json!(model(cid, mid).map(|m| m.sensor)))
        }
        None => (Value::Null, Value::Null, Value::Null),
    };
    let polling = found.config.as_ref().and_then(|c| c["pollingHz"].as_u64());
    Ok(json!({
        "protocol": "bitmouse",
        "answered": found.answered,
        "asleep": found.asleep,
        "wired": !receiver,
        "answeredAs": null,
        "model": cid_mid,
        "knownAs": known_as,
        // Its sensor, as ATK's app lists the model.
        "sensor": sensor,
        "firmware": found.firmware,
        "receiverFirmware": found.receiver_firmware,
        "deviceType": found.device_type.map(|t| json!({ "code": t, "name": p::device_type(t) })),
        "linked": found.linked,
        "settings": {
            "config": found.config,
            "pollingHz": polling,
            "dpi": p::dpi(&found.dpi),
            "battery": found.battery.map(|level| json!({ "level": level, "charging": found.charging.map(|c| c != 0) })),
        },
        "asked": asking.asked,
        "named": found.named,
        "memoryWanted": MEMORY,
        "memorySize": found.memory.len(),
        "memory": base64::engine::general_purpose::STANDARD.encode(&found.memory),
        "stopped": found.stopped,
        "fellAsleep": found.fell_asleep,
        "picture": null,
    }))
}

/// The asking, for `read`: an error is the channel gone, with what was found so far kept.
fn read_inside(
    asking: &mut Asking,
    receiver: bool,
    found: &mut Found,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<()> {
    let total = if receiver { 3 } else { 1 } + 5 + ADDRESS_READS.len();
    progress(0, total);
    let mut done = 0;
    let mut tell = |n: &mut usize| {
        *n += 1;
        progress(*n, total);
    };
    asking.drain()?;

    // The receiver's own: its firmware and whether a mouse is linked to it.
    if receiver {
        found.receiver_firmware = asking.ask("receiverVersion", p::RECEIVER_VERSION, &[])?.and_then(|d| p::version(&d));
        tell(&mut done);
        found.linked = asking.ask("linked", p::LINKED, &[])?.and_then(|d| d.first().copied());
        tell(&mut done);
        if found.linked == Some(0) {
            found.asleep = true;
            return Ok(());
        }
    }
    found.device_type = asking.ask("deviceType", p::DEVICE_TYPE, &[])?.and_then(|d| d.first().copied());
    tell(&mut done);

    // Who it is: 0 asks.
    found.who = asking.ask("who", p::WHO, &[0])?.and_then(|d| p::who(&d));
    tell(&mut done);
    found.answered = found.who.is_some();
    if !found.answered {
        found.stopped = Some(if receiver {
            "The mouse behind the receiver didn't answer.".into()
        } else {
            "It didn't answer as ATK's mice on this protocol do.".into()
        });
        return Ok(());
    }

    found.firmware = asking.ask("version", p::VERSION, &[])?.and_then(|d| p::version(&d));
    tell(&mut done);
    found.config = asking.ask("config", p::CONFIG, &[])?.and_then(|d| p::config(&d));
    tell(&mut done);
    found.battery = asking.ask("battery", p::BATTERY, &[])?.and_then(|d| d.first().copied());
    tell(&mut done);
    found.charging = asking.ask("charging", p::CHARGING, &[])?.and_then(|d| d.first().copied());
    tell(&mut done);

    for (what, at, len) in ADDRESS_READS {
        if asking.unanswered >= UNANSWERED_IN_A_ROW {
            found.fell_asleep = true;
            found.stopped = Some("The mouse stopped answering.".into());
            return Ok(());
        }
        let data = asking.ask(what, p::ADDRESS, &p::address(at, len))?;
        if let Some(entry) = asking.asked.last() {
            found.named.insert(what.to_string(), entry["got"].clone());
        }
        if let Some(bytes) = data.as_deref().and_then(|d| p::address_data(d, len).ok()) {
            found.memory.extend_from_slice(bytes);
            if what.starts_with("dpi") {
                found.dpi.extend_from_slice(bytes);
            }
        }
        tell(&mut done);
    }
    Ok(())
}
