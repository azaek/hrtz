//! The hub: finds every mouse connection (a receiver, or a mouse on its cable) and runs each on a
//! thread of its own (an `Engine`). Its own thread lists the HID devices every 1.5 s, starts an
//! engine for each connection a family claims, and lets go of one that's gone.
//!
//! One mouse can be on two connections at once, its receiver and its cable, under one key. It's
//! followed where it's awake: commands go there, and the receiver it left for its cable isn't heard
//! over it, nor its cable unplugged over its receiver (#61, a VXE R1 S whose changes went to the
//! receiver it had left).

use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::thread;
use std::time::Duration;

use hidapi::HidApi;
use parking_lot::RwLock;

use super::{DeviceState, Engine, Family, Notify};

/// How often to look for connections plugged in or out.
const LOOK_EVERY: Duration = Duration::from_millis(1500);

struct Conn {
    /// The family's id for the connection, the same while it stays plugged in.
    id: String,
    engine: Engine,
}

pub struct Hub {
    conns: RwLock<Vec<Conn>>,
    /// The mouse last moved, by key, as raw input tells it.
    in_use: RwLock<Option<String>>,
}

impl Hub {
    /// A hub with nothing found yet; `run` starts looking.
    pub fn new() -> Arc<Self> {
        Arc::new(Self { conns: RwLock::new(Vec::new()), in_use: RwLock::new(None) })
    }

    /// Start looking, once whoever `notify` tells is ready to hear. `data_dir` keeps each mouse's
    /// battery files.
    pub fn run(self: &Arc<Self>, families: Vec<Box<dyn Family>>, notify: Notify, data_dir: Option<PathBuf>) {
        let notify = Self::heard_where_awake(Arc::downgrade(self), notify);
        let looker = self.clone();
        thread::Builder::new()
            .name("hrtz-hub".into())
            .spawn(move || {
                let mut api = HidApi::new().ok();
                loop {
                    let devices: Vec<_> = match api.as_mut() {
                        Some(api) => match api.refresh_devices() {
                            Ok(()) => api.device_list().cloned().collect(),
                            Err(_) => Vec::new(),
                        },
                        None => {
                            api = HidApi::new().ok();
                            Vec::new()
                        }
                    };
                    let found: Vec<(String, &dyn Family)> = families
                        .iter()
                        .flat_map(|f| f.connections(&devices).into_iter().map(move |id| (id, f.as_ref())))
                        .collect();
                    looker.follow(&found, &notify, &data_dir);
                    thread::sleep(LOOK_EVERY);
                }
            })
            .expect("spawn hub");
    }

    /// `notify`, but a mouse told asleep on one connection while it's awake on another, or told
    /// gone while it's still on another, is told as it is there, with nothing having happened.
    fn heard_where_awake(hub: Weak<Self>, notify: Notify) -> Notify {
        Arc::new(move |s: &DeviceState, event| {
            if !s.online
                && let Some(key) = s.key.as_deref()
                && let Some(there) = hub.upgrade().and_then(|h| h.elsewhere(key, s.connected))
            {
                return notify(&there, None);
            }
            notify(s, event)
        })
    }

    /// Mouse `key` where it's awake, or (`connected` false: told gone) still connected.
    fn elsewhere(&self, key: &str, connected: bool) -> Option<DeviceState> {
        let conns = self.conns.read();
        let find = |f: &dyn Fn(&DeviceState) -> bool| {
            conns.iter().map(|c| c.engine.snapshot()).find(|s| s.key.as_deref() == Some(key) && f(s))
        };
        find(&|s| s.online).or_else(|| find(&|s| !connected && s.connected))
    }

    /// Start an engine for each connection found that has none, and let go of the ones gone. A
    /// let-go engine tells the UI its mouse went before its thread ends.
    fn follow(&self, found: &[(String, &dyn Family)], notify: &Notify, data_dir: &Option<PathBuf>) {
        let mut conns = self.conns.write();
        conns.retain(|c| found.iter().any(|(id, _)| *id == c.id));
        for (id, family) in found {
            if !conns.iter().any(|c| c.id == *id) {
                let engine = Engine::start(family.finder(id), notify.clone(), data_dir.clone());
                conns.push(Conn { id: id.clone(), engine });
            }
        }
    }

