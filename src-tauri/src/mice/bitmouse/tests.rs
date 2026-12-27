// The captured answers below are from OpenMouse's mouse-protocol
// (https://github.com/OpenMouse-Project/mouse-protocol), commit
// d2b86affbfef125f9a3cac310931b872416c9d16: src/drivers/atk/bitmouse-protocol.test.ts, an ATK ZERO's.
// Translated to Rust and modified for hrtz, 2026-12-16. Copyright (C) the OpenMouse contributors.
// AGPL-3.0-or-later.

use super::protocol as p;
use super::sim::Sim;
use super::*;

fn memory_of(v: &Value) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD.decode(v["memory"].as_str().unwrap()).unwrap()
}

/// Each request's command and target.
fn sent(m: &Sim) -> Vec<(u8, u8)> {
    m.sent.iter().map(|r| (r[6], r[5])).collect()
}

fn bytes(hex: &str) -> Vec<u8> {
    hex.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
}

/// A captured answer, as the mouse sends it: 63 bytes.
fn captured(prefix: &[u8]) -> Vec<u8> {
    let mut a = prefix.to_vec();
    a.resize(63, 0);
    a
}

#[test]
fn a_request_carries_its_command_target_lengths_and_sum() {
    let r = p::request(p::VERSION, p::TARGET_MOUSE, &[]);
    assert_eq!(r.len(), 64);
    assert_eq!(r[0], p::REPORT_ID);
    let f = &r[1..];
    assert_eq!(&f[1..7], &[0x72, 5, 0, 1, 28, 3]);
    assert_eq!(f[0], (0x72u32 + 5 + 1 + 28 + 3) as u8, "the low byte of the sum of the rest");
    let who = p::request(p::WHO, p::TARGET_DEVICE, &[0]);
    assert_eq!(&who[2..9], &[0x72, 8, 0, 0, 74, 6, 0]);
}

#[test]
fn captured_answers_decode() {
    // An ATK ZERO at 2,000 Hz, motion sync on, 30 minutes to sleep, 4 ms debounce.
    let config = p::answer(&captured(&[
        0x72, 0x00, 0x3a, 0x00, 0x09, 0x11, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x01, 0x01, 0x01, 0x08, 0x07, 0x04,
    ]))
    .unwrap();
    assert_eq!(config.command, 9);
    let c = p::config(&config.data).unwrap();
    assert_eq!(c["pollingHz"], 2000);
    assert_eq!(c["motionSync"], true);
    assert_eq!(c["sleepSeconds"], 1800);
    assert_eq!(c["debounceMs"], 4);
    assert_eq!(c["liftOffLevel"], 1);

    let who = p::answer(&captured(&[0x72, 0x00, 0x3a, 0x00, 0x4a, 0x06, 0x00, 0x01, 0x01, 0x00, 0x00, 0x00])).unwrap();
    assert_eq!(p::who(&who.data), Some((1, 1)));
    assert_eq!(named(1, 1), Some("ATK ZERO"));

    let mouse = p::answer(&captured(&[0x72, 0x00, 0x3a, 0x00, 0x1c, 0x03, 0x03, 0x00, 0x03, 0xff])).unwrap();
    let receiver = p::answer(&captured(&[0x72, 0x00, 0x3a, 0x00, 0x88, 0x03, 0x03, 0x00, 0x02, 0x43])).unwrap();
    assert_eq!(p::version(&mouse.data).as_deref(), Some("3.0.3"));
    assert_eq!(p::version(&receiver.data).as_deref(), Some("3.0.2"));
}

#[test]
fn an_answer_is_cut_to_its_length_and_a_refusal_is_told() {
    // The byte after the one asked for is the last answer's.
    let a = p::answer(&captured(&[0x72, 0x00, 0x3a, 0x00, 0x1a, 0x01, 0x03, 0x99])).unwrap();
    assert_eq!(a.data, [0x03]);
    assert_eq!(a.frame, [0x72, 0x00, 0x3a, 0x00, 0x1a, 0x01, 0x03]);
    // One that says it has more than came.
    assert_eq!(p::answer(&[0x72, 0x00, 0x3a, 0x00, 0x1c, 0x40, 0x03, 0x00]).unwrap().data, [0x03, 0x00]);
    assert!(p::answer(&captured(&[0x72, 0xff, 0x3a, 0x00, 0x1c, 0x00])).unwrap().turned_down);
    assert!(p::answer(&captured(&[0x55, 0x00])).is_none());
    assert!(p::answer(&[0x72, 0x00]).is_none());
}

