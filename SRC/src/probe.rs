// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The puck's state and every document it puts on the wire — with no socket
//! and no clock of its own, so each rule here is a unit test.
//!
//! Owns: the axes and buttons as last read, the pacing decision (when a frame
//! is owed), the three payloads (telemetry, status, Will), the client id, and
//! what a `config` or `control` message does to all of it. Must not: open the
//! device or the broker — that is `session.rs`, which calls in here with the
//! time (`now`, seconds on a monotonic clock) and the wall stamp (`at`).
//!
//! A SpaceNavigator is a GENERATOR: six axes and two buttons producing values
//! nobody asked for, because a hand is resting on the puck. In this shop a
//! generator is a CONNECTION POINT on the bus, publishing under its own topic
//! where anything may listen and nothing has to be told about it in advance —
//! the schematic canvas, the Scanalyzer point cloud, the vision mixer and
//! whatever comes next all subscribe without this crate learning their names.

use crate::evdev::{BTN_0, EV_ABS, EV_KEY, EV_REL, Event};
use crate::settings::{self, AXIS_NAMES, Tunables, UNHONOURED, number, number_or, truthy};
use serde_json::{Map, Value, json};

/// The `probe` field on every document. The subscribers' name for the thing,
/// not a tunable.
pub const PROBE: &str = "SpaceNavigator";

// ------------------------------------------------------------ the convention
//
// WHICH WAY IS UP, STATED ONCE, at the producer, and published on the retained
// status where a subscriber reads it off the wire rather than out of somebody's
// comment. Four consumers each deciding what a positive `y` means is four
// different pucks. `motion` is the same six phrases the SpaceMouse window's
// meters carry (`OS.SPACE_MOUSE_AXES`). PLAN-252.01 step 3.
//
// `sense_confirmed` IS FALSE AND IS PUBLISHED FALSE. The frame is a decision;
// the mapping of raw counts onto it is a MEASUREMENT that wants a hand on a
// puck. While it is false a subscriber FLIES IT AND SAYS SO — acts on the axes
// and shows, on itself, that the sense is unverified — and NO CONSUMER CORRECTS
// A SIGN: that is `invert` on one axis, in the retained config, for every
// subscriber at once. The exit is `apk-spacenavigator-bench confirm-sense`, and
// the flag is moved only by the person who watched that run. PLAN-368.01,
// PLAN-430.01.
pub const AXIS_FRAME: &str = "right-handed · +X right, +Y forward (away from the operator), +Z up";
pub const SENSE_CONFIRMED: bool = false;

/// (axis, kind, motion, positive) — the convention, in the device's order.
pub const AXIS_CONVENTION: [(&str, &str, &str, &str); 6] = [
    ("x", "translate", "left / right", "right"),
    (
        "y",
        "translate",
        "push / pull",
        "forward, away from the operator",
    ),
    ("z", "translate", "lift / press", "up"),
    ("pitch", "rotate", "nose up / down", "nose up"),
    ("roll", "rotate", "tilt left / right", "tilt right"),
    (
        "yaw",
        "rotate",
        "twist",
        "counter-clockwise seen from above",
    ),
];

pub fn convention_json() -> Value {
    let map: Map<String, Value> = AXIS_CONVENTION
        .iter()
        .map(|(name, kind, motion, positive)| {
            (
                name.to_string(),
                json!({"kind": kind, "motion": motion, "positive": positive}),
            )
        })
        .collect();
    Value::Object(map)
}

/// WHICH CODE WROTE THIS DOCUMENT (PLAN-856.01). `source_sha` is compiled in
/// by build.rs from this crate's own files; `image_rev`/`image_built` are
/// stamped into the image and ABSENT in a checkout, which is itself the answer
/// to "is this the container or your terminal". `running_from` separates a
/// checkout build from the image's at a glance.
pub fn build_stamp() -> Value {
    let mut stamp = Map::new();
    stamp.insert("source_sha".into(), json!(env!("APK_SOURCE_SHA")));
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    stamp.insert("running_from".into(), json!(exe));
    for (key, var) in [
        ("image_rev", "APK_IMAGE_REV"),
        ("image_built", "APK_IMAGE_BUILT"),
    ] {
        if let Some(value) = std::env::var(var).ok().filter(|v| !v.is_empty()) {
            stamp.insert(key.into(), json!(value));
        }
    }
    Value::Object(stamp)
}

/// The four topics one subject owns.
#[derive(Debug, Clone)]
pub struct Topics {
    pub root: String,
    pub telemetry: String,
    pub status: String,
    pub control: String,
    pub config: String,
}