    /// The USB ports (location paths) of connections whose mouse hasn't answered yet: a Logitech's
    /// receiver with its mouse asleep since hrtz started, whose mouse can't be named until it wakes.
    #[cfg(windows)]
    pub fn quiet_ports(&self) -> Vec<String> {
        self.conns
            .read()
            .iter()
            .filter(|c| {
                let s = c.engine.state.read();
                s.key.is_none() && !s.foreign
            })
            .filter_map(|c| crate::usb::port_of(&c.id).map(|p| p.path))
            .collect()
    }

    /// Every connection's engine, in the order they were found.
    pub fn engines(&self) -> Vec<Engine> {
        self.conns.read().iter().map(|c| c.engine.clone()).collect()
    }

    /// The engine running mouse `key`, if it's connected: on two connections, the one it's awake on,
    /// else one it's connected on.
    pub fn engine(&self, key: &str) -> Option<Engine> {
        let conns = self.conns.read();
        let find = |f: &dyn Fn(&DeviceState) -> bool| {
            conns.iter().find(|c| {
                let s = c.engine.state.read();
                s.key.as_deref() == Some(key) && f(&s)
            })
        };
        find(&|s| s.online).or_else(|| find(&|s| s.connected)).or_else(|| find(&|_| true)).map(|c| c.engine.clone())
    }

    /// The engine of connection `id` (its family's id for it), whoever is on it.
    pub fn engine_at(&self, id: &str) -> Option<Engine> {
        self.conns.read().iter().find(|c| c.id == id).map(|c| c.engine.clone())
    }

    /// Every connection, by its family's id (the HID path it opened), with its state.
    pub fn connections(&self) -> Vec<(String, DeviceState)> {
        self.conns.read().iter().map(|c| (c.id.clone(), c.engine.snapshot())).collect()
    }

    /// Each mouse's state, once: one on two connections where it's awake, else where it's
    /// connected (as `engine` finds it). Connections that haven't met their mouse are listed too.
    pub fn states(&self) -> Vec<DeviceState> {
        let rank = |s: &DeviceState| (s.online, s.connected);
        let mut states: Vec<DeviceState> = Vec::new();
        for s in self.conns.read().iter().map(|c| c.engine.snapshot()) {
            match s.key.as_ref().and_then(|k| states.iter().position(|o| o.key.as_ref() == Some(k))) {
                Some(i) if rank(&s) > rank(&states[i]) => states[i] = s,
                Some(_) => {}
                None => states.push(s),
            }
        }
        states
    }

    /// The mouse in your hand: the last one moved. Returns whether that changed.
    pub fn set_in_use(&self, key: &str) -> bool {
        let mut in_use = self.in_use.write();
        if in_use.as_deref() == Some(key) {
            return false;
        }
        *in_use = Some(key.to_string());
        true
    }

    pub fn in_use(&self) -> Option<String> {
        self.in_use.read().clone()
    }

    /// The mouse the tray, the HUD and the pop-ups follow: the one in use while it's connected,
    /// else one awake, else one connected, else the first found (PLAN-mice.md, 3.10). The one in
    /// use on two connections is followed on the one it's awake on.
    pub fn primary(&self) -> Option<Engine> {
        let in_use = self.in_use.read().clone();
        let conns = self.conns.read();
        let pick = |f: &dyn Fn(&DeviceState) -> bool| {
            conns.iter().find(|c| f(&c.engine.state.read())).map(|c| c.engine.clone())
        };
        pick(&|s| s.connected && s.online && s.key.is_some() && s.key == in_use)
            .or_else(|| pick(&|s| s.connected && s.key.is_some() && s.key == in_use))
            .or_else(|| pick(&|s| s.connected && s.online && s.key.is_some()))
            .or_else(|| pick(&|s| s.connected && s.key.is_some()))
            .or_else(|| pick(&|s| !s.foreign))
    }