#[test]
fn a_wired_r1_s_gives_who_it_is_its_firmware_settings_and_memory() {
    let mut m = Sim::r1s(false);
    let mut told = Vec::new();
    let v = read(&mut m, false, &mut |done, total| told.push((done, total))).unwrap();
    assert_eq!(v["protocol"], "bitmouse");
    assert_eq!(v["answered"], true);
    assert_eq!(v["asleep"], false);
    assert!(v["stopped"].is_null(), "{}", v["stopped"]);
    assert_eq!(v["model"], json!({ "cid": 2, "mid": 9 }));
    assert_eq!(v["knownAs"], "VXE R1 S NK");
    assert_eq!(v["firmware"], "1.0.14");
    assert!(v["receiverFirmware"].is_null());
    assert_eq!(v["deviceType"], json!({ "code": 2, "name": "wired1K" }));
    let s = &v["settings"];
    assert_eq!(s["pollingHz"], 1000);
    assert_eq!(s["config"]["sleepSeconds"], 120);
    assert_eq!(s["config"]["liftOffLevel"], 2);
    assert_eq!(s["battery"], json!({ "level": 87, "charging": false }));
    assert_eq!(s["dpi"]["current"], 1);
    assert_eq!(s["dpi"]["count"], 8, "the table's size, as the R1 S gives it");
    assert_eq!(s["dpi"]["stages"][2], json!({ "x": 1600, "y": 1600, "rgb": "0000FF" }));
    assert_eq!(v["memorySize"], MEMORY);
    assert_eq!(v["memoryWanted"], MEMORY);
    let memory = memory_of(&v);
    assert_eq!(memory[..70], m.memory[1..71], "the DPI table first");
    assert_eq!(memory[70..72], [4, 0], "then the sensor mode and long range");
    assert_eq!(v["named"]["sensorAngle"], "72 00 3A 00 17 05 84 0A 02 00 00");
    assert_eq!(told.first(), Some(&(0, 6 + ADDRESS_READS.len())));
    assert_eq!(told.last(), Some(&(6 + ADDRESS_READS.len(), 6 + ADDRESS_READS.len())));
    assert!(sent(&m).iter().all(|&(_, target)| target == p::TARGET_DEVICE), "on its cable, all to the mouse");
}

#[test]
fn through_its_receiver_the_mouse_is_asked_on_target_1_and_the_receiver_on_0() {
    let mut m = Sim::r1s(true);
    let v = read(&mut m, true, &mut |_, _| {}).unwrap();
    assert_eq!(v["answered"], true);
    assert_eq!(v["wired"], false);
    assert_eq!(v["receiverFirmware"], "1.0.20");
    assert_eq!(v["linked"], 1);
    assert_eq!(v["deviceType"]["name"], "dongle1K");
    assert_eq!(v["memorySize"], MEMORY);
    let s = sent(&m);
    assert_eq!(&s[..3], &[(136, 0), (129, 0), (26, 0)], "the receiver's own first");
    assert!(s[3..].iter().all(|&(_, target)| target == p::TARGET_MOUSE));
}

#[test]
fn who_the_mouse_is_is_only_ever_asked() {
    for receiver in [false, true] {
        let mut m = Sim::r1s(receiver);
        read(&mut m, receiver, &mut |_, _| {}).unwrap();
        let who: Vec<_> = m.sent.iter().filter(|r| r[6] == 74).collect();
        assert_eq!(who.len(), 1);
        // A request 8 long with 0 asks; ATK's app sets it with 7 and 1.
        assert_eq!((who[0][3], who[0][8]), (8, 0));
    }
}

#[test]
fn nothing_but_atk_s_questions_is_sent() {
    // The simulated mouse checks each request as it comes; this is every command sent.
    let mut m = Sim::r1s(true);
    read(&mut m, true, &mut |_, _| {}).unwrap();
    let mut ids: Vec<u8> = m.sent.iter().map(|r| r[6]).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids, [7, 9, 15, 23, 26, 28, 74, 129, 136]);
    // Every address read is one ATK's app makes.
    for r in m.sent.iter().filter(|r| r[6] == 23) {
        let (at, len) = (u16::from_le_bytes([r[8], r[9]]), r[10] as usize);
        assert!(ADDRESS_READS.iter().any(|&(_, a, l)| (a, l) == (at, len)), "0x{at:X} for {len}");
    }
}

#[test]
fn a_mouse_asleep_behind_its_receiver_is_waited_for() {
    let mut m = Sim { asleep: true, ..Sim::r1s(true) };
    let v = read(&mut m, true, &mut |_, _| {}).unwrap();
    assert_eq!(v["asleep"], true);
    assert_eq!(v["answered"], false);
    assert_eq!(v["linked"], 0);
    assert_eq!(sent(&m), [(136, 0), (129, 0)], "nothing asked of the mouse");
}

#[test]
fn a_mouse_that_falls_asleep_partway_is_left_at_three_unanswered() {
    let mut m = Sim { falls_asleep_after: Some(10), ..Sim::r1s(false) };
    let v = read(&mut m, false, &mut |_, _| {}).unwrap();
    assert_eq!(v["answered"], true);
    assert_eq!(v["fellAsleep"], true);
    assert_eq!(v["stopped"], "The mouse stopped answering.");
    assert_eq!(m.sent.len(), 13, "ten answered, three not, then no more");
    assert!(v["memorySize"].as_u64().unwrap() < MEMORY as u64);
}