impl Topics {
    /// `APK.audio/System/BareMetal/{target}/{branch…}/{host}` and its four
    /// leaves, every one built by the contract's bareMetal family: the
    /// retained `status`/`config` by `topics::baremetal`, the unretained
    /// `telemetry`/`control` by `topics::baremetal_stream`. Nothing here
    /// joins a root by hand, so a target outside BAREMETAL_TARGETS or a
    /// segment the grammar refuses is an error, not a topic nobody reads.
    pub fn new(target: &str, branch: &[String], host: &str) -> Result<Topics, String> {
        use apkaudio_contracts::topics;
        let mut path: Vec<&str> = branch.iter().map(String::as_str).collect();
        path.push(host);
        let leaf = |leaf: &'static str| -> Result<String, String> {
            let mut p = path.clone();
            p.push(leaf);
            topics::baremetal(target, &p).map_err(|e| format!("{e:?}"))
        };
        let stream = |leaf: &str| topics::baremetal_stream(target, &path, leaf).map_err(|e| format!("{e:?}"));
        Ok(Topics {
            telemetry: stream("telemetry")?,
            status: leaf("status")?,
            control: stream("control")?,
            config: leaf("config")?,
            root: topics::baremetal(target, &path).map_err(|e| format!("{e:?}"))?,
        })
    }
}

/// What a `config` message did.
#[derive(Debug, PartialEq)]
pub enum Adopted {
    /// Took it. The groups named cannot be honoured and are said so, once.
    Applied {
        from: String,
        ignored: Vec<&'static str>,
    },
    /// An empty payload — the topic was cleared — and that is back to defaults.
    Cleared,
    /// Did not parse, or is not an object. Nothing changed.
    Refused(String),
}

pub struct Probe {
    pub defaults: Value,
    pub hostname: String,
    pub topics: Topics,
    pub client_id: String,
    pub client_id_given: bool,
    pub node: Option<String>,
    pub identity: Option<Value>,
    pub synthetic: bool,
    pub settings: Value,
    pub settings_from: String,
    pub settings_at: String,
    pub rate: u32,
    pub period: f64,
    pub axes: [i32; 6],
    /// Buttons as the device last said them; `buttons` is what is published,
    /// after the debounce.
    pub raw_buttons: [i32; 2],
    pub buttons: [i32; 2],
    button_at: [f64; 2],
    published: Option<([i32; 6], [i32; 2])>,
    smoothed: [f64; 6],
    moving_at: f64,
    published_at: f64,
    zeroed: bool,
    pub grabbed: bool,
    connects: Vec<f64>,
    eviction_connects: usize,
    eviction_window_s: f64,
    synthetic_t: f64,
}

impl Probe {
    pub fn new(t: &Tunables, hostname: &str, at: &str) -> Result<Probe, String> {
        let mut probe = Probe {
            defaults: t.defaults.clone(),
            hostname: hostname.to_string(),
            topics: Topics::new(&t.target, &t.branch, hostname)?,
            client_id: t.client_id.clone(),
            client_id_given: !t.client_id.is_empty(),
            node: None,
            identity: None,
            synthetic: t.synthetic,
            settings: t.defaults.clone(),
            settings_from: "default".into(),
            settings_at: at.to_string(),
            rate: 1,
            period: 1.0,
            axes: [0; 6],
            raw_buttons: [0; 2],
            buttons: [0; 2],
            button_at: [f64::NEG_INFINITY; 2],
            published: None,
            smoothed: [0.0; 6],
            moving_at: 0.0,
            published_at: 0.0,
            zeroed: true,
            grabbed: false,
            connects: Vec::new(),
            eviction_connects: t.eviction_connects,
            eviction_window_s: t.eviction_window_s,
            synthetic_t: 0.0,
        };
        probe.apply_pacing();
        Ok(probe)
    }

    // ------------------------------------------------------- who this is
    //
    // AN MQTT CLIENT ID IS UNIQUE PER CONNECTION, NOT PER HOST. MQTT-3.1.4-2
    // obliges a broker to evict the existing session when a second client
    // presents its id, so two probes on one id take it off each other forever:
    // 15 reconnects and 61 retained status flips in 30 s, measured 2026-09-07.
    // PLAN-781.01.
    //
    // THE DISCRIMINATOR IS THE EVENT NODE because it is STABLE ACROSS A RESTART
    // of the same probe (a pid or a random suffix would detach the Will from
    // the probe it describes) and differs between two probes on one host. A
    // replug may move the node and the id with it — a physical event that has
    // genuinely re-identified the connection. The USB `phys` would not move,
    // and is wrong for another reason: container and host see one puck under
    // two node names, and `phys` would hand both the same id again.
    pub fn derive_client_id(&mut self, prefix: &str) -> String {
        if !self.client_id_given {
            let base = self
                .node
                .as_deref()
                .unwrap_or("")
                .rsplit('/')
                .next()
                .unwrap_or("");
            let tag: String = base.chars().filter(char::is_ascii_alphanumeric).collect();
            let tag = if tag.is_empty() {
                "nonode".to_string()
            } else {
                tag
            };
            self.client_id = format!("{prefix}_{}_{tag}", self.hostname);
        }
        self.client_id.clone()
    }

