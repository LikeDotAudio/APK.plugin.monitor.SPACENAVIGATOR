// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! One session: find the puck, claim its node, ask the wire whether the
//! subject is free, connect under a Will, and read until something ends it.
//!
//! Owns: the order those happen in, and every syscall and broker call. The
//! rules they follow are `probe.rs`'s; this file is where they meet the
//! kernel and the broker.
//!
//! THIS IS ITS OWN SESSION, NOT THE RUNNER'S. The runner's connection carries
//! `incoming/state`, the config.ini document, the API description and the
//! selftest for the token `spacenavigator`. The puck's own contract is older
//! and the web SpaceMouse window, the Scanalyzer relay and the NMOS bridge all
//! read it: client id `APK_SpaceNavigator_<host>_<eventN>`, a retained status
//! whose Will is the same document, a subject that refuses a second holder,
//! and a retained `config` it tunes itself from. One connection cannot be
//! both, because the client id and the Will are properties of a connection.
//!
//! THE ORDER IS THE POINT. `claim` (the per-node lock) runs BEFORE
//! `subject_holder` and before the client exists, so a second probe on one
//! node puts nothing on the wire — no CONNACK, no retained `online`, no Will.
//! Moved down, it would still refuse and still look right, and quietly put
//! the flap back one CONNACK at a time (PLAN-854.02). `tests` hold the order.

use crate::evdev::{self, Node};
use crate::lock;
use crate::probe::{Adopted, Probe, control_word, holder_of};
use crate::settings::Tunables;
use apk_plugin_runner::session::Session;
use rumqttc::{Event, Outgoing, Packet, QoS};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const TAG: &str = "SpaceNavigator";

/// Why a session ended, which decides what `run_agent` does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// No node declared itself a puck (or the given one would not open).
    NoPuck,
    /// Another reader holds the node, or another probe holds the subject.
    Refused,
    /// The device went away under us.
    Unplugged,
    /// Our id is being taken off us by another client. Not retried in-process:
    /// the container restarts, and a supervisor that retried silently would
    /// restart straight back into the loop it just detected.
    Evicted,
}

/// What a session reports back: why it ended, and the reconnect policy in
/// force at the end (the retained config may have moved it).
pub struct Outcome {
    pub ended: Ended,
    pub reconnect: bool,
    pub reconnect_ms: u64,
}

enum Wire {
    ConnAck,
    Message(String, Vec<u8>),
}

fn qos(level: u8) -> QoS {
    match level {
        0 => QoS::AtMostOnce,
        1 => QoS::AtLeastOnce,
        _ => QoS::ExactlyOnce,
    }
}

pub fn iso_now() -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default();
    apkaudio_contracts::time::iso_from_unix_ms(ms)
}

/// The subject's host: the configured one, or the kernel's name for this box.
///
/// READ FROM `/proc/sys/kernel/hostname`, the same string `gethostname(2)`
/// returns, so this module needs no `libc` — the raw calls stay in the device
/// modules (`evdev.rs`, `lock.rs`). Not the runner's `node_name()`: that one is
/// shortened and coerced for client ids, and the subject must keep the host's
/// own spelling or every retained topic under it moves.
pub fn hostname(t: &Tunables) -> String {
    if !t.host.trim().is_empty() {
        return t.host.trim().to_string();
    }
    kernel_hostname().unwrap_or_else(|| "unknown".into())
}