#[test]
fn a_mouse_that_doesnt_answer_on_its_cable_is_left_as_it_was() {
    let mut m = Sim { falls_asleep_after: Some(1), ..Sim::r1s(false) };
    let v = read(&mut m, false, &mut |_, _| {}).unwrap();
    assert_eq!(v["answered"], false);
    assert_eq!(v["asleep"], false);
    assert_eq!(v["stopped"], "It didn't answer as ATK's mice on this protocol do.");
    assert_eq!(sent(&m), [(26, 0), (74, 0)]);
}

#[test]
fn answers_to_other_questions_are_passed_over() {
    let mut m = Sim { noise: true, ..Sim::r1s(true) };
    let v = read(&mut m, true, &mut |_, _| {}).unwrap();
    assert_eq!(v["knownAs"], "VXE R1 S NK");
    assert_eq!(memory_of(&v), memory_of(&read(&mut Sim::r1s(true), true, &mut |_, _| {}).unwrap()));
}

#[test]
fn a_read_turned_down_is_noted_and_the_rest_go_on() {
    let mut m = Sim { turns_down: vec![2692], ..Sim::r1s(false) };
    let v = read(&mut m, false, &mut |_, _| {}).unwrap();
    assert_eq!(v["memorySize"], MEMORY - 2);
    let last = v["asked"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["what"], "sensorAngle");
    assert_eq!(last["error"], "turned down");
    assert!(v["stopped"].is_null());
}

#[test]
fn a_mouse_unplugged_partway_keeps_what_was_read() {
    let mut m = Sim { fails_after: Some(8), ..Sim::r1s(false) };
    let v = read(&mut m, false, &mut |_, _| {}).unwrap();
    assert!(v["stopped"].as_str().unwrap().contains("unplugged"), "{}", v["stopped"]);
    assert_eq!(v["knownAs"], "VXE R1 S NK");
    assert_eq!(v["memorySize"], 20, "two of the DPI table's reads");
}

#[test]
fn the_r1_s_channel_has_report_8_both_ways() {
    // From an owner's report (issue #61): the receiver's and the cable's vendor collection.
    let d = bytes(
        "06 05 FF 09 01 A1 01 09 00 A1 00 85 08 09 02 15 00 25 FF 75 08 95 3F 81 00 19 00 29 FF 15 00 25 FF 75 08 95 3F 81 00 19 00 29 3E 15 00 25 FF 75 08 95 3F 91 02 C0 C0",
    );
    assert_eq!(crate::mice::declared_ids(&d, crate::mice::OUTPUT), [8]);
    assert_eq!(crate::mice::declared_ids(&d, crate::mice::INPUT), [8]);
}

#[test]
fn a_connection_offers_the_rates_atk_s_app_offers_on_it() {
    // A 1K receiver or cable, a 2K, 4K or 8K receiver, an 8K cable.
    assert_eq!([0, 2, 4, 1, 5, 3].map(p::top_rate), [1000, 1000, 2000, 4000, 8000, 8000]);
    // ATK's app offers nothing past 1,000 Hz on a cable that says 2K or 4K.
    assert_eq!([6, 7].map(p::top_rate), [1000, 1000]);
    assert_eq!(p::polling_code(500), Some(1));
    assert_eq!(p::polling_code(8000), Some(4));
    assert_eq!(p::polling_code(600), None);
}

#[test]
fn the_catalog_knows_the_r1_s_and_its_receiver() {
    assert_eq!(named(2, 9), Some("VXE R1 S NK"));
    assert_eq!(named(2, 18), None, "one ATK's app calls only \"Mouse\"");
    assert!(is_receiver(0x1216, "NK mouse NANO dongle"));
    assert!(!is_receiver(0x124D, "VXE R1 S NK"));
    assert!(catalog::WIRED.contains(&0x124D));
    assert!(catalog::RECEIVERS.iter().all(|r| !catalog::WIRED.contains(r)));
    // Neither is one hrtz runs on CompX's channel, so this family takes them.
    assert!(!crate::mice::compx::atk::listed(0x1216) && !crate::mice::compx::atk::listed(0x124D));
}

// ---- the driver, against a simulated R1 S -------------------------------------------------------

mod driver {
    use std::sync::Arc;

    use parking_lot::{Mutex, RwLock};

    use super::super::protocol as p;
    use super::super::sim::{Sim, SimFinder};
    use crate::battery_log::BatteryLog;
    use crate::mice::model::{DpiLight, LightEffect, Lod, SensorMode, Settings};
    use crate::mice::{DeviceEvent, DeviceState, Notify, Worker};

    type Seen = Arc<Mutex<Vec<(DeviceState, Option<DeviceEvent>)>>>;

    struct Rig {
        w: Worker,
        mouse: Arc<Mutex<Sim>>,
        seen: Seen,
    }

    impl Rig {
        fn new(m: Sim) -> Self {
            let mouse = Arc::new(Mutex::new(Sim { writable: true, ..m }));
            let seen: Seen = Arc::default();
            let sink = seen.clone();
            let notify: Notify = Arc::new(move |s, e| sink.lock().push((s.clone(), e)));
            let state = Arc::new(RwLock::new(DeviceState::default()));
            let log = Arc::new(Mutex::new(BatteryLog::load(None)));
            let finder = SimFinder { mouse: mouse.clone(), asleep: false };
            let mut w = Worker::new(Box::new(finder), state, notify, None, log);
            w.housekeeping();
            Self { w, mouse, seen }
        }