    /// The primary mouse's state; a default (nothing connected) when there's none.
    pub fn primary_state(&self) -> DeviceState {
        self.primary().map(|e| e.snapshot()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use parking_lot::Mutex;

    use super::*;
    use crate::mice::DeviceEvent;
    use crate::mice::compx::sim::{SimFamily, SimMouse};

    /// Every state the engines told, with what happened.
    type Heard = Arc<Mutex<Vec<(DeviceState, Option<DeviceEvent>)>>>;

    /// Wait up to 5 s for `f`.
    fn until(f: impl Fn() -> bool) {
        let start = Instant::now();
        while !f() {
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn each_mouse_gets_its_own_thread_and_a_lost_one_says_so() {
        let family = SimFamily::of(vec![
            ("sim:a", SimMouse::default()),
            ("sim:b", SimMouse { mid: 3, device_type: 1, ..Default::default() }),
        ]);
        let b = family.mice[1].1.clone();
        let heard: Heard = Arc::default();
        let sink = heard.clone();
        let hub = Hub::new();
        hub.run(vec![Box::new(family)], Arc::new(move |s, e| sink.lock().push((s.clone(), e))), None);

        let connected = |key: &str| hub.states().iter().any(|s| s.key.as_deref() == Some(key) && s.settings.is_some());
        until(|| connected("sim/7-4") && connected("sim/7-3"));
        assert_eq!(hub.states().len(), 2);
        assert_eq!(hub.primary_state().key.as_deref(), Some("sim/7-4"), "the first found, awake");
        // The mouse moved last is followed, and only told once.
        assert!(hub.set_in_use("sim/7-3"));
        assert!(!hub.set_in_use("sim/7-3"));
        assert_eq!(hub.primary_state().key.as_deref(), Some("sim/7-3"));

        // A command reaches the mouse it names.
        hub.engine("sim/7-3").unwrap().call(|w| w.set_long_range(true)).unwrap();
        assert!(b.lock().long_range);
        assert_eq!(hub.engine("sim/7-4").unwrap().snapshot().long_range, Some(false));

        // Unplugged: its thread goes, and the UI hears which mouse went.
        b.lock().unplugged = true;
        until(|| hub.states().len() == 1);
        until(|| heard.lock().iter().any(|(s, _)| s.key.as_deref() == Some("sim/7-3") && !s.connected));
        assert!(hub.engine("sim/7-3").is_none());
        assert_eq!(hub.primary_state().key.as_deref(), Some("sim/7-4"), "the one in use went: another one");
        // Never under a real mouse's key, not even for a moment.
        assert!(heard.lock().iter().all(|(s, _)| s.key.as_deref().is_none_or(|k| k.starts_with("sim/"))));
    }

    #[test]
    fn a_mouse_on_its_receiver_and_its_cable_is_followed_where_it_is_awake() {
        // Its receiver, found first, and its cable: one mouse, one key.
        let family = SimFamily::of(vec![
            ("sim:receiver", SimMouse::default()),
            ("sim:cable", SimMouse { device_type: 2, ..Default::default() }),
        ]);
        let (receiver, cable) = (family.mice[0].1.clone(), family.mice[1].1.clone());
        let heard: Heard = Arc::default();
        let sink = heard.clone();
        let hub = Hub::new();
        hub.run(vec![Box::new(family)], Arc::new(move |s, e| sink.lock().push((s.clone(), e))), None);
        let on = |online: bool| {
            hub.connections().iter().filter(|(_, s)| s.key.as_deref() == Some("sim/7-4") && s.online == online).count()
        };
        until(|| on(true) == 2 && hub.connections().iter().all(|(_, s)| s.settings.is_some()));
        assert_eq!(hub.states().len(), 1, "one mouse");

        // The mouse leaves its receiver for its cable.
        let from = heard.lock().len();
        receiver.lock().online = false;
        until(|| on(false) == 1);
        thread::sleep(Duration::from_millis(100));
        hub.engine("sim/7-4").unwrap().call(|w| w.set_long_range(true)).unwrap();
        assert!(cable.lock().long_range && !receiver.lock().long_range, "the change went to the cable");
        assert!(hub.primary_state().online, "the tray follows it there");
        assert!(hub.states()[0].online && hub.states()[0].device_type == 2, "listed once, on its cable");
        assert!(
            heard.lock()[from..].iter().all(|(s, _)| s.online),
            "the receiver's word that its mouse went isn't heard over the cable"
        );

        // Unplugged from its cable, it's heard asleep on its receiver.
        cable.lock().unplugged = true;
        until(|| hub.connections().len() == 1);
        until(|| heard.lock().last().is_some_and(|(s, _)| s.connected && !s.online));
        assert!(hub.engine("sim/7-4").is_some_and(|e| !e.snapshot().online));
    }
}