fn kernel_hostname() -> Option<String> {
    let raw = std::fs::read_to_string("/proc/sys/kernel/hostname").ok()?;
    let name = raw.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The puck's broker session, from the runner's one constructor (credentials,
/// pacing rules), with this probe's keep-alive.
fn session(t: &Tunables, role: &str, host: &str, port: u16) -> Session {
    Session::new(crate::self_test::MODULE, role)
        .to(host, port)
        .keep_alive(Duration::from_secs(t.keepalive_s))
}

/// Open the puck: generated, the node `config.ini` names, or the first node
/// under `input_dir` that declares six axes and BTN_MISC buttons.
fn open_puck(t: &Tunables, probe: &mut Probe, quiet: bool) -> Option<Option<Node>> {
    if t.synthetic {
        probe.node = Some("synthetic".into());
        probe.identity = Some(json!({"name": "Synthetic SpaceNavigator", "model": "synthetic"}));
        println!("🎛️ [{TAG}] SYNTHETIC — no device is attached; the axes below are generated.");
        return Some(None);
    }
    let (node, identity) = if t.node.trim().is_empty() {
        evdev::find(&t.input_dir)?
    } else {
        let node = match Node::open(t.node.trim()) {
            Ok(node) => node,
            Err(e) => {
                if !quiet {
                    if e.kind() == std::io::ErrorKind::PermissionDenied {
                        println!("❌ [{TAG}] {} is not readable as this user.", t.node);
                        println!(
                            "   Add the host's `input` group (APK_INPUT_GID) rather than running as root."
                        );
                    } else {
                        println!("❌ [{TAG}] {}: {e}", t.node);
                    }
                }
                return None;
            }
        };
        // Named by the operator, so used — but said when it does not look
        // like a puck, since six flat axes would otherwise be the only clue.
        if !node
            .capabilities()
            .map(|c| c.is_six_axis_puck())
            .unwrap_or(false)
        {
            println!(
                "⚠️ [{TAG}] {} does not declare six axes and BTN_MISC buttons; reading it anyway",
                t.node
            );
        }
        let identity = node.identity().unwrap_or(evdev::Identity {
            name: node.path.clone(),
            vendor: 0,
            product: 0,
        });
        (node, identity)
    };
    println!("🕹️ [{TAG}] {} on {}", identity.name, node.path);
    probe.node = Some(node.path.clone());
    probe.identity = Some(identity.to_json());
    Some(Some(node))
}

/// Take the per-node claim, or say who has it. Skipped for a GIVEN client id:
/// the lock guards a DERIVED id colliding, and a given one cannot collide
/// that way — two readers of one node is something the kernel supports.
fn claim(t: &Tunables, probe: &Probe, quiet: bool) -> Result<Option<lock::NodeLock>, ()> {
    if probe.client_id_given {
        return Ok(None);
    }
    let node = probe.node.clone().unwrap_or_default();
    let Some(path) = lock::path_for(&node, &t.lock_dirs) else {
        println!(
            "⚠️ [{TAG}] no node lock: none of {:?} is writable",
            t.lock_dirs
        );
        return Ok(None);
    };
    match lock::take(&path) {
        Ok(Some(held)) => Ok(Some(held)),
        Ok(None) => {
            println!("⚠️ [{TAG}] no node lock ({path}) — carrying on unguarded");
            Ok(None)
        }
        Err(_) if quiet => Err(()),
        Err(taken) => {
            println!(
                "❌ [{TAG}] {node} is already being read by {}.",
                lock::describe_holder(&taken.holder)
            );
            println!(
                "   Both would present the client id '{}', derived from the node — and a",
                probe.client_id
            );
            println!(
                "   broker evicts the older session the moment the second presents it, so each"
            );
            println!("   one's Will marks the subject offline while the other is alive.");
            println!("   Refusing before touching the broker, so the wire carries none of it.");
            println!("   Stop that process, point this one at another `node`, or give it its own");
            println!(
                "   `client_id` (and then its own `branch`, or the retained status refuses"
            );
            println!("   it next). `take_over` does not apply: the kernel releases this lock when");
            println!("   its holder dies, so unlike a retained document it is never stale.");
            println!("   Lock: {}", taken.path);
            Err(())
        }
    }
}

/// The client id holding this subject on the wire, or None.
///
/// Read with a THROWAWAY id — never this probe's own, which would evict the
/// incumbent to ask whether it is there. A retained message arrives on the
/// subscription, so this is a bounded wait for one round trip, not a poll.
/// The bus not answering is not a reason to refuse to start.
fn subject_holder(t: &Tunables, probe: &Probe, host: &str, port: u16) -> Option<String> {
    // The runner's unique id (`apk-spacenavigator-ask-<node>-<pid>-<nonce>`).
    let (client, mut connection) = session(t, "ask", host, port).capacity(10).connect();
    let _ = client.try_subscribe(probe.topics.status.clone(), QoS::AtLeastOnce);
    let deadline = Instant::now() + Duration::from_millis(t.subject_wait_ms);
    let mut held = Value::Null;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match connection.recv_timeout(left) {
            Ok(Ok(Event::Incoming(Packet::Publish(p)))) if p.topic == probe.topics.status => {
                held = serde_json::from_slice(&p.payload).unwrap_or(Value::Null);
                break;
            }
            Ok(Ok(_)) => {}
            Ok(Err(e)) => {
                println!("⚠️ [{TAG}] could not read the retained status — {e}");
                return None;
            }
            Err(_) => break,
        }
    }
    let _ = client.try_disconnect();
    holder_of(&held, &probe.client_id)
}

/// The session's event loop, on its own thread, feeding the reader over a
/// channel. It holds no client: when the reader drops its client after the
/// farewell, the loop runs out of requests and ends.
fn pump(
    mut connection: rumqttc::Connection,
    stopping: Arc<AtomicBool>,
    done: mpsc::Sender<()>,
) -> Receiver<Wire> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("spacenavigator:puck-session".into())
        .spawn(move || {
            let mut backoff = apkaudio_contracts::broker_backoff::Backoff::new();
            for event in connection.iter() {
                if event.is_err() && stopping.load(Ordering::Relaxed) {
                    break;
                }
                let Some(event) = apkaudio_contracts::broker_backoff::step(
                    "spacenavigator",
                    &mut backoff,
                    event,
                    |e| matches!(e, rumqttc::ConnectionError::ConnectionRefused(_)),
                ) else {
                    continue;
                };
                let wire = match event {
                    Event::Incoming(Packet::ConnAck(_)) => Wire::ConnAck,
                    Event::Incoming(Packet::Publish(p)) => {
                        Wire::Message(p.topic, p.payload.to_vec())
                    }
                    Event::Outgoing(Outgoing::Disconnect) => break,
                    _ => continue,
                };
                if tx.send(wire).is_err() && !stopping.load(Ordering::Relaxed) {
                    break;
                }
            }
            let _ = done.send(());
        })
        .expect("the puck session thread starts");
    rx
}