        fn state(&self) -> DeviceState {
            self.w.snapshot()
        }

        fn settings(&self) -> Settings {
            self.state().settings.expect("settings read")
        }

        /// How many requests and notices so far.
        fn mark(&self) -> (usize, usize) {
            (self.mouse.lock().sent.len(), self.seen.lock().len())
        }

        /// Each request's command and target since `from`.
        fn sent_since(&self, from: usize) -> Vec<(u8, u8)> {
            self.mouse.lock().sent[from..].iter().map(|r| (r[6], r[5])).collect()
        }

        fn events_since(&self, from: usize) -> Vec<DeviceEvent> {
            self.seen.lock()[from..].iter().filter_map(|x| x.1.clone()).collect()
        }

        fn apply(&mut self, f: impl FnOnce(&mut Settings)) -> anyhow::Result<Settings> {
            let mut new = self.settings();
            f(&mut new);
            self.w.apply_settings(&new)
        }

        /// Stage `i` of the table as the mouse holds it: its X, its Y and its colour (R, G, B).
        fn stage(&self, i: usize) -> (u16, u16, [u8; 3]) {
            let m = self.mouse.lock();
            let at = 3 + 8 * i;
            let s = &m.memory[at..at + 8];
            (u16::from_le_bytes([s[0], s[1]]), u16::from_le_bytes([s[2], s[3]]), [s[6], s[5], s[4]])
        }
    }

    fn dpis(s: &Settings) -> Vec<u32> {
        s.stages.as_ref().unwrap().iter().map(|x| x.dpi).collect()
    }

    fn writes(sent: &[(u8, u8)]) -> Vec<u8> {
        sent.iter().map(|&(cmd, _)| cmd).filter(|c| p::WRITES.iter().any(|w| w.id == *c)).collect()
    }

    #[test]
    fn an_r1_s_on_its_cable_is_run_with_what_it_holds() {
        let r = Rig::new(Sim::r1s(false));
        let s = r.state();
        assert!(s.connected && s.online && !s.foreign);
        assert_eq!(s.key.as_deref(), Some("sim/bitmouse/2-9"));
        assert_eq!((s.brand.as_deref(), s.model.as_deref()), (Some("VXE"), Some("R1 S NK")));
        assert_eq!(s.firmware.as_deref(), Some("1.0.14"));
        assert_eq!(s.battery.map(|b| b.raw_level), Some(87));
        let caps = s.capabilities.unwrap();
        assert!(caps.wired);
        assert_eq!(caps.polling.unwrap().rates, [125, 250, 500, 1000], "a 1K connection");
        let dpi = caps.dpi.unwrap();
        assert_eq!((dpi.min, dpi.max, dpi.step, dpi.max_stages), (200, 15000, 100, 8));
        assert!(dpi.colors && dpi.light);
        assert_eq!(caps.lod, None, "ATK's app shows no lift-off for its sensor");
        assert_eq!(caps.sensor_mode.unwrap().modes, [SensorMode::Lp, SensorMode::Hp]);
        assert_eq!(caps.debounce_choices_ms, Some(vec![1, 2, 4, 8, 15, 20]));
        assert!(!caps.long_range && caps.sensor_angle_deg.is_none() && caps.buttons.is_none());
        let set = r.settings();
        assert_eq!(set.polling_hz, Some(1000));
        assert_eq!(dpis(&set), [400, 800, 1600, 3200, 1600, 1600, 1600, 1600], "those after, as they'd be added");
        assert_eq!((set.dpi_stage_count, set.dpi_stage), (Some(4), Some(1)));
        assert_eq!(set.stages.as_ref().unwrap()[2].color, "#0000FF");
        assert_eq!(set.debounce_ms, Some(2));
        assert_eq!(set.sleep_s, Some(120));
        assert_eq!(set.lod, None);
        assert_eq!(set.sensor_mode, Some(SensorMode::Hp));
        assert_eq!(set.dpi_light, Some(DpiLight { effect: LightEffect::Steady, brightness: 5, speed: 3 }));
        assert_eq!((set.motion_sync, set.angle_snapping, set.ripple_control), (Some(false), Some(false), Some(false)));
        assert!(writes(&r.sent_since(0)).is_empty(), "meeting and reading it writes nothing");
    }

    #[test]
    fn through_its_receiver_the_receiver_says_whether_it_is_awake() {
        let mut r = Rig::new(Sim::r1s(true));
        let s = r.state();
        assert!(s.online && !s.capabilities.unwrap().wired);
        assert_eq!(s.key.as_deref(), Some("sim/bitmouse/2-9"));
        r.mouse.lock().asleep = true;
        let (from, _) = r.mark();
        r.w.housekeeping();
        assert!(!r.state().online);
        assert_eq!(r.sent_since(from), [(129, 0)], "only the receiver is asked");
        r.mouse.lock().asleep = false;
        r.w.housekeeping();
        assert!(r.state().online);
    }

