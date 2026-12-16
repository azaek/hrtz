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
    assert_eq!(s["dpi"]["count"], 4);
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