struct Live<'a> {
    t: &'a Tunables,
    probe: Probe,
    node: Option<Node>,
    client: rumqttc::Client,
    epoch: Instant,
}

impl Live<'_> {
    fn now(&self) -> f64 {
        self.epoch.elapsed().as_secs_f64()
    }

    fn publish_status(&self, state: &str) {
        let payload = self.probe.status_payload(state, Some(&iso_now()));
        // Counted (ROAD-3478): a refusal is a publish_failure, not silence.
        apk_plugin_runner::loopback::published(
            self.client
                .try_publish(
                    self.probe.topics.status.clone(),
                    qos(self.probe.status_qos()),
                    self.probe.retain_status(),
                    payload.to_string(),
                )
                .is_ok(),
        );
    }

    fn publish_telemetry(&mut self, force: bool) {
        let now = self.now();
        if let Some(frame) = self.probe.telemetry(force, now, &iso_now()) {
            apk_plugin_runner::loopback::published(
                self.client
                    .try_publish(
                        self.probe.topics.telemetry.clone(),
                        qos(self.probe.telemetry_qos()),
                        false,
                        frame.to_string(),
                    )
                    .is_ok(),
            );
        }
    }

    /// EVIOCGRAB — take the node, or give it back. Off by default and it must
    /// stay that way: a control surface that silently stops the desktop
    /// seeing the puck is a support call. A failed grab is said and not
    /// stopped for — the puck still reads; `transport.grabbed` says false.
    fn apply_grab(&mut self) {
        let Some(node) = &self.node else { return };
        let want = self.probe.wants_grab();
        if want == self.probe.grabbed {
            return;
        }
        match node.grab(want) {
            Ok(()) => {
                self.probe.grabbed = want;
                println!(
                    "🕹️ [{TAG}] event node {}",
                    if want { "grabbed" } else { "released" }
                );
            }
            Err(e) => println!(
                "⚠️ [{TAG}] could not {} the node — {e}",
                if want { "grab" } else { "release" }
            ),
        }
    }

    /// True when the session must end (evicted).
    fn on_wire(&mut self, wire: Wire) -> bool {
        match wire {
            Wire::ConnAck => {
                let now = self.now();
                if self.probe.note_connect(now) {
                    println!(
                        "❌ [{TAG}] Connected {} times in {:.0}s — another client is presenting '{}' and the broker is handing the session back and forth.",
                        self.probe.connects(),
                        self.t.eviction_window_s,
                        self.probe.client_id
                    );
                    println!("   Every one of those evictions fired this probe's Will and marked");
                    println!(
                        "   {} offline with the puck plugged in and working.",
                        self.probe.topics.status
                    );
                    println!(
                        "   Stopping rather than going on publishing that. Find the other probe"
                    );
                    println!(
                        "   (it is probably on the same event node), or give this one its own"
                    );
                    println!("   `client_id` and `branch`.");
                    return true;
                }
                println!("✅ [{TAG}] connected as {}", self.probe.client_id);
                // The retained config is waiting on the wire: subscribing IS
                // the read, and an untuned bench simply has nothing there.
                for topic in [&self.probe.topics.control, &self.probe.topics.config] {
                    let _ = self.client.try_subscribe(topic.clone(), QoS::AtMostOnce);
                    println!("📡 [Subscribed] {topic}");
                }
                self.apply_grab();
                self.publish_status("online");
            }
            Wire::Message(topic, payload) if topic == self.probe.topics.config => {
                match self.probe.honour_settings(&payload, &iso_now()) {
                    Adopted::Refused(why) => {
                        println!("⚠️ [{TAG}] configuration ignored, {why}");
                        return false;
                    }
                    Adopted::Cleared => {
                        println!("⚙️ [{TAG}] configuration cleared — back to defaults")
                    }
                    Adopted::Applied { from, ignored } => {
                        println!("⚙️ [{TAG}] configuration adopted from {from}");
                        for group in ignored {
                            let why = crate::settings::UNHONOURED
                                .iter()
                                .find(|(g, _)| *g == group)
                                .map_or("", |(_, w)| *w);
                            println!("   • '{group}' not applied — {why}");
                        }
                    }
                }
                self.apply_grab();
                self.publish_status("online");
            }
            Wire::Message(topic, payload) if topic == self.probe.topics.control => {
                match control_word(&payload).as_str() {
                    "ping" => self.publish_status("online"),
                    "poll" => self.publish_telemetry(true),
                    "zero" => {
                        self.probe.forget_published();
                        self.publish_telemetry(true);
                    }
                    _ => {}
                }
            }
            Wire::Message(..) => {}
        }
        false
    }
}