    #[test]
    fn a_mouse_asleep_behind_its_receiver_is_waited_for() {
        let r = Rig::new(Sim { asleep: true, ..Sim::r1s(true) });
        let s = r.state();
        assert!(!s.connected && s.waiting && !s.foreign);
        assert!(r.sent_since(0).iter().all(|&(_, target)| target == p::TARGET_DEVICE), "the mouse isn't asked");
    }

    #[test]
    fn another_of_atk_s_mice_is_left_alone_for_inspect_a_mouse() {
        let r = Rig::new(Sim { cid: 1, mid: 1, ..Sim::r1s(false) });
        let s = r.state();
        assert!(s.foreign && s.speaks && !s.connected);
        assert_eq!(s.protocol, Some("bitmouse"));
        assert_eq!((s.cid, s.mid), (1, 1));
        assert_eq!(r.sent_since(0), [(26, 0), (74, 0)], "how it's connected and who it is, nothing more");
    }

    #[test]
    fn settings_are_written_as_atk_s_app_writes_them_and_read_back() {
        let mut r = Rig::new(Sim::r1s(true));
        let (from, seen) = r.mark();
        let s = r
            .apply(|s| {
                s.polling_hz = Some(500);
                s.debounce_ms = Some(4);
                s.sleep_s = Some(300);
                s.sensor_mode = Some(SensorMode::Lp);
                s.dpi_light = Some(DpiLight { effect: LightEffect::Breathing, brightness: 10, speed: 5 });
                s.motion_sync = Some(true);
                s.angle_snapping = Some(true);
                s.ripple_control = Some(true);
            })
            .unwrap();
        assert_eq!(s.polling_hz, Some(500));
        assert_eq!(s.debounce_ms, Some(4));
        assert_eq!(s.sleep_s, Some(300));
        assert_eq!(s.sensor_mode, Some(SensorMode::Lp));
        assert_eq!(s.dpi_light, Some(DpiLight { effect: LightEffect::Breathing, brightness: 10, speed: 5 }));
        assert_eq!((s.motion_sync, s.angle_snapping, s.ripple_control), (Some(true), Some(true), Some(true)));
        let m = r.mouse.lock();
        assert_eq!(m.config[2], 1, "500 Hz's code");
        assert_eq!(&m.config[6..12], &[1, 1, 1, 0x2C, 0x01, 4]);
        assert_eq!(m.memory[74], 0, "the basic mode");
        assert_eq!(&m.memory[76..79], &[1, 255, 20], "breathing, high, fast");
        drop(m);
        let sent = r.sent_since(from);
        assert_eq!(writes(&sent), [1, 22, 21, 31, 20, 13, 11, 12]);
        assert!(
            sent.iter().filter(|&&(cmd, _)| cmd != p::LINKED.id).all(|&(_, target)| target == p::TARGET_MOUSE),
            "all to the mouse behind its receiver, but for asking the receiver whether it's linked"
        );
        assert!(r.events_since(seen).iter().any(|e| matches!(e, DeviceEvent::Polling { hz: 500 })));
    }

    #[test]
    fn a_stage_s_dpi_is_written_alone_and_the_mouse_stays_on_its_stage() {
        let mut r = Rig::new(Sim::r1s(false));
        let (from, _) = r.mark();
        let s = r
            .apply(|s| {
                let stages = s.stages.as_mut().unwrap();
                stages[2].dpi = 1700;
                stages[2].color = "#112233".into();
            })
            .unwrap();
        assert_eq!(dpis(&s)[..4], [400, 800, 1700, 3200]);
        assert_eq!(s.dpi_stage, Some(1));
        assert_eq!(r.stage(2), (1700, 1700, [0x11, 0x22, 0x33]));
        let sets: Vec<_> =
            r.mouse.lock().sent[from..].iter().filter(|q| q[6] == 2).map(|q| q[8..18].to_vec()).collect();
        assert_eq!(sets, [vec![2, 0xA4, 0x06, 0xA4, 0x06, 0x33, 0x22, 0x11, 0, 0]], "stage 2, not applied");
    }

    #[test]
    fn another_stage_is_used_by_applying_it() {
        let mut r = Rig::new(Sim::r1s(false));
        let (from, _) = r.mark();
        let s = r.apply(|s| s.dpi_stage = Some(3)).unwrap();
        assert_eq!(s.dpi_stage, Some(3));
        assert_eq!(r.mouse.lock().memory[1], 3);
        let sets: Vec<_> = r.mouse.lock().sent[from..].iter().filter(|q| q[6] == 2).map(|q| (q[8], q[17])).collect();
        assert_eq!(sets, [(3, 1)], "stage 3 sent again as it is, applied");
        assert_eq!(dpis(&s)[..4], [400, 800, 1600, 3200], "nothing else changed");
    }