    /// True when the connect rate says this id is being taken off us.
    ///
    /// An eviction loop has a shape no legitimate session has: repeated
    /// CONNACKs nobody asked for. MQTT 3.1.1 gives no reason code, so the rate
    /// is the only signal, and a probe being evicted is LYING — each eviction
    /// fires its Will and marks a working puck offline. Stopping is honest.
    pub fn note_connect(&mut self, now: f64) -> bool {
        let window = self.eviction_window_s;
        self.connects.retain(|t| now - t < window);
        self.connects.push(now);
        self.connects.len() >= self.eviction_connects
    }

    pub fn connects(&self) -> usize {
        self.connects.len()
    }

    // --------------------------------------------------------- the settings
    fn group(&self, name: &str) -> &Value {
        self.settings
            .get(name)
            .filter(|v| v.is_object())
            .unwrap_or(&Value::Null)
    }

    pub fn axis_settings(&self, name: &str) -> &Value {
        self.settings
            .get("axes")
            .and_then(|a| a.get(name))
            .filter(|v| v.is_object())
            .unwrap_or(&self.defaults["axes"][name])
    }

    /// The beat, re-read, in one place: the rate is held as Hz and as a
    /// period, and two copies of one number is two chances to disagree.
    pub fn apply_pacing(&mut self) {
        let asked = number(self.group("pacing").get("rate_hz")).filter(|r| *r != 0.0);
        let rate = asked.unwrap_or(f64::from(self.rate)).trunc().max(1.0);
        self.rate = rate as u32;
        self.period = 1.0 / f64::from(self.rate);
    }

    pub fn wants_grab(&self) -> bool {
        truthy(self.group("transport").get("grab"))
    }

    pub fn reconnect(&self) -> (bool, u64) {
        let device = self.group("device");
        let fallback = &self.defaults["device"];
        let on = if device.get("reconnect").is_some() {
            truthy(device.get("reconnect"))
        } else {
            truthy(fallback.get("reconnect"))
        };
        let ms = number_or(
            device,
            "reconnect_ms",
            number_or(fallback, "reconnect_ms", 0.0),
        );
        (on, ms.max(0.0) as u64)
    }

    pub fn telemetry_qos(&self) -> u8 {
        number(self.group("bus").get("telemetry_qos")).map_or(0, |q| q as u8)
    }

    pub fn status_qos(&self) -> u8 {
        number(self.group("bus").get("status_qos"))
            .or_else(|| number(self.defaults["bus"].get("status_qos")))
            .map_or(1, |q| q as u8)
    }

    pub fn retain_status(&self) -> bool {
        settings::flag_or(self.group("bus"), "retain_status", true)
    }