/// One session, start to end. `last` is how the previous one ended: a
/// refusal or a missing puck is said once, not on every retry — a bench
/// without a puck is a steady state, and a log repeating it every
/// `reconnect_ms` hides everything else.
pub fn run(t: &Tunables, host: &str, port: u16, last: Option<Ended>) -> Outcome {
    let said = |kind: Ended| last == Some(kind);
    let host_name = hostname(t);
    let mut probe = match Probe::new(t, &host_name, &iso_now()) {
        Ok(probe) => probe,
        Err(why) => {
            // A host the contract's bareMetal grammar refuses: no subject this
            // probe could publish under, and retrying will not change the
            // hostname. Stop, with the reason.
            apk_plugin_runner::elog!(error, "🛑 [{TAG}] host '{host_name}' gives no bareMetal subject: {why}");
            return Outcome { ended: Ended::Refused, reconnect: false, reconnect_ms: 0 };
        }
    };
    let policy = |p: &Probe, ended| {
        let (reconnect, reconnect_ms) = p.reconnect();
        Outcome {
            ended,
            reconnect,
            reconnect_ms,
        }
    };

    let Some(node) = open_puck(t, &mut probe, said(Ended::NoPuck)) else {
        if !said(Ended::NoPuck) {
            println!(
                "❌ [{TAG}] no six-axis puck under {} — plug one in, or name it with `node`.",
                t.input_dir
            );
        }
        return policy(&probe, Ended::NoPuck);
    };
    // The node is resolved, so the id can be — here, ahead of the broker, so
    // the lock's refusal can name the id the two probes would have shared.
    probe.derive_client_id(&t.client_id_prefix);

    // BEFORE THE BROKER — see the module note.
    let Ok(held) = claim(t, &probe, said(Ended::Refused)) else {
        return policy(&probe, Ended::Refused);
    };

    let holder = if t.take_over {
        None
    } else {
        subject_holder(t, &probe, host, port)
    };
    if let Some(holder) = holder {
        if said(Ended::Refused) {
            return policy(&probe, Ended::Refused);
        }
        println!(
            "❌ [{TAG}] {} is already served by '{holder}', and this probe is '{}'.",
            probe.topics.root, probe.client_id
        );
        println!("   One retained status document per subject: a second probe here would");
        println!("   overwrite it, and its Will would mark the subject offline while the");
        println!("   first is still alive. Refusing rather than racing. Stop the other probe,");
        println!("   give this one its own `branch`, or `take_over` if the status is stale.");
        return policy(&probe, Ended::Refused);
    }

    // The bus is told the puck is gone even if this process is killed
    // outright — a probe that only says goodbye on a clean exit never does.
    let connected_at = iso_now();
    let will = probe.will(&connected_at);
    // THE PROBE'S OWN ID, kept (`with_client_id`): the retained status names
    // it and `subject_holder` reads it back — it is addressed, not incidental.
    let (client, connection) = session(t, "puck", host, port)
        .with_client_id(probe.client_id.clone())
        .last_will(probe.topics.status.clone(), will.to_string())
        .capacity(64)
        .connect();
    let stopping = Arc::new(AtomicBool::new(false));
    let (done_tx, done_rx) = mpsc::channel();
    let wire = pump(connection, stopping.clone(), done_tx);

    let mut live = Live {
        t,
        probe,
        node,
        client,
        epoch: Instant::now(),
    };
    println!(
        "📤 [{TAG}] publishing to {} at {} Hz",
        live.probe.topics.telemetry, live.probe.rate
    );
    let exhaust = crate::settings::flag_or(
        &live.probe.settings["transport"],
        "drain_to_exhaustion",
        true,
    );
    let mut next_beat = live.now();
    let ended = loop {
        apk_plugin_runner::tick();
        let wait_ms = ((next_beat - live.now()) * 1000.0).ceil().max(0.0) as i32;
        match &live.node {
            // The puck is read to exhaustion on every wake-up: the six axes
            // arrive as six events and a SYN, and a frame published between
            // them would put the hand somewhere it has never been.
            Some(node) => {
                if node.wait(wait_ms) {
                    match node.drain(t.read_events, exhaust) {
                        Ok(events) => {
                            // TRAFFIC, counted for the loopback telemetry
                            // (ROAD-3478): one per evdev event off the puck.
                            for _ in &events {
                                apk_plugin_runner::loopback::packet_received();
                            }
                            live.probe.fold(&events)
                        }
                        Err(e) => {
                            println!("🔌 [{TAG}] device went away ({e})");
                            break Ended::Unplugged;
                        }
                    }
                }
            }
            None => std::thread::sleep(Duration::from_millis(wait_ms as u64)),
        }
        let mut evicted = false;
        while let Ok(message) = wire.try_recv() {
            if live.on_wire(message) {
                evicted = true;
                break;
            }
        }
        if evicted {
            break Ended::Evicted;
        }
        // THE BEAT. Events are folded as they come; a frame is considered
        // once per period, and `probe.telemetry` decides whether it is news.
        let now = live.now();
        if now >= next_beat {
            if live.node.is_none() {
                live.probe.drain_synthetic();
            }
            live.probe.debounce(now);
            live.publish_telemetry(false);
            next_beat += live.probe.period;
            if next_beat < now {
                next_beat = now + live.probe.period;
            }
        }
    };

    // The farewell: an explicit `offline`, the grab handed back before the
    // descriptor closes (so the log says the puck came back), then the lock.
    live.publish_status("offline");
    if live.probe.grabbed {
        if live
            .node
            .as_ref()
            .is_some_and(|node| node.grab(false).is_ok())
        {
            println!("🕹️ [{TAG}] event node released");
        }
        live.probe.grabbed = false;
    }
    stopping.store(true, Ordering::Relaxed);
    let _ = live.client.try_disconnect();
    let outcome = policy(&live.probe, ended);
    drop(live);
    let _ = done_rx.recv_timeout(Duration::from_millis(t.subject_wait_ms));
    drop(held);
    outcome
}