    #[test]
    fn a_stage_removed_ends_the_cycle_and_one_added_comes_back() {
        let mut r = Rig::new(Sim::r1s(false));
        let s = r.apply(|s| s.dpi_stage_count = Some(3)).unwrap();
        assert_eq!(s.dpi_stage_count, Some(3));
        assert_eq!(r.stage(3), (0, 0, [0, 0xFF, 0xFF]), "the stage after the last has no DPI, and keeps its colour");
        assert_eq!(s.dpi_stage, Some(1));
        let s = r
            .apply(|s| {
                s.dpi_stage_count = Some(5);
                let stages = s.stages.as_mut().unwrap();
                stages[3].dpi = 3200;
                stages[4].dpi = 6400;
            })
            .unwrap();
        assert_eq!(s.dpi_stage_count, Some(5));
        assert_eq!(dpis(&s)[..6], [400, 800, 1600, 3200, 6400, 1600]);
    }

    #[test]
    fn a_stage_brought_into_use_by_its_count_alone_gets_the_dpi_atk_s_app_gives_it() {
        // As a check tries one more stage (#61): only the count changes.
        let mut r = Rig::new(Sim::r1s(false));
        let colour = r.stage(4).2;
        let s = r.apply(|s| s.dpi_stage_count = Some(5)).unwrap();
        assert_eq!(s.dpi_stage_count, Some(5));
        assert_eq!(r.stage(4), (1600, 1600, colour), "1,600 DPI, its colour kept");
        let s = r.apply(|s| s.dpi_stage_count = Some(4)).unwrap();
        assert_eq!(s.dpi_stage_count, Some(4));
        assert_eq!(r.stage(4).0, 0, "put back, it ends the cycle again");
    }

    #[test]
    fn what_the_mouse_doesnt_offer_is_refused_before_anything_is_written() {
        let mut r = Rig::new(Sim::r1s(true));
        let (from, _) = r.mark();
        assert!(r.apply(|s| s.polling_hz = Some(8000)).unwrap_err().to_string().contains("8000 Hz"));
        assert!(r.apply(|s| s.stages.as_mut().unwrap()[0].dpi = 15050).unwrap_err().to_string().contains("15050"));
        assert!(r.apply(|s| s.debounce_ms = Some(3)).is_err());
        assert!(r.apply(|s| s.debounce_ms = Some(0)).is_err(), "the R1 S starts at 1 ms");
        assert!(r.apply(|s| s.sleep_s = Some(45)).is_err());
        assert!(r.apply(|s| s.lod = Some(Lod(10))).is_err(), "it has no lift-off to set");
        assert!(r.apply(|s| s.sensor_mode = Some(SensorMode::Corded)).is_err());
        assert!(r.apply(|s| s.dpi_light.as_mut().unwrap().brightness = 3).is_err());
        assert!(r.apply(|s| s.dpi_stage = Some(6)).is_err(), "a stage past the four in use");
        assert!(writes(&r.sent_since(from)).is_empty());
        assert_eq!(r.settings().polling_hz, Some(1000));
    }

    #[test]
    fn a_change_the_mouse_doesnt_keep_is_said_and_what_it_holds_shown() {
        let mut r = Rig::new(Sim { ignores: vec![p::SET_POLLING.id], ..Sim::r1s(false) });
        let e = r.apply(|s| s.polling_hz = Some(500)).unwrap_err();
        assert!(e.to_string().contains("kept its polling rate"), "{e}");
        assert_eq!(r.settings().polling_hz, Some(1000));
    }

    #[test]
    fn a_change_turned_down_is_said() {
        let mut r = Rig::new(Sim { refuses: vec![p::SET_DEBOUNCE.id], ..Sim::r1s(false) });
        let e = r.apply(|s| s.debounce_ms = Some(4)).unwrap_err();
        assert!(e.to_string().contains("turned down"), "{e}");
        assert_eq!(r.settings().debounce_ms, Some(2));
    }

    #[test]
    fn a_write_the_mouse_doesnt_answer_is_sent_four_times_then_read_back() {
        let mut r = Rig::new(Sim { answers_writes: false, ..Sim::r1s(true) });
        let (from, _) = r.mark();
        assert_eq!(r.apply(|s| s.polling_hz = Some(250)).unwrap().polling_hz, Some(250));
        assert_eq!(writes(&r.sent_since(from)), [1, 1, 1, 1], "as ATK's app sends it");
    }

    #[test]
    fn a_write_answered_once_is_sent_once() {
        let mut r = Rig::new(Sim::r1s(true));
        let (from, _) = r.mark();
        r.apply(|s| s.polling_hz = Some(250)).unwrap();
        assert_eq!(writes(&r.sent_since(from)), [1]);
    }

    #[test]
    fn a_mouse_still_at_it_is_waited_on() {
        let mut r = Rig::new(Sim { busy: true, ..Sim::r1s(true) });
        assert_eq!(r.settings().polling_hz, Some(1000));
        let (from, _) = r.mark();
        assert_eq!(r.apply(|s| s.polling_hz = Some(500)).unwrap().polling_hz, Some(500));
        assert_eq!(writes(&r.sent_since(from)), [1], "its \"busy\" isn't its answer");
    }

