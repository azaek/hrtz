// From OpenMouse's mouse-protocol (https://github.com/OpenMouse-Project/mouse-protocol), commit
// d2b86affbfef125f9a3cac310931b872416c9d16: src/drivers/atk/bitmouse-hid.ts. Translated to Rust and
// modified for hrtz, 2026-12-17. Copyright (C) the OpenMouse contributors. AGPL-3.0-or-later.

//! A BITMOUSE mouse hrtz runs (`models`): met on its settings channel, then read and set as ATK's
//! app does. Each write is read back: a setting the mouse didn't keep is said, and what it holds
//! is shown.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};

use super::models::{self, Model};
use super::protocol::{self as p, Command};
use super::{Asking, Link, READ_LEN, Reply};
use crate::mice::model::{
    Capabilities, DpiCaps, DpiLight, DpiStage, LightEffect, PollingCaps, Range, SensorModeCaps, Settings,
};
use crate::mice::{Board, DeviceEvent, DeviceState, Driver, Follow, Reading};

/// How often the stage in use is read on the cable, for a press of the DPI button. Each time in
/// the tests, where no time passes.
#[cfg(not(test))]
const STAGE_EVERY: Duration = Duration::from_secs(1);
#[cfg(test)]
const STAGE_EVERY: Duration = Duration::ZERO;
/// How long past its sleep time a mouse left alone behind its receiver is asked whether it's still
/// there: asleep by then, so asking doesn't keep it awake. Zero in the tests, where no time passes.
#[cfg(not(test))]
const SLEEP_SLACK: Duration = Duration::from_secs(10);
#[cfg(test)]
const SLEEP_SLACK: Duration = Duration::ZERO;
/// How many requests a test report's trace keeps.
const TRACE: usize = 64;
/// Every rate ATK's app knows, lowest first: a connection carries those up to its own top.
const RATES: [u32; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
/// The DPI light's three brightnesses and speeds, as hrtz counts them (1 to 10, 1 to 5) and as the
/// mouse keeps them.
const BRIGHTNESS: [(u8, u8); 3] = [(1, 85), (5, 170), (10, 255)];
const SPEED: [(u8, u8); 3] = [(1, 10), (3, 15), (5, 20)];
/// The DPI ATK's app gives a stage it adds: a stage after the last has none.
const NEW_STAGE_DPI: u16 = 1600;

/// What meeting the mouse on a channel found.
pub(super) enum Met {
    /// A model hrtz runs.
    Runs(Box<dyn Driver>),
    /// Its receiver has no mouse awake behind it.
    Asleep,
    /// Another, or one that didn't answer on its cable: who it said it is, where it did.
    Other(Option<(u8, u32)>),
}

/// Meet the mouse on `link` (`receiver`: through its receiver), asking only what ATK's app asks to
/// tell who it is. A model hrtz runs is posted on `board`, its key under `prefix` (`bitmouse`, or
/// `sim/bitmouse` for a simulated one).
pub(super) fn meet(mut link: Box<dyn Link>, receiver: bool, prefix: &str, board: &Board) -> Result<Met> {
    let (kind, who) = {
        let mut a = Asking::new(&mut *link, receiver);
        a.drain()?;
        if receiver && a.ask("linked", p::LINKED, &[])?.and_then(|d| d.first().copied()) == Some(0) {
            return Ok(Met::Asleep);
        }
        let kind = a.ask("deviceType", p::DEVICE_TYPE, &[])?.and_then(|d| d.first().copied());
        (kind, a.ask("who", p::WHO, &[0])?.and_then(|d| p::who(&d)))
    };
    let Some((cid, mid)) = who else {
        return Ok(if receiver { Met::Asleep } else { Met::Other(None) });
    };
    let Some(model) = models::model(cid, mid) else {
        return Ok(Met::Other(Some((cid, mid))));
    };
    // Where its receiver is plugged in: a mouse used there is awake.
    #[cfg(windows)]
    let port = board.read().port.as_ref().map(|p| p.path.clone());
    #[cfg(not(windows))]
    let port: Option<String> = None;
    let caps = Capabilities { wake_by_input: receiver && port.is_some(), ..capabilities(model, receiver, kind) };
    board.set(|s| {
        *s = DeviceState {
            key: Some(format!("{prefix}/{cid}-{mid}")),
            connected: true,
            model: Some(model.name.to_string()),
            brand: Some(model.brand.to_string()),
            cid,
            mid: mid as u8,
            device_type: kind.unwrap_or(0),
            capabilities: Some(caps.clone()),
            #[cfg(windows)]
            port: s.port.take(),
            ..Default::default()
        }
    });
    board.publish(None);
    Ok(Met::Runs(Box::new(Connected {
        link,
        receiver,
        model,
        caps,
        lost: false,
        trace: VecDeque::new(),
        stage_read: None,
        told: Vec::new(),
        asleep: None,
        woke: false,
        linked: true,
        port,
        heard: Instant::now(),
        sleep_s: None,
    })))
}

/// What the model can do on this connection (`kind`, its device type: the top rate it carries).
fn capabilities(m: &Model, receiver: bool, kind: Option<u8>) -> Capabilities {
    let top = kind.map_or(1000, p::top_rate);
    let (min, max, step) = m.dpi;
    Capabilities {
        wired: !receiver,
        dpi: Some(DpiCaps {
            min,
            max,
            step,
            max_stages: p::STAGES as u8,
            colors: true,
            light: true,
            brightness_steps: Some(BRIGHTNESS.map(|(b, _)| b).to_vec()),
            speeds: Some(SPEED.map(|(s, _)| s).to_vec()),
            above: None,
        }),
        polling: Some(PollingCaps { rates: RATES.into_iter().filter(|hz| *hz <= top).collect() }),
        lod: (!m.lift_off.is_empty()).then(|| m.lift_off.iter().map(|(lod, _)| *lod).collect()),
        sensor_mode: (!m.sensor_modes.is_empty()).then(|| SensorModeCaps {
            modes: m.sensor_modes.iter().map(|(mode, _)| *mode).collect(),
            corded_from_hz: None,
            corded_when_wired: false,
            corded_by_choice: false,
        }),
        debounce_ms: Some(Range {
            min: m.debounce_ms.first().copied().unwrap_or(0) as u32,
            max: m.debounce_ms.last().copied().unwrap_or(0) as u32,
        }),
        debounce_choices_ms: Some(m.debounce_ms.to_vec()),
        motion_sync: true,
        angle_snapping: true,
        ripple_control: true,
        sleep_times_s: Some(m.sleep_s.to_vec()),
        battery: true,
        dpi_button: true,
        ..Capabilities::default()
    }
}

/// A BITMOUSE mouse hrtz runs, on its cable or through its receiver.
struct Connected {
    link: Box<dyn Link>,
    receiver: bool,
    model: &'static Model,
    caps: Capabilities,
    lost: bool,
    /// The last requests and their answers, for a test report.
    trace: VecDeque<Value>,
    /// When the stage in use was last read.
    stage_read: Option<Instant>,
    /// What the mouse told by itself, not yet followed.
    told: Vec<u8>,
    /// Since when it's been asleep behind its receiver while the receiver still holds its link: as
    /// it told, or as it didn't answer. The receiver keeps the link for 10 to 20 minutes after the
    /// mouse sleeps (#61).
    asleep: Option<Instant>,
    /// It woke, or told of a change that means reading it again.
    woke: bool,
    /// The receiver held its link when last asked.
    linked: bool,
    /// Its receiver's USB port, where raw input tells it's used.
    port: Option<String>,
    /// When the mouse last answered or told anything.
    heard: Instant,
    /// Its sleep time, as last read.
    sleep_s: Option<u32>,
}

impl Connected {
    /// Ask through `f`, keeping what was said and what the mouse told meanwhile; a failed channel
    /// is a lost one.
    fn asking<T>(&mut self, f: impl FnOnce(&mut Asking) -> Result<T>) -> Result<T> {
        let mut a = Asking::new(&mut *self.link, self.receiver);
        let r = f(&mut a);
        self.lost |= a.failed;
        if a.answered {
            self.heard = Instant::now();
        }
        for entry in a.asked {
            if self.trace.len() == TRACE {
                self.trace.pop_front();
            }
            self.trace.push_back(entry);
        }
        for what in a.told {
            self.hear(what);
        }
        r
    }

    /// Not used on its receiver's port, and not heard from, for its sleep time and a little more:
    /// it should be asleep. Its receiver says so only 10 to 20 minutes later (#61).
    fn left_alone(&self) -> bool {
        let (Some(port), Some(sleep)) = (self.port.as_deref(), self.sleep_s) else { return false };
        let Some(since) = Instant::now().checked_sub(Duration::from_secs(sleep.into()) + SLEEP_SLACK) else {
            return false;
        };
        self.heard <= since && !crate::mice::input::since(port, since)
    }

    /// Take in what the mouse told by itself. Through its receiver it's asleep from when it says so
    /// until it tells anything else, as ATK's app has it.
    fn hear(&mut self, what: u8) {
        match what {
            p::TOLD_ASLEEP if self.receiver => (self.asleep, self.woke) = (Some(Instant::now()), false),
            p::TOLD_DPI | p::TOLD_PROFILE | p::TOLD_AWAKE => {
                // A press of its DPI button only needs the stage read, unless it was asleep.
                self.woke |= self.asleep.is_some() || what != p::TOLD_DPI;
                self.asleep = None;
                self.heard = Instant::now();
            }
            _ => {}
        }
        self.told.push(what);
    }

    fn config(&mut self) -> Result<p::Config> {
        self.asking(|a| a.ask("config", p::CONFIG, &[]))?
            .as_deref()
            .and_then(p::Config::parse)
            .ok_or_else(|| anyhow!("The mouse didn't give its settings."))
    }

    fn table(&mut self) -> Result<p::Table> {
        let bytes = self.asking(|a| {
            let mut bytes = Vec::with_capacity(p::TABLE_LEN);
            let mut at = p::TABLE_AT;
            while bytes.len() < p::TABLE_LEN {
                let len = p::ADDRESS_CHUNK.min(p::TABLE_LEN - bytes.len());
                let Some(data) = a.ask("dpi", p::ADDRESS, &p::address(at, len))? else {
                    bail!("The mouse didn't give its DPI stages.");
                };
                bytes.extend_from_slice(p::address_data(&data, len)?);
                at += len as u16;
            }
            Ok(bytes)
        })?;
        p::Table::parse(&bytes).ok_or_else(|| anyhow!("The mouse didn't give its DPI stages."))
    }

    /// `len` bytes of its memory from `at`, as ATK's app reads them.
    fn memory(&mut self, what: &str, at: u16, len: usize) -> Result<Vec<u8>> {
        let data = self.asking(|a| a.ask(what, p::ADDRESS, &p::address(at, len)))?;
        let data = data.ok_or_else(|| anyhow!("The mouse didn't give its {what}."))?;
        Ok(p::address_data(&data, len)?.to_vec())
    }

    fn sensor_mode(&mut self) -> Result<u8> {
        Ok(self.memory("sensor mode", p::SENSOR_MODE_AT, 1)?[0])
    }

    fn light(&mut self) -> Result<p::Light> {
        p::Light::parse(&self.memory("DPI light", p::LIGHT_AT, 3)?)
            .ok_or_else(|| anyhow!("The mouse didn't give its DPI light."))
    }

    /// Write `cmd` with `data`; a write the mouse turns down is said.
    fn write(&mut self, what: &str, cmd: Command, data: &[u8]) -> Result<()> {
        match self.asking(|a| a.write(what, cmd, data))? {
            Reply::TurnedDown => bail!("The mouse turned down the change to its {what}."),
            _ => Ok(()),
        }
    }

    /// The DPI a stage brought into use gets, as ATK's app adds one.
    fn new_stage_dpi(&self) -> u16 {
        let (min, max, _) = self.model.dpi;
        NEW_STAGE_DPI.clamp(min as u16, max as u16)
    }

    /// The settings the mouse holds, as hrtz shows them. A stage after the last, which has no DPI,
    /// shows the one it would get if brought into use.
    fn settings(&self, c: &p::Config, t: &p::Table, mode: u8, light: p::Light) -> Settings {
        let count = t.count().max(1);
        Settings {
            polling_hz: p::polling(c.polling_code).map(u32::from),
            dpi_stage_count: Some(count as u8),
            dpi_stage: Some(t.current.min(count as u8 - 1)),
            stages: Some(
                t.stages
                    .iter()
                    .map(|s| DpiStage {
                        dpi: u32::from(if s.x == 0 { self.new_stage_dpi() } else { s.x }),
                        color: format!("#{:02X}{:02X}{:02X}", s.rgb[0], s.rgb[1], s.rgb[2]),
                    })
                    .collect(),
            ),
            dpi_light: Some(DpiLight {
                effect: match light.mode {
                    0 => LightEffect::Off,
                    1 => LightEffect::Breathing,
                    _ => LightEffect::Steady,
                },
                brightness: nearest(&BRIGHTNESS, light.brightness),
                speed: nearest(&SPEED, light.speed),
            }),
            lod: self.model.lift_off.iter().find(|(_, level)| *level == c.lift_off).map(|(lod, _)| *lod),
            sensor_mode: self.model.sensor_modes.iter().find(|(_, code)| *code == mode).map(|(m, _)| *m),
            debounce_ms: Some(c.debounce_ms),
            motion_sync: Some(c.motion_sync),
            angle_snapping: Some(c.angle_snapping),
            ripple_control: Some(c.ripple),
            sleep_s: Some(c.sleep_s as u32),
            ..Settings::default()
        }
    }

    /// Read the settings and post them.
    fn show(&mut self, board: &Board) -> Result<Settings> {
        let (c, t) = (self.config()?, self.table()?);
        let (mode, light) = (self.sensor_mode()?, self.light()?);
        let settings = self.settings(&c, &t, mode, light);
        self.sleep_s = settings.sleep_s;
        board.set(|s| s.settings = Some(settings.clone()));
        Ok(settings)
    }

    /// The DPI table `new` asks for, from the one the mouse holds: the stages in use set (one
    /// brought into use without a DPI gets ATK's app's), and those after them cleared (their
    /// colour kept), so the DPI button stops there, as ATK's app leaves them.
    fn table_for(&self, new: &Settings, now: &p::Table) -> Result<(Vec<p::Stage>, u8)> {
        let dpi = self.caps.dpi.as_ref().ok_or_else(|| anyhow!("This mouse has no DPI stages."))?;
        let count = new.dpi_stage_count.map_or(now.count().max(1), usize::from);
        if !(1..=p::STAGES).contains(&count) {
            bail!("This mouse has 1 to {} DPI stages.", p::STAGES);
        }
        let active = new.dpi_stage.unwrap_or(now.current);
        if usize::from(active) >= count {
            bail!("The stage in use must be one of the {count}.");
        }
        let mut stages = now.stages.clone();
        if let Some(asked) = &new.stages {
            for (stage, want) in stages.iter_mut().zip(asked).take(count) {
                if !dpi.holds(want.dpi) {
                    bail!("{} DPI isn't one this mouse has.", want.dpi);
                }
                let rgb = colour(&want.color).ok_or_else(|| anyhow!("{} isn't a colour.", want.color))?;
                let x = want.dpi as u16;
                // A stage set alike on both axes keeps them; one the maker's app set apart is
                // set alike once changed.
                let y = if stage.x == x { stage.y } else { x };
                *stage = p::Stage { x, y, rgb };
            }
        }
        let added = self.new_stage_dpi();
        for stage in stages.iter_mut().take(count).filter(|s| s.x == 0) {
            (stage.x, stage.y) = (added, added);
        }
        for after in stages.iter_mut().skip(count) {
            after.x = 0;
            after.y = 0;
        }
        Ok((stages, active))
    }

    /// Put the DPI table `new` asks for on the mouse: each stage that changed, the one to use last
    /// with its "apply", which moves the mouse onto it, as ATK's app does.
    fn write_table(&mut self, new: &Settings, now: &p::Table) -> Result<()> {
        let (stages, active) = self.table_for(new, now)?;
        let changed: Vec<usize> = (0..p::STAGES).filter(|&i| stages[i] != now.stages[i]).collect();
        for &i in changed.iter().filter(|&&i| i != usize::from(active)) {
            self.write("DPI stages", p::SET_DPI, &p::dpi_stage(i as u8, stages[i], false))?;
        }
        if changed.contains(&usize::from(active)) || active != now.current {
            self.write("DPI stages", p::SET_DPI, &p::dpi_stage(active, stages[usize::from(active)], true))?;
        }
        let kept = self.table()?;
        if kept.stages != stages {
            bail!("The mouse didn't keep its new DPI stages.");
        }
        if kept.current != active {
            bail!("The mouse stayed on stage {} instead of {}.", kept.current + 1, active + 1);
        }
        Ok(())
    }

    /// Write the rest `new` changes from `now`, each checked against what the mouse offers.
    fn write_config(&mut self, new: &Settings, now: &Settings) -> Result<()> {
        if let Some(hz) = new.polling_hz.filter(|hz| Some(*hz) != now.polling_hz) {
            let rates = self.caps.polling.as_ref().map(|p| p.rates.as_slice()).unwrap_or_default();
            let code = p::polling_code(hz).filter(|_| rates.contains(&hz));
            let code = code.ok_or_else(|| anyhow!("This mouse can't poll at {hz} Hz here."))?;
            self.write("polling rate", p::SET_POLLING, &[code])?;
            if self.config()?.polling_code != code {
                bail!("The mouse kept its polling rate instead of {hz} Hz.");
            }
        }
        if let Some(lod) = new.lod.filter(|l| Some(*l) != now.lod) {
            let (_, level) = *self
                .model
                .lift_off
                .iter()
                .find(|(l, _)| *l == lod)
                .ok_or_else(|| anyhow!("This mouse doesn't have a lift-off distance of {lod}."))?;
            self.write("lift-off distance", p::SET_LIFT_OFF, &[0, level - 1])?;
            if self.config()?.lift_off != level {
                bail!("The mouse kept its lift-off distance instead of {lod}.");
            }
        }
        if let Some(ms) = new.debounce_ms.filter(|ms| Some(*ms) != now.debounce_ms) {
            if !self.model.debounce_ms.contains(&ms) {
                bail!("This mouse doesn't have a debounce of {ms} ms.");
            }
            self.write("debounce", p::SET_DEBOUNCE, &[ms])?;
            if self.config()?.debounce_ms != ms {
                bail!("The mouse kept its debounce instead of {ms} ms.");
            }
        }
        if let Some(s) = new.sleep_s.filter(|s| Some(*s) != now.sleep_s) {
            if !self.model.sleep_s.contains(&s) {
                bail!("This mouse doesn't offer sleep after {s} s.");
            }
            self.write("sleep time", p::SET_SLEEP, &(s as u16).to_le_bytes())?;
            if u32::from(self.config()?.sleep_s) != s {
                bail!("The mouse kept its sleep time instead of {s} s.");
            }
        }
        if let Some(mode) = new.sensor_mode.filter(|m| Some(*m) != now.sensor_mode) {
            let (_, code) = *self
                .model
                .sensor_modes
                .iter()
                .find(|(m, _)| *m == mode)
                .ok_or_else(|| anyhow!("This mouse doesn't have that sensor mode."))?;
            self.write("sensor mode", p::SET_SENSOR_MODE, &[code])?;
            if self.sensor_mode()? != code {
                bail!("The mouse kept its sensor mode.");
            }
        }
        if let Some(light) = new.dpi_light.filter(|l| Some(*l) != now.dpi_light) {
            let want = p::Light {
                mode: match light.effect {
                    LightEffect::Off => 0,
                    LightEffect::Breathing => 1,
                    LightEffect::Steady => 2,
                },
                brightness: stored(&BRIGHTNESS, light.brightness)
                    .ok_or_else(|| anyhow!("This mouse's light doesn't have that brightness."))?,
                speed: stored(&SPEED, light.speed)
                    .ok_or_else(|| anyhow!("This mouse's light doesn't have that speed."))?,
            };
            self.write("DPI light", p::SET_LIGHT, &want.bytes())?;
            if self.light()? != want {
                bail!("The mouse kept its DPI light as it was.");
            }
        }
        let flags: [Flag; 3] = [
            (new.motion_sync, now.motion_sync, p::SET_MOTION_SYNC, "motion sync", |c| c.motion_sync),
            (new.angle_snapping, now.angle_snapping, p::SET_ANGLE_SNAPPING, "angle snapping", |c| c.angle_snapping),
            (new.ripple_control, now.ripple_control, p::SET_RIPPLE, "ripple control", |c| c.ripple),
        ];
        for (want, held, cmd, what, read) in flags {
            if let Some(on) = want.filter(|on| Some(*on) != held) {
                self.write(what, cmd, &[u8::from(on)])?;
                if read(&self.config()?) != on {
                    bail!("The mouse left {what} {}.", if on { "off" } else { "on" });
                }
            }
        }
        Ok(())
    }
}

/// A switch: as asked, as held, its write, its name, and where the settings keep it.
type Flag = (Option<bool>, Option<bool>, Command, &'static str, fn(&p::Config) -> bool);

/// hrtz's step for a value the mouse keeps: the one it's nearest.
fn nearest(steps: &[(u8, u8)], kept: u8) -> u8 {
    steps.iter().min_by_key(|(_, k)| k.abs_diff(kept)).map_or(1, |(step, _)| *step)
}

/// The value the mouse keeps for hrtz's `step`, where it offers it.
fn stored(steps: &[(u8, u8)], step: u8) -> Option<u8> {
    steps.iter().find(|(s, _)| *s == step).map(|(_, kept)| *kept)
}

/// `#RRGGBB` as its three bytes.
fn colour(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() != 6 {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

impl Driver for Connected {
    fn lost(&self) -> bool {
        self.lost
    }

    /// On its cable the mouse is always there. Through its receiver, the receiver is asked whether
    /// it's linked: the mouse itself isn't asked, so asking doesn't wake it. Linked, it can still be
    /// asleep: it said so, or it didn't answer. Left alone past its sleep time, it's asked once, as
    /// it doesn't say it fell asleep (#61). It's awake once it tells anything or is used. Once the
    /// receiver lets go of it, the link says, and the mouse is awake when linked again.
    fn online(&mut self) -> Result<bool> {
        if !self.receiver {
            return Ok(true);
        }
        let linked = self.asking(|a| a.ask("linked", p::LINKED, &[]));
        if self.lost {
            return Err(linked.err().unwrap_or_else(|| anyhow!("The receiver is gone.")));
        }
        let linked = linked?.and_then(|d| d.first().copied()).is_some_and(|l| l != 0);
        let used = |t| self.port.as_deref().is_some_and(|port| crate::mice::input::since(port, t));
        if !linked {
            self.asleep = None;
        } else if !self.linked || self.asleep.is_some_and(used) {
            (self.asleep, self.woke) = (None, true);
        } else if self.asleep.is_none() && self.left_alone() {
            let answer = self.asking(|a| a.ask("awake", p::VERSION, &[]));
            if self.lost {
                return Err(answer.err().unwrap_or_else(|| anyhow!("The receiver is gone.")));
            }
            if answer?.is_none() {
                self.asleep = Some(Instant::now());
            }
        }
        self.linked = linked;
        Ok(linked && self.asleep.is_none())
    }

    /// Through its receiver, a mouse that doesn't answer while linked is asleep (hrtz opened while
    /// it slept, #61), unless it just woke: then it's given another try.
    fn load(&mut self, board: &Board) -> Result<()> {
        let woke = std::mem::take(&mut self.woke);
        let read = self.asking(|a| a.ask("version", p::VERSION, &[]));
        let read = read.and_then(|version| self.show(board).map(|_| version));
        if read.is_err() && self.receiver && !self.lost && !woke {
            self.asleep = Some(Instant::now());
        }
        let firmware = read?.as_deref().and_then(p::version);
        self.stage_read = Some(Instant::now());
        board.set(|s| {
            s.online = true;
            s.firmware = firmware;
        });
        board.publish(None);
        Ok(())
    }

    fn battery(&mut self) -> Result<Reading> {
        let (level, charging) =
            self.asking(|a| Ok((a.ask("battery", p::BATTERY, &[])?, a.ask("charging", p::CHARGING, &[])?)))?;
        let level = level.and_then(|d| d.first().copied()).filter(|l| *l <= 100);
        let level = level.ok_or_else(|| anyhow!("The mouse didn't say how full its battery is."))?;
        let charging = charging.and_then(|d| d.first().copied()).is_some_and(|c| c != 0);
        Ok(Reading { level, charging, millivolts: 0, by_voltage: false, steady: true })
    }

    /// What the mouse told by itself (a press of its DPI button, falling asleep, waking), then the
    /// stage in use when it told of one. On its cable the stage is also read every second, in case
    /// it didn't tell; through its receiver it isn't, as ATK's app doesn't ask: asking that often
    /// keeps the mouse from sleeping.
    fn changes(&mut self, board: &Board, loaded: bool) -> Result<Follow> {
        let mut buf = [0u8; READ_LEN];
        for _ in 0..64 {
            let n = self.link.read(&mut buf, Duration::ZERO);
            if n.is_err() {
                self.lost = true;
            }
            let n = n?;
            if n == 0 {
                break;
            }
            // Past its report ID, as a request: a sum, then 0x73 and what it tells.
            if n >= 4 && buf[0] == p::REPORT_ID && buf[2] == p::TOLD {
                self.hear(buf[3]);
            }
        }
        let told = std::mem::take(&mut self.told);
        if self.asleep.is_some() {
            return Ok(Follow::default());
        }
        if self.woke {
            return Ok(Follow { load: true, ..Default::default() });
        }
        let due = told.contains(&p::TOLD_DPI)
            || (!self.receiver && self.stage_read.is_none_or(|t| t.elapsed() >= STAGE_EVERY));
        if !loaded || !board.read().online || !due {
            return Ok(Follow::default());
        }
        self.stage_read = Some(Instant::now());
        let current = self.asking(|a| a.ask("stage", p::ADDRESS, &p::address(p::TABLE_AT, 1)))?;
        let Some(stage) = current.as_deref().and_then(|d| p::address_data(d, 1).ok()).map(|b| b[0]) else {
            return Ok(Follow::default());
        };
        let held = board.read().settings.clone().unwrap_or_default();
        if held.dpi_stage == Some(stage) {
            return Ok(Follow::default());
        }
        if held.dpi_stage_count.is_none_or(|n| stage >= n) {
            // A stage hrtz doesn't show: the maker's app changed the stages. Read them all again.
            return Ok(Follow { load: true, ..Default::default() });
        }
        let dpi = held.stages.as_ref().and_then(|s| s.get(stage as usize)).map_or(0, |s| s.dpi);
        board.set(|s| {
            if let Some(x) = s.settings.as_mut() {
                x.dpi_stage = Some(stage);
            }
        });
        board.publish(Some(DeviceEvent::Dpi { stage, dpi }));
        Ok(Follow::default())
    }

    /// Write what `new` changes, each checked first against what the mouse offers and read back
    /// after. What the mouse holds is posted either way.
    fn apply(&mut self, board: &Board, new: &Settings) -> Result<()> {
        let now = board.read().settings.clone().ok_or_else(|| anyhow!("The mouse's settings aren't read yet."))?;
        let t = self.table()?;
        let stages = new.stages.as_ref().is_some_and(|s| Some(s) != now.stages.as_ref())
            || new.dpi_stage_count.is_some_and(|n| Some(n) != now.dpi_stage_count)
            || new.dpi_stage.is_some_and(|n| Some(n) != now.dpi_stage);
        let mut done = if stages { self.write_table(new, &t) } else { Ok(()) };
        if done.is_ok() {
            done = self.write_config(new, &now);
        }
        let shown = self.show(board);
        if let Ok(s) = &shown
            && s.polling_hz != now.polling_hz
            && let Some(hz) = s.polling_hz
        {
            board.publish(Some(DeviceEvent::Polling { hz }));
        }
        done?;
        shown.map(|_| ())
    }

    fn report(&mut self, _board: &Board) -> Result<Value> {
        super::read(&mut *self.link, self.receiver, &mut |_, _| {})
    }

    fn trace(&mut self) -> Value {
        json!({ "said": self.trace })
    }

    /// Its memory is read in pieces, as ATK's app reads it, not whole.
    fn reads_whole_memory(&self) -> bool {
        false
    }
}
