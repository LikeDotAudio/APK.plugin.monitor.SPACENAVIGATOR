// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `apkaudio-spacenavigator` — a six-axis puck on the bus.
//!
//! A 3Dconnexion SpaceNavigator is a GENERATOR: six axes and two buttons that
//! produce values nobody asked for, because a hand is resting on the puck.
//! Wire it to one canvas and you have one canvas that pans; wire it to the bus
//! and the schematic canvas, the Scanalyzer point cloud, the vision mixer and
//! anything built next year subscribe without this crate learning their names.
//! It never touches a database: what the puck did is written by the same
//! bridge that writes every other node, through the bus.
//!
//! # Topics
//!
//! ```text
//! APK.audio/System/BareMetal/{target}/{branch}/{host}/telemetry  the six axes, raw and shaped, paced
//! APK.audio/System/BareMetal/{target}/{branch}/{host}/status     retained; the Will is the same document
//! APK.audio/System/BareMetal/{target}/{branch}/{host}/control    ping | poll | zero
//! APK.audio/System/BareMetal/{target}/{branch}/{host}/config     retained, READ — how it is tuned
//! ```
//!
//! `APK.audio/System/BareMetal/HID/SpaceNavigator/<host>/…` with the shipped
//! `config.ini`. The subject is the HOST; the client id is not — it is
//! `APK_SpaceNavigator_<host>_<eventN>`, unique per connection (PLAN-781.01),
//! and a second probe on a subject the retained status says is taken is
//! REFUSED rather than allowed to fight over the one document.
//!
//! # Where things are
//!
//! * [`evdev`] — the kernel: event nodes, capabilities, `input_event`.
//! * [`settings`] — `config.ini`, the declared settings, `shape()`.
//! * [`probe`] — the state, the pacing, and every payload. No I/O.
//! * [`lock`] — one reader per event node.
//! * [`session`] — the order it all happens in, and the broker.
//!
//! This was `spacenavigator_probe.py` (1905 lines) until PLAN-3316.01 moved
//! every plugin onto `apk-plugin-runner`. Its four `check-*.py` scripts are
//! unit tests here now: the Will's shape (`probe`), the pacing declaration
//! (`settings` + `probe`), the node-lock order (`session` + `lock`), and the
//! event filter reading both EV_REL and EV_ABS (`probe`, `evdev`).

pub mod bench;
pub mod evdev;
pub mod lock;
pub mod probe;
pub mod self_test;
pub mod session;
pub mod settings;

use session::Ended;
use std::time::{Duration, Instant};

/// This crate's `config.ini`, baked in — the runner publishes the same text.
pub const CONFIG_INI: &str = include_str!("../config.ini");

/// Blocking agent loop — the runner puts it on its own thread.
///
/// The broker address comes from the runner (`MQTT_HOST`/`MQTT_PORT`). One
/// session per puck-plugged-in; an unplug, a missing puck or a refusal waits
/// `reconnect_ms` and looks again, ticking the runner's watchdog all the
/// while. Returns — and so exits the container non-zero — only on eviction,
/// a config.ini that does not read, or with `reconnect` off.
pub fn run_agent(mqtt_host: &str, mqtt_port: u16) {
    let tunables = match settings::Tunables::load() {
        Ok(t) => t,
        Err(why) => {
            apk_plugin_runner::elog!(error, "🛑 [SpaceNavigator] {why}");
            apk_plugin_runner::loopback::fatal(format!("config.ini: {why}"));
            return;
        }
    };
    let mut last: Option<Ended> = None;
    loop {
        let outcome = session::run(&tunables, mqtt_host, mqtt_port, last);
        if outcome.ended == Ended::Evicted || !outcome.reconnect {
            // The agent stops here (the container restarts it): say why.
            apk_plugin_runner::loopback::fatal(format!(
                "session ended {:?}{}",
                outcome.ended,
                if outcome.reconnect { "" } else { " with reconnect off" }
            ));
            return;
        }
        if last != Some(outcome.ended) {
            println!(
                "🔁 [SpaceNavigator] looking again every {} ms",
                outcome.reconnect_ms
            );
        }
        last = Some(outcome.ended);
        let until = Instant::now() + Duration::from_millis(outcome.reconnect_ms);
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            apk_plugin_runner::tick();
            std::thread::sleep(left.min(Duration::from_secs(1)));
        }
    }
}