    /// Take the retained configuration, and say what of it was taken.
    ///
    /// An empty payload is how a retained topic is cleared, and it means BACK
    /// TO DEFAULTS, taking the same tail as adopting (the session re-applies
    /// pacing and grab, forgets the last frame and republishes the status).
    /// Returning early there once left the node grabbed and the status naming
    /// a document that no longer existed anywhere. PLAN-368.01.
    ///
    /// This document can only change how the probe SHAPES what it already
    /// publishes — never which device, which broker, or what it runs. That
    /// boundary is what makes a retained payload somebody else wrote safe to
    /// adopt without a prompt.
    pub fn honour_settings(&mut self, payload: &[u8], at: &str) -> Adopted {
        let text = String::from_utf8_lossy(payload);
        let text = text.trim();
        let adopted = if text.is_empty() {
            self.settings = self.defaults.clone();
            self.settings_from = "default".into();
            Adopted::Cleared
        } else {
            let doc: Value = match serde_json::from_str(text) {
                Ok(doc) => doc,
                Err(e) => return Adopted::Refused(format!("it does not parse — {e}")),
            };
            let incoming = doc.get("settings").unwrap_or(&doc);
            if !incoming.is_object() {
                return Adopted::Refused("it is not an object".into());
            }
            self.settings = settings::merge(&self.defaults, incoming);
            self.settings_from = doc
                .get("by")
                .filter(|v| truthy(Some(v)))
                .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string))
                .unwrap_or_else(|| "bus".into());
            let ignored = UNHONOURED
                .iter()
                .filter(|(g, _)| incoming.get(g).is_some())
                .map(|(g, _)| *g)
                .collect();
            Adopted::Applied {
                from: self.settings_from.clone(),
                ignored,
            }
        };
        self.settings_at = at.to_string();
        self.apply_pacing();
        // Republish on the next beat under the new shape.
        self.published = None;
        adopted
    }

    /// `zero` is not a calibration — the kernel already centres the puck. It
    /// is "forget what you last sent", so the next frame goes out regardless.
    pub fn forget_published(&mut self) {
        self.published = None;
    }

    // ----------------------------------------------------------- the puck
    /// Fold events into the state. BOTH axis types — see `evdev::EV_REL`.
    pub fn fold(&mut self, events: &[Event]) {
        for e in events {
            match e.kind {
                EV_REL | EV_ABS if (e.code as usize) < self.axes.len() => {
                    self.axes[e.code as usize] = e.value
                }
                EV_KEY
                    if e.code >= BTN_0 && ((e.code - BTN_0) as usize) < self.raw_buttons.len() =>
                {
                    self.raw_buttons[(e.code - BTN_0) as usize] = e.value;
                }
                _ => {}
            }
        }
    }

    /// Presses closer together than `buttons.repeat_ms` are one press. A
    /// microswitch bounces; a topic should not. A change inside the window is
    /// HELD, not dropped — it lands on the first beat after the window — so a
    /// release is never lost to the debounce.
    pub fn debounce(&mut self, now: f64) {
        let window = number_or(self.group("buttons"), "repeat_ms", 0.0) / 1000.0;
        for i in 0..self.buttons.len() {
            if self.raw_buttons[i] != self.buttons[i] && now - self.button_at[i] >= window {
                self.buttons[i] = self.raw_buttons[i];
                self.button_at[i] = now;
            }
        }
    }

    /// A hand on the puck, generated (PLAN-105.03). Six axes on slow
    /// incommensurable periods inside the real ±350, a rest every twelve
    /// seconds held for three (so the zero-frame path is exercised), one
    /// button pressed briefly every twenty. The phases are the demonstration's
    /// shape, not tunables; the amplitudes scale with the declared full scale.
    pub fn drain_synthetic(&mut self) {
        self.synthetic_t += self.period;
        let t = self.synthetic_t;
        let full = number_or(&self.defaults["axes"]["x"], "full_scale", 1.0);
        let wave = [
            (0.91, 2.3, 0.0),
            (0.86, 3.1, 1.0),
            (0.80, 4.7, 2.0),
            (0.71, 5.3, 0.5),
            (0.69, 6.1, 1.5),
            (0.74, 7.9, 2.5),
        ];
        self.axes = if (t % 12.0) > 9.0 {
            [0; 6]
        } else {
            wave.map(|(amp, per, phase)| (amp * full * (t / per + phase).sin()) as i32)
        };
        self.raw_buttons = [i32::from((t % 20.0) < 0.4), 0];
    }

    // ------------------------------------------------------------ pacing
    /// A frame is owed even with nothing moving, so a subscriber can tell a
    /// still puck from a dead one without also subscribing to status.
    fn due_heartbeat(&self, now: f64) -> bool {
        let beat = number_or(self.group("pacing"), "heartbeat_s", 0.0);
        beat > 0.0 && (now - self.published_at) >= beat
    }

    /// The hand has come off. The last frame anybody received is the last
    /// DEFLECTION, and a surface integrating it keeps moving forever; the
    /// deadband makes the axes read zero but a probe that speaks on change has
    /// nothing to say about that. So one explicit zero frame, once — `zeroed`
    /// stops it being sent every beat after.
    fn due_zero(&mut self, now: f64) -> bool {
        let pacing = self.group("pacing").clone();
        if !settings::flag_or(&pacing, "zero_frame", true) || self.zeroed {
            return false;
        }
        let pressed = AXIS_NAMES.iter().zip(self.axes).any(|(name, value)| {
            f64::from(value).abs() > number_or(self.axis_settings(name), "deadband", 0.0)
        });
        if pressed {
            return false;
        }
        let fallback = number_or(&self.defaults["pacing"], "zero_after_ms", 0.0);
        let after = number_or(&pacing, "zero_after_ms", fallback) / 1000.0;
        if now - self.moving_at < after {
            return false;
        }
        self.zeroed = true;
        true
    }

    /// One beat of the puck, shaped, or None when there is nothing to say.
    ///
    /// `force` is the three cases where "new" is the wrong test — a `poll`, a
    /// `zero`, and a control ping's cousin — all somebody asking for the
    /// current truth rather than for a change. Otherwise `on_change` sends
    /// only a changed frame, a due heartbeat, or the one zero frame.
    pub fn telemetry(&mut self, force: bool, now: f64, at: &str) -> Option<Value> {
        let every_beat =
            self.group("pacing").get("when").and_then(Value::as_str) == Some("every_beat");
        let state = (self.axes, self.buttons);
        // Heartbeat before zero, and zero only asked when the heartbeat is not
        // due: `due_zero` spends the one zero frame when it answers yes.
        if !force
            && !every_beat
            && Some(state) == self.published
            && !self.due_heartbeat(now)
            && !self.due_zero(now)
        {
            return None;
        }
        self.published = Some(state);

        let mut raw = Map::new();
        let mut unit = Map::new();
        let mut moving = false;
        for (i, name) in AXIS_NAMES.iter().enumerate() {
            let (u, active) = settings::shape(
                self.axes[i],
                self.axis_settings(name),
                &self.defaults["axes"][*name],
                self.smoothed[i],
            );
            self.smoothed[i] = u;
            raw.insert(name.to_string(), json!(self.axes[i]));
            unit.insert(name.to_string(), json!(u));
            moving |= active;
        }
        if moving {
            self.moving_at = now;
            self.zeroed = false;
        }
        self.published_at = now;
        Some(json!({
            "probe": PROBE,
            "host": self.hostname,
            "at": at,
            // Raw is what the hardware said and what is worth logging; unit is
            // SHAPED, once, here, so every surface gets the same feel.
            "raw": raw,
            "unit": unit,
            "buttons": {"left": self.buttons[0], "right": self.buttons[1]},
            "moving": moving,
        }))
    }

    // ----------------------------------------------------------- the status
    /// The one status document, in one shape, for both of its writers.
    ///
    /// THIS BUILDER IS ALSO THE WILL (`will`). So the document a subscriber
    /// reads at an unplugged bench says `offline` and STILL carries `axes`,
    /// `frame`, `convention`, `full_scale` and `pacing` — death used to erase
    /// the convention, and PLAN-625.01's staleness guard took a KeyError on
    /// `pacing.heartbeat_s` in the one state it most needs. PLAN-852.01.
    ///
    /// `at` is the only key that cannot be shared, so it is passed in: a Will
    /// is composed at CONNECT and fired hours later, and carries no `at`.
    pub fn status_payload(&self, state: &str, at: Option<&str>) -> Value {
        let full_scale: Map<String, Value> = AXIS_NAMES
            .iter()
            .map(|name| {
                let axis = self.axis_settings(name);
                let value = axis
                    .get("full_scale")
                    .unwrap_or(&self.defaults["axes"][*name]["full_scale"]);
                (name.to_string(), value.clone())
            })
            .collect();
        // THE WHOLE pacing GROUP, with rate_hz reconciled to the rate the loop
        // is actually running at (apply_pacing clamps it). A status answering
        // three of five questions gets read as answering all five.
        let mut pacing = self
            .group("pacing")
            .as_object()
            .cloned()
            .unwrap_or_default();
        pacing.insert("rate_hz".into(), json!(self.rate));
        let mut payload = json!({
            "probe": PROBE,
            "host": self.hostname,
            "state": state,
            // WHICH CONNECTION WROTE THIS — and what the subject check reads.
            "client_id": self.client_id,
            "device": self.identity,
            "node": self.node,
            "axes": AXIS_NAMES,
            "frame": AXIS_FRAME,
            "convention": convention_json(),
            "sense_confirmed": SENSE_CONFIRMED,
            "full_scale": full_scale,
            "pacing": pacing,
            // The pre-`pacing` spelling, off the same number, so the two
            // cannot disagree.
            "rate_hz": self.rate,
            // Asked for AND held: a failed grab is a warning, so a status
            // carrying only the setting would claim exclusivity it lacks.
            "transport": {"grab": self.wants_grab(), "grabbed": self.grabbed},
            "settings_from": self.settings_from,
            // WHEN the tuning was set, and whether it can still be trusted:
            // false live, true on a Will (PLAN-852.03).
            "tuning_as_of": self.settings_at,
            "tuning_frozen": false,
            "config_topic": self.topics.config,
            // THE DECLARED DEFAULTS, the whole settings document before any bus
            // overlay (audit 2026-10-30). This plugin is their ONE owner
            // (config.ini); the SpaceMouse window seeds its fields from this
            // retained leaf instead of declaring a second copy, so a save there
            // cannot reconfigure the probe with numbers it never had.
            "defaults": self.defaults,
            "build": build_stamp(),
        });
        if let Some(at) = at {
            payload["at"] = json!(at);
        }
        payload
    }

    /// THE WILL IS THE STATUS WITH `state` FLIPPED, built by the same builder.
    /// `at` is dropped and `connected_at` put in its place — the stamp is the
    /// hour of CONNECT, never the time of death, and named so no consumer can
    /// read it as the other. The tuning on it is FROZEN here, because the
    /// retained `config` arrives on a subscription made after this packet is
    /// lodged, and says so: `tuning_frozen: true`, `tuning_as_of` = connect.
    pub fn will(&self, connected_at: &str) -> Value {
        let mut will = self.status_payload("offline", None);
        will["connected_at"] = json!(connected_at);
        will["tuning_frozen"] = json!(true);
        will["tuning_as_of"] = json!(connected_at);
        will
    }
}