    #[test]
    fn a_press_of_the_dpi_button_it_tells_of_is_followed() {
        let mut r = Rig::new(Sim::r1s(true));
        {
            let mut m = r.mouse.lock();
            m.memory[1] = 0;
            m.tell(p::TOLD_DPI);
        }
        let (_, seen) = r.mark();
        r.w.drain_unsolicited();
        assert_eq!(r.settings().dpi_stage, Some(0));
        assert!(matches!(r.events_since(seen)[..], [DeviceEvent::Dpi { stage: 0, dpi: 400 }]));
    }

    #[test]
    fn waking_it_tells_of_reads_it_again() {
        let mut r = Rig::new(Sim::r1s(true));
        {
            let mut m = r.mouse.lock();
            m.config[2] = 3;
            m.tell(p::TOLD_AWAKE);
        }
        r.w.drain_unsolicited();
        assert_eq!(r.settings().polling_hz, Some(125), "changed while it slept");
    }

    /// The mouse falls asleep behind its receiver, which keeps its link: it answers nothing more.
    fn doze(r: &Rig) {
        let mut m = r.mouse.lock();
        m.falls_asleep_after = Some(m.sent.len());
    }

    fn only_the_receiver_asked(r: &Rig, from: usize) -> bool {
        r.sent_since(from).iter().all(|&(_, target)| target == p::TARGET_DEVICE)
    }

    #[test]
    fn asleep_from_when_it_says_so_though_its_receiver_keeps_its_link() {
        // The receiver kept the link 10 to 20 minutes after the mouse slept, and hrtz showed it awake
        // till then; each change failed (#61). ATK's app goes by what the mouse tells.
        let mut r = Rig::new(Sim::r1s(true));
        doze(&r);
        r.mouse.lock().tell(p::TOLD_ASLEEP);
        r.w.drain_unsolicited();
        r.w.housekeeping();
        let s = r.state();
        assert!(s.connected && !s.online);
        let (from, _) = r.mark();
        let e = r.apply(|s| s.polling_hz = Some(500)).unwrap_err();
        assert!(e.to_string().contains("asleep"), "{e:#}");
        assert!(only_the_receiver_asked(&r, from), "the mouse isn't asked");

        {
            let mut m = r.mouse.lock();
            m.falls_asleep_after = None;
            m.config[2] = 3;
            m.tell(p::TOLD_AWAKE);
        }
        r.w.drain_unsolicited();
        assert!(r.state().online);
        assert_eq!(r.settings().polling_hz, Some(125), "read again on waking");
    }

    #[test]
    fn a_sleep_it_tells_of_while_something_else_is_asked_is_kept() {
        let mut r = Rig::new(Sim::r1s(true));
        doze(&r);
        // It comes in while the receiver is asked whether it's linked.
        r.mouse.lock().tell(p::TOLD_ASLEEP);
        r.w.housekeeping();
        assert!(!r.state().online);
    }

    #[test]
    fn opened_while_it_sleeps_it_is_kept_asleep_until_it_wakes() {
        // Who it is came, then nothing more: it was let go of and met again every 1.5 s, shown asleep
        // and not connected in turn (#61).
        let mut r = Rig::new(Sim { falls_asleep_after: Some(3), ..Sim::r1s(true) });
        let s = r.state();
        assert!(s.connected && !s.online);
        let (from, _) = r.mark();
        for _ in 0..10 {
            r.w.housekeeping();
            r.w.drain_unsolicited();
        }
        assert!(r.seen.lock().iter().all(|(s, _)| s.connected), "never shown as not connected");
        assert!(only_the_receiver_asked(&r, from), "the mouse isn't asked again");

        r.mouse.lock().falls_asleep_after = None;
        r.mouse.lock().tell(p::TOLD_AWAKE);
        r.w.drain_unsolicited();
        let s = r.state();
        assert!(s.online && s.settings.is_some() && s.battery.is_some());
    }

    #[test]
    fn asleep_and_then_let_go_of_by_its_receiver_it_is_awake_once_linked_again() {
        let mut r = Rig::new(Sim::r1s(true));
        doze(&r);
        r.mouse.lock().tell(p::TOLD_ASLEEP);
        r.w.drain_unsolicited();
        r.w.housekeeping();
        r.mouse.lock().asleep = true;
        r.w.housekeeping();
        assert!(!r.state().online);
        {
            let mut m = r.mouse.lock();
            (m.asleep, m.falls_asleep_after) = (false, None);
            m.config[2] = 3;
        }
        r.w.housekeeping();
        assert!(r.state().online);
        assert_eq!(r.settings().polling_hz, Some(125));
    }

