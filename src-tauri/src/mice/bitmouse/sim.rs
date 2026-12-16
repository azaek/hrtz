//! Simulated BITMOUSE mice: for the tests, and beside the real mice in a dev build
//! (`HRTZ_SIM=bitmouse`, a VXE R1 S on its cable; `bitmouse-receiver`, through its receiver;
//! `bitmouse-asleep`, its receiver with the mouse asleep). Each request is checked as it comes: a
//! question ATK's app asks, with its lengths and to its target, and "who" only ever asked.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, bail};
use parking_lot::Mutex;
use serde_json::Value;

use super::protocol::{self as p, ASKED, FRAME, PAYLOAD, REPORT_ID};
use crate::mice::{Board, DeviceState, Driver, Family, Finder};

/// An answer after its report ID, as long as report 8 is on the R1 S.
const ANSWER_LEN: usize = 126;

/// A VXE R1 S, on its cable or through its receiver.
pub struct Sim {
    pub receiver: bool,
    pub cid: u8,
    pub mid: u32,
    pub firmware: [u8; 3],
    pub receiver_firmware: [u8; 3],
    /// What `CONFIG` gives.
    pub config: [u8; 17],
    pub memory: Vec<u8>,
    pub battery: u8,
    pub charging: u8,
    /// No mouse is linked to the receiver.
    pub asleep: bool,
    /// The mouse stops answering after this many requests.
    pub falls_asleep_after: Option<usize>,
    /// The channel fails after this many requests: it was unplugged.
    pub fails_after: Option<usize>,
    /// Addresses whose reads it turns down.
    pub turns_down: Vec<u16>,
    /// Before each answer, a report of another ID and an answer to another command come.
    pub noise: bool,
    /// Every request, as sent.
    pub sent: Vec<Vec<u8>>,
    pub(super) waiting: VecDeque<Vec<u8>>,
    /// The last answer: the mouse leaves its bytes past the next one's length.
    pub(super) last: [u8; ANSWER_LEN],
}

impl Sim {
    pub fn r1s(receiver: bool) -> Self {
        let mut memory = vec![0u8; 4096];
        // The DPI table: stage 2 of 4 in use, 400, 800, 1,600 and 3,200 DPI, each its colour.
        memory[1] = 1;
        memory[2] = 4;
        for (i, (dpi, bgr)) in
            [(400u16, [0, 0, 0xFF]), (800, [0, 0xFF, 0]), (1600, [0xFF, 0, 0]), (3200, [0xFF, 0xFF, 0])]
                .into_iter()
                .enumerate()
        {
            let at = 3 + 8 * i;
            memory[at..at + 2].copy_from_slice(&dpi.to_le_bytes());
            memory[at + 2..at + 4].copy_from_slice(&dpi.to_le_bytes());
            memory[at + 4..at + 7].copy_from_slice(&bgr);
        }
        memory[74] = 4;
        memory[76..79].copy_from_slice(&[1, 2, 3]);
        for (i, b) in memory[82..112].iter_mut().enumerate() {
            *b = i as u8 + 0x10;
        }
        memory[2692..2694].copy_from_slice(&[0, 0]);
        Self {
            receiver,
            cid: 2,
            mid: 9,
            firmware: [1, 0, 14],
            receiver_firmware: [1, 0, 20],
            // 1,000 Hz, lift-off level 2, 120 s to sleep, 2 ms debounce.
            config: [0, 0, 0, 0, 0, 1, 0, 0, 0, 0x78, 0, 2, 0, 0, 0, 0, 0],
            memory,
            battery: 87,
            charging: 0,
            asleep: false,
            falls_asleep_after: None,
            fails_after: None,
            turns_down: Vec::new(),
            noise: false,
            sent: Vec::new(),
            waiting: VecDeque::new(),
            last: [0x5A; ANSWER_LEN],
        }
    }

    /// An answer to `cmd`, from `target`, as the mouse sends it: report 8, the rest of the last
    /// answer left past its data.
    fn answer(&mut self, cmd: u8, target: u8, turned_down: bool, data: &[u8]) {
        let mut a = self.last;
        a[..6].copy_from_slice(&[
            p::CODE,
            if turned_down { p::TURNED_DOWN } else { 0 },
            0x3A,
            target,
            cmd,
            data.len() as u8,
        ]);
        a[6..6 + data.len()].copy_from_slice(data);
        self.last = a;
        if self.noise {
            self.waiting.push_back(vec![9, 1, 2, 3]);
            let mut other = a;
            other[4] = 0x50;
            self.waiting.push_back([&[REPORT_ID][..], &other].concat());
        }
        self.waiting.push_back([&[REPORT_ID][..], &a].concat());
    }
}