/// `control` is three words and no more — `ping`, `poll`, `zero`. A connection
/// point that accepts arbitrary instructions is an attack surface. The word is
/// a JSON object's `command`, or the bare payload.
pub fn control_word(payload: &[u8]) -> String {
    let text = String::from_utf8_lossy(payload);
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(doc)) => doc
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        _ => text.trim().to_string(),
    }
}

/// The client id holding this subject, read off a retained status, or None.
///
/// A retained `online` is trustworthy because the incumbent has a Will: had it
/// died, the broker would have replaced that document with `offline`. Our own
/// id is this probe restarting — exactly what the id was made stable for — and
/// a document with no `client_id` predates PLAN-781.01 and names nobody.
pub fn holder_of(status: &Value, own_id: &str) -> Option<String> {
    if status.get("state").and_then(Value::as_str) != Some("online") {
        return None;
    }
    let holder = status.get("client_id").and_then(Value::as_str)?;
    (holder != own_id).then(|| holder.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evdev::{EV_ABS, EV_SYN};

    fn tunables() -> Tunables {
        Tunables::from_ini(crate::CONFIG_INI).unwrap()
    }

    fn probe() -> Probe {
        let mut p = Probe::new(&tunables(), "bench", "T0").unwrap();
        p.node = Some("/dev/input/event9".into());
        p.derive_client_id("APK_SpaceNavigator");
        p
    }

    fn ev(kind: u16, code: u16, value: i32) -> Event {
        Event { kind, code, value }
    }

    #[test]
    fn topics_are_base_branch_host() {
        let p = probe();
        assert_eq!(
            p.topics.telemetry,
            "APK.audio/System/BareMetal/HID/SpaceNavigator/bench/telemetry"
        );
        assert_eq!(
            p.topics.status,
            "APK.audio/System/BareMetal/HID/SpaceNavigator/bench/status"
        );
        assert_eq!(
            p.topics.control,
            "APK.audio/System/BareMetal/HID/SpaceNavigator/bench/control"
        );
        assert_eq!(
            p.topics.config,
            "APK.audio/System/BareMetal/HID/SpaceNavigator/bench/config"
        );
    }

    /// The subject is the contract's bareMetal family: a target outside
    /// BAREMETAL_TARGETS, or a branch the grammar refuses, is an error at
    /// load rather than a topic nothing subscribes to.
    #[test]
    fn the_subject_is_built_by_the_contract() {
        let t = tunables();
        assert_eq!(
            p_root(&t),
            apkaudio_contracts::topics::baremetal("HID", &["SpaceNavigator", "bench"]).unwrap()
        );
        assert!(Topics::new("NotATarget", &t.branch, "bench").is_err());
        assert!(Topics::new("HID", &["Space Navigator".to_string()], "bench").is_err());
        assert!(Topics::new("HID", &t.branch, "host.example.org").is_ok());
        let bad = crate::CONFIG_INI.replace("target = HID", "target = Nowhere");
        assert!(Tunables::from_ini(&bad).unwrap_err().contains("target"));
    }

    fn p_root(t: &Tunables) -> String {
        Probe::new(t, "bench", "T0").unwrap().topics.root
    }

    #[test]
    fn the_client_id_is_host_and_node_and_a_given_one_stands() {
        let p = probe();
        assert_eq!(p.client_id, "APK_SpaceNavigator_bench_event9");
        let mut none = Probe::new(&tunables(), "bench", "T0").unwrap();
        assert_eq!(
            none.derive_client_id("APK_SpaceNavigator"),
            "APK_SpaceNavigator_bench_nonode"
        );
        let mut t = tunables();
        t.client_id = "mine".into();
        let mut given = Probe::new(&t, "bench", "T0").unwrap();
        given.node = Some("/dev/input/event3".into());
        assert_eq!(given.derive_client_id("APK_SpaceNavigator"), "mine");
    }

    #[test]
    fn three_connacks_in_the_window_is_an_eviction_loop() {
        let mut p = probe();
        assert!(!p.note_connect(0.0));
        assert!(
            !p.note_connect(30.0),
            "an old connect ages out of the window"
        );
        assert!(!p.note_connect(31.0));
        assert!(p.note_connect(32.0));
    }

    #[test]
    fn both_rel_and_abs_move_the_axes_and_btn_misc_the_buttons() {
        // `check-confirm-sense.py`'s finding: an EV_ABS-only filter saw
        // nothing on a puck that reports EV_REL alone.
        let mut p = probe();
        p.fold(&[
            ev(EV_REL, 1, 175),
            ev(EV_ABS, 5, -40),
            ev(EV_KEY, BTN_0 + 1, 1),
            ev(EV_SYN, 0, 0),
        ]);
        assert_eq!(p.axes, [0, 175, 0, 0, 0, -40]);
        assert_eq!(p.raw_buttons, [0, 1]);
        // Out-of-range codes are not axes and not buttons.
        p.fold(&[
            ev(EV_REL, 8, 1),
            ev(EV_KEY, BTN_0 + 2, 1),
            ev(EV_KEY, 0x110, 1),
        ]);
        assert_eq!(p.axes, [0, 175, 0, 0, 0, -40]);
        assert_eq!(p.raw_buttons, [0, 1]);
    }

    #[test]
    fn a_bounce_inside_repeat_ms_is_one_press_and_a_release_is_never_lost() {
        let mut p = probe();
        let window = number_or(&p.settings["buttons"], "repeat_ms", 0.0) / 1000.0;
        p.raw_buttons = [1, 0];
        p.debounce(10.0);
        assert_eq!(p.buttons, [1, 0]);
        p.raw_buttons = [0, 0];
        p.debounce(10.0 + window / 2.0);
        assert_eq!(p.buttons, [1, 0], "a release inside the window is held");
        p.debounce(10.0 + window * 1.01);
        assert_eq!(p.buttons, [0, 0], "and lands once the window has passed");
    }

    #[test]
    fn on_change_speaks_once_then_owes_a_heartbeat() {
        let mut p = probe();
        let beat = number_or(&p.settings["pacing"], "heartbeat_s", 0.0);
        p.axes[1] = 175;
        let frame = p.telemetry(false, 1.0, "A").expect("a change is news");
        assert_eq!(frame["raw"]["y"], json!(175));
        assert_eq!(frame["moving"], json!(true));
        assert!(
            p.telemetry(false, 1.05, "A").is_none(),
            "a held deflection is not news"
        );
        assert!(
            p.telemetry(false, 1.0 + beat, "A").is_some(),
            "but a heartbeat is owed"
        );
        assert!(
            p.telemetry(true, 1.0 + beat + 0.01, "A").is_some(),
            "and a poll always answers"
        );
    }

    #[test]
    fn letting_go_sends_one_zero_frame_after_zero_after_ms() {
        let mut p = probe();
        p.settings["pacing"]["heartbeat_s"] = json!(0);
        let after = number_or(&p.settings["pacing"], "zero_after_ms", 0.0) / 1000.0;
        p.axes[0] = 200;
        assert!(p.telemetry(false, 1.0, "A").is_some());
        p.axes[0] = 0;
        // The change itself is a frame, and it reads still.
        let release = p.telemetry(false, 1.05, "A").unwrap();
        assert_eq!(release["moving"], json!(false));
        assert!(p.telemetry(false, 1.0 + after / 2.0, "A").is_none());
        assert!(
            p.telemetry(false, 1.0 + after + 0.01, "A").is_some(),
            "one explicit zero"
        );
        assert!(
            p.telemetry(false, 1.0 + after + 5.0, "A").is_none(),
            "and only one"
        );
    }

    #[test]
    fn every_beat_speaks_every_beat() {
        let mut p = probe();
        p.settings["pacing"]["when"] = json!("every_beat");
        assert!(p.telemetry(false, 1.0, "A").is_some());
        assert!(p.telemetry(false, 1.05, "A").is_some());
    }

    #[test]
    fn the_telemetry_frame_has_the_subscribers_keys() {
        let mut p = probe();
        p.buttons = [1, 0];
        let frame = p.telemetry(true, 0.0, "AT").unwrap();
        for key in ["probe", "host", "at", "raw", "unit", "buttons", "moving"] {
            assert!(frame.get(key).is_some(), "{key}");
        }
        assert_eq!(frame["buttons"], json!({"left": 1, "right": 0}));
        assert_eq!(frame["raw"].as_object().unwrap().len(), 6);
        assert_eq!(frame["unit"].as_object().unwrap().len(), 6);
    }

    #[test]
    fn the_status_carries_the_convention_the_whole_pacing_group_and_the_build() {
        let p = probe();
        let status = p.status_payload("online", Some("AT"));
        assert_eq!(status["axes"], json!(AXIS_NAMES));
        assert_eq!(status["frame"], json!(AXIS_FRAME));
        assert_eq!(status["sense_confirmed"], json!(false));
        assert_eq!(
            status["convention"]["y"]["positive"],
            json!("forward, away from the operator")
        );
        // `check-pacing-declaration.py`: the WHOLE group reaches the wire, so
        // a key added to the defaults reaches it without a second edit.
        let declared = p.defaults["pacing"].as_object().unwrap();
        for key in declared.keys() {
            assert!(
                status["pacing"].get(key).is_some(),
                "pacing.{key} missing from the status"
            );
        }
        assert_eq!(status["pacing"]["rate_hz"], json!(p.rate));
        assert_eq!(status["rate_hz"], json!(p.rate));
        assert_eq!(status["full_scale"].as_object().unwrap().len(), 6);
        assert_eq!(
            status["client_id"],
            json!("APK_SpaceNavigator_bench_event9")
        );
        assert_eq!(status["config_topic"], json!(p.topics.config));
        assert_eq!(status["build"]["source_sha"].as_str().unwrap().len(), 12);
        assert_eq!(status["at"], json!("AT"));
        assert_eq!(status["tuning_frozen"], json!(false));
        // The ONE published copy of the declared defaults (the window reads it).
        assert_eq!(status["defaults"], p.defaults);
        // Small enough for rumqttc's default 10 KiB packet ceiling, Will included.
        assert!(status.to_string().len() < 8 * 1024, "{}", status.to_string().len());
    }

    /// `check-will-shape.py`, re-expressed: the Will differs from a live
    /// status only on `state`, on `at` → `connected_at`, and on the two keys
    /// that say its tuning is frozen.
    #[test]
    fn the_will_is_the_status_with_state_flipped() {
        let p = probe();
        let live = p.status_payload("online", Some("A-LIVE-STAMP"));
        let will = p.will("CONNECT");
        let (live, will) = (live.as_object().unwrap(), will.as_object().unwrap());
        let may_differ = ["state", "tuning_frozen", "tuning_as_of"];
        for (key, value) in live {
            if key == "at" {
                continue;
            }
            let theirs = will
                .get(key)
                .unwrap_or_else(|| panic!("the Will has LOST `{key}`"));
            if !may_differ.contains(&key.as_str()) {
                assert_eq!(
                    theirs, value,
                    "the Will and the live status disagree on `{key}`"
                );
            }
        }
        for key in will.keys() {
            assert!(
                live.contains_key(key) || key == "connected_at",
                "the Will alone carries `{key}`"
            );
        }
        assert!(
            !will.contains_key("at"),
            "`at` on a Will reads as a time of death"
        );
        assert_eq!(will["connected_at"], json!("CONNECT"));
        assert_eq!(will["state"], json!("offline"));
        assert_eq!(will["tuning_frozen"], json!(true));
        assert_eq!(will["tuning_as_of"], json!("CONNECT"));
        for key in ["axes", "frame", "convention", "full_scale", "pacing"] {
            assert!(
                will.contains_key(key),
                "a dead bench cannot re-derive `{key}`"
            );
        }
    }

    #[test]
    fn a_config_overlays_names_what_it_cannot_honour_and_clearing_is_defaults() {
        let mut p = probe();
        let doc = json!({"by": "tester", "settings": {"pacing": {"rate_hz": 50}, "diag": {}, "transport": {"grab": true}}});
        let adopted = p.honour_settings(doc.to_string().as_bytes(), "T1");
        assert_eq!(
            adopted,
            Adopted::Applied {
                from: "tester".into(),
                ignored: vec!["diag"]
            }
        );
        assert_eq!(p.rate, 50);
        assert!(p.wants_grab());
        assert_eq!(
            p.status_payload("online", None)["settings_from"],
            json!("tester")
        );
        assert_eq!(p.settings_at, "T1");

        assert!(matches!(
            p.honour_settings(b"{not json", "T2"),
            Adopted::Refused(_)
        ));
        assert_eq!(p.rate, 50, "a refused document changes nothing");
        assert!(matches!(
            p.honour_settings(b"[1,2]", "T2"),
            Adopted::Refused(_)
        ));

        assert_eq!(p.honour_settings(b"", "T3"), Adopted::Cleared);
        assert_eq!(p.settings, p.defaults);
        assert_eq!(p.settings_from, "default");
        assert!(!p.wants_grab());
        // A bare document with no `settings` wrapper and no `by` is the bus's.
        assert!(matches!(
            p.honour_settings(br#"{"pacing":{"rate_hz":0}}"#, "T4"),
            Adopted::Applied { .. }
        ));
        assert_eq!(p.settings_from, "bus");
        assert!(
            p.rate >= 1,
            "a zero rate is clamped, never a divide by zero"
        );
    }

    #[test]
    fn control_is_three_words_from_json_or_bare() {
        assert_eq!(control_word(br#"{"command":"poll"}"#), "poll");
        assert_eq!(control_word(b" zero\n"), "zero");
        assert_eq!(control_word(br#"{"other":1}"#), "");
    }

    #[test]
    fn a_retained_online_by_another_id_holds_the_subject() {
        let status = json!({"state": "online", "client_id": "APK_SpaceNavigator_bench_event0"});
        assert_eq!(
            holder_of(&status, "APK_SpaceNavigator_bench_event9").as_deref(),
            Some("APK_SpaceNavigator_bench_event0")
        );
        assert_eq!(
            holder_of(&status, "APK_SpaceNavigator_bench_event0"),
            None,
            "our own id is a restart"
        );
        assert_eq!(
            holder_of(&json!({"state": "offline", "client_id": "x"}), "y"),
            None
        );
        assert_eq!(
            holder_of(&json!({"state": "online"}), "y"),
            None,
            "a pre-781.01 document names nobody"
        );
    }

    #[test]
    fn synthetic_rests_and_stays_inside_the_full_scale() {
        let mut p = probe();
        let full = number_or(&p.defaults["axes"]["x"], "full_scale", 0.0) as i32;
        for _ in 0..(21 * p.rate / 2) {
            p.drain_synthetic();
            assert!(p.axes.iter().all(|v| v.abs() <= full));
        }
        assert_eq!(
            p.axes, [0; 6],
            "the twelve-second cycle rests from nine to twelve"
        );
    }
}