    #[cfg(windows)]
    #[test]
    fn asleep_it_is_awake_once_used_should_it_not_say() {
        let port = "PCIROOT(0)#TEST(bitmouse-asleep)";
        let mut r = Rig::new(Sim { port: Some(port.into()), ..Sim::r1s(true) });
        assert!(r.state().capabilities.unwrap().wake_by_input, "raw input is followed for it");
        doze(&r);
        r.mouse.lock().tell(p::TOLD_ASLEEP);
        r.w.drain_unsolicited();
        r.w.housekeeping();
        r.mouse.lock().falls_asleep_after = None;
        r.w.housekeeping();
        assert!(!r.state().online, "not used yet");
        crate::mice::input::note(port);
        r.w.housekeeping();
        assert!(r.state().online);
    }

    /// An R1 S behind its receiver on `port` that sleeps as soon as it's left alone (no time
    /// passes in the tests).
    #[cfg(windows)]
    fn sleeps_at_once(port: &str) -> Rig {
        let mut sim = Sim { port: Some(port.into()), ..Sim::r1s(true) };
        sim.config[9..11].copy_from_slice(&[0, 0]);
        Rig::new(sim)
    }

    #[cfg(windows)]
    #[test]
    fn left_alone_past_its_sleep_time_it_is_asleep_once_it_doesnt_answer() {
        // It didn't say it fell asleep, and its receiver kept the link 10 to 15 minutes more (#61).
        let port = "PCIROOT(0)#TEST(bitmouse-left-alone)";
        let mut r = sleeps_at_once(port);
        assert_eq!(r.settings().sleep_s, Some(0));
        doze(&r);
        r.w.housekeeping();
        let s = r.state();
        assert!(s.connected && !s.online);
        // Not asked again while it sleeps, so asking doesn't wake it.
        let (from, _) = r.mark();
        r.w.housekeeping();
        assert!(only_the_receiver_asked(&r, from));

        r.mouse.lock().falls_asleep_after = None;
        crate::mice::input::note(port);
        r.w.housekeeping();
        assert!(r.state().online, "awake once used");
    }

    #[cfg(windows)]
    #[test]
    fn left_alone_past_its_sleep_time_but_answering_it_is_awake() {
        let port = "PCIROOT(0)#TEST(bitmouse-left-alone-awake)";
        let mut r = sleeps_at_once(port);
        let (from, _) = r.mark();
        r.w.housekeeping();
        assert!(r.state().online);
        assert!(!only_the_receiver_asked(&r, from), "the mouse was asked");
    }

    #[test]
    fn without_raw_input_its_sleep_isnt_guessed() {
        // No port to follow its use on: the mouse isn't asked, and it's taken as awake.
        let mut sim = Sim::r1s(true);
        sim.config[9..11].copy_from_slice(&[0, 0]);
        let mut r = Rig::new(sim);
        doze(&r);
        let (from, _) = r.mark();
        r.w.housekeeping();
        assert!(r.state().online);
        assert!(only_the_receiver_asked(&r, from));
    }

    #[test]
    fn on_its_cable_it_is_never_taken_as_asleep() {
        let mut r = Rig::new(Sim::r1s(false));
        assert!(!r.state().capabilities.unwrap().wake_by_input);
        r.mouse.lock().tell(p::TOLD_ASLEEP);
        r.w.drain_unsolicited();
        r.w.housekeeping();
        assert!(r.state().online);
    }

    #[test]
    fn through_its_receiver_the_mouse_is_asked_nothing_while_it_tells_nothing() {
        // Asked every second, it didn't sleep (#61); ATK's app only listens.
        let mut r = Rig::new(Sim::r1s(true));
        r.mouse.lock().memory[1] = 3;
        let (from, _) = r.mark();
        for _ in 0..5 {
            r.w.drain_unsolicited();
        }
        assert!(r.sent_since(from).is_empty());
        assert_eq!(r.settings().dpi_stage, Some(1));
    }

    #[test]
    fn its_own_battery_level_is_shown_on_the_charger_as_it_says() {
        // ATK's level doesn't jump on a charger: 66 on the cable, 67 just after on the receiver (#61).
        let r = Rig::new(Sim { battery: 66, charging: 1, ..Sim::r1s(false) });
        let b = r.state().battery.unwrap();
        assert_eq!((b.level, b.raw_level, b.charging), (66, 66, true));
    }

    #[test]
    fn a_press_of_the_dpi_button_is_followed() {
        let mut r = Rig::new(Sim::r1s(false));
        r.mouse.lock().memory[1] = 3;
        let (_, seen) = r.mark();
        r.w.drain_unsolicited();
        assert_eq!(r.settings().dpi_stage, Some(3));
        assert!(matches!(r.events_since(seen)[..], [DeviceEvent::Dpi { stage: 3, dpi: 3200 }]));
    }

    #[test]
    fn its_check_reads_it_as_inspect_a_mouse_does_and_writes_nothing() {
        let mut r = Rig::new(Sim::r1s(true));
        let (from, _) = r.mark();
        let v = r.w.report().unwrap();
        assert_eq!(v["memoryWhole"], false);
        assert_eq!(v["family"]["knownAs"], "VXE R1 S NK");
        assert!(writes(&r.sent_since(from)).is_empty());
        assert!(!r.w.trace().unwrap()["said"].as_array().unwrap().is_empty());
    }
}