impl super::Link for Sim {
    fn write(&mut self, report: &[u8]) -> Result<()> {
        if self.fails_after.is_some_and(|n| self.sent.len() >= n) {
            bail!("the device was unplugged");
        }
        assert_eq!(report.len(), FRAME + 1, "report 8 is sent whole");
        assert_eq!(report[0], REPORT_ID);
        let f = &report[1..];
        assert_eq!(f[0], p::checksum(f), "its sum");
        assert_eq!(f[1], p::CODE);
        let cmd = ASKED.iter().find(|c| c.id == f[5]).unwrap_or_else(|| panic!("command {} isn't a question", f[5]));
        assert_eq!(
            (f[2], f[6]),
            (cmd.request_len, cmd.answer_len),
            "command {}'s lengths, as ATK's app sends them",
            cmd.id
        );
        let to_mouse = if self.receiver { p::TARGET_MOUSE } else { p::TARGET_DEVICE };
        assert_eq!(f[4], if cmd.receiver { p::TARGET_DEVICE } else { to_mouse }, "command {}'s target", cmd.id);
        let data = &f[PAYLOAD..];
        if cmd.id == p::WHO.id {
            assert_eq!(data[0], 0, "who is only asked, never set");
        }
        self.sent.push(report.to_vec());

        // The receiver answers its own questions; the mouse's, only with the mouse linked and
        // awake, and on target 0 even through the receiver, as the 0x1216 does.
        let awake = !self.asleep && self.falls_asleep_after.is_none_or(|n| self.sent.len() <= n);
        let id = cmd.id;
        match id {
            _ if id == p::RECEIVER_VERSION.id => {
                let v = self.receiver_firmware;
                self.answer(id, 0, false, &v);
            }
            _ if id == p::LINKED.id => self.answer(id, 0, false, &[u8::from(!self.asleep)]),
            _ if id == p::DEVICE_TYPE.id => self.answer(id, 0, false, &[if self.receiver { 0 } else { 2 }]),
            _ if !awake => {}
            _ if id == p::WHO.id => {
                let [a, b, c, d] = self.mid.to_le_bytes();
                self.answer(id, 0, false, &[0, self.cid, a, b, c, d]);
            }
            _ if id == p::VERSION.id => {
                let v = self.firmware;
                self.answer(id, 0, false, &v);
            }
            _ if id == p::CONFIG.id => {
                let c = self.config;
                self.answer(id, 0, false, &c);
            }
            _ if id == p::BATTERY.id => self.answer(id, 0, false, &[self.battery]),
            _ if id == p::CHARGING.id => self.answer(id, 0, false, &[self.charging]),
            _ if id == p::ADDRESS.id => {
                let at = u16::from_le_bytes([data[0], data[1]]);
                let len = data[2] as usize;
                if self.turns_down.contains(&at) {
                    self.answer(id, 0, true, &[]);
                } else {
                    let mut d = data[..3].to_vec();
                    d.extend_from_slice(&self.memory[at as usize..at as usize + len]);
                    self.answer(id, 0, false, &d);
                }
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn read(&mut self, buf: &mut [u8], _wait: Duration) -> Result<usize> {
        // Nothing waiting is a wait that ran out: no time passes in a test.
        Ok(match self.waiting.pop_front() {
            Some(r) => {
                buf[..r.len()].copy_from_slice(&r);
                r.len()
            }
            None => 0,
        })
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
                let sim = match n.trim() {
                    "bitmouse" => Sim::r1s(false),
                    "bitmouse-receiver" => Sim::r1s(true),
                    "bitmouse-asleep" => Sim { asleep: true, ..Sim::r1s(true) },
                    _ => return None,
                };
                Some((format!("sim:{}", n.trim()), Arc::new(Mutex::new(sim))))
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
            *s = DeviceState { foreign: true, speaks: true, protocol: Some("bitmouse"), ..DeviceState::default() }
        });
        bail!("a simulated ATK mouse on its BITMOUSE protocol, so it's left alone");
    }

    fn count(&mut self) -> usize {
        0
    }

    fn read_only(&mut self, progress: &mut dyn FnMut(usize, usize)) -> Result<Value> {
        let mut sim = self.0.lock();
        let receiver = sim.receiver;
        super::read(&mut *sim, receiver, progress)
    }
}