#[cfg(test)]
mod tests {
    /// `check-node-lock-order.py`, re-expressed: in `run`, the node claim is
    /// taken before the subject is asked about and before the client exists.
    /// Read from this file's own source, because what it guards is a
    /// STATEMENT ORDER — running it would need the very broker the order
    /// exists to keep out of it. The mutant arms prove the check can fail.
    fn order_ok(source: &str) -> Result<(), String> {
        let body = source
            .split("pub fn run(")
            .nth(1)
            .ok_or("no `run` in session.rs")?;
        let body = body.split("\n}\n").next().unwrap_or(body);
        let at = |needle: &str| body.find(needle);
        let guard = at("claim(t, &probe,").ok_or("absent: `run` never takes the node lock")?;
        for bus in ["subject_holder(", ".connect();"] {
            let place = at(bus).ok_or_else(|| format!("`run` no longer calls {bus}"))?;
            if guard > place {
                return Err(format!("order: the node lock is taken after `{bus}`"));
            }
        }
        Ok(())
    }

    #[test]
    fn the_node_lock_is_taken_before_the_broker_is_touched() {
        let source = include_str!("session.rs");
        assert_eq!(order_ok(source), Ok(()));

        let moved = source
            .replacen(
                "    let Ok(held) = claim(t, &probe, said(Ended::Refused)) else {",
                "    let Ok(held) = Ok::<_, ()>(()) else {",
                1,
            )
            .replacen(
                "    let connected_at = iso_now();",
                "    let _late = claim(t, &probe, false);\n    let connected_at = iso_now();",
                1,
            );
        assert!(
            order_ok(&moved).unwrap_err().starts_with("order"),
            "moving the guard down must go red"
        );

        let removed = source.replacen(
            "claim(t, &probe, said(Ended::Refused))",
            "Ok::<_, ()>(())",
            1,
        );
        assert!(
            order_ok(&removed).unwrap_err().starts_with("absent"),
            "removing the guard must go red"
        );
    }
}
