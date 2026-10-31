# APK:plugin:SPACENAVIGATOR

A six-axis puck (3Dconnexion SpaceNavigator, or anything the kernel reports the same way) on the bus: six axes and two buttons, one container.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: the service `spacenavigator` `extends` `plugin-bridge` in `PODS/POD.THICK/DISCOVERY.Engine/Docker/plugin-base.yml` (compose network, not host) and runs a binary from the shared plugin image `DISCOVERY.Engine/Docker/Dockerfile` builds; `restart: on-failure` |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.monitor.SPACENAVIGATOR.git) — crate `apkaudio-spacenavigator` (a member of the `DISCOVERY.Engine/SRC` cargo workspace), bins `apk-spacenavigator` (`SRC/src/bin/apk-spacenavigator.rs`) and `apk-spacenavigator-bench`, bus token `spacenavigator` |
| **Profile** | `puck` — its own, which no node role includes: a `devices:` entry naming an unplugged puck stops the container from starting |
| **Talks to** | the broker; one evdev node (`APK_SPACENAVIGATOR_DEVICE` mapped to `/dev/input/event0`, readable through `APK_INPUT_GID`) |

It was `spacenavigator_probe.py` on the `apk-plugins-python` image until PLAN-3316.01; it is Rust on `apk-plugin-runner` now, and the four `check-*.py` scripts that guarded the probe are unit tests in the crate.

## Topics

The puck keeps its own contract, which the SpaceMouse window, the Scanalyzer relay and the NMOS bridge read:

```
APK.audio/System/BareMetal/HID/SpaceNavigator/<host>/telemetry   the six axes, paced
  { probe, host, at, raw{x,y,z,pitch,roll,yaw}, unit{…}, buttons{left,right}, moving }
APK.audio/System/BareMetal/HID/SpaceNavigator/<host>/status      retained; its Last Will is the same document
  { probe, host, state, client_id, device, node, axes, frame, convention, sense_confirmed,
    full_scale{…}, pacing{rate_hz,when,heartbeat_s,zero_frame,zero_after_ms}, rate_hz,
    transport{grab,grabbed}, settings_from, tuning_as_of, tuning_frozen, config_topic,
    build{source_sha,running_from,image_rev?,image_built?}, at | connected_at }
APK.audio/System/BareMetal/HID/SpaceNavigator/<host>/control     ping | poll | zero
APK.audio/System/BareMetal/HID/SpaceNavigator/<host>/config      retained, READ: the SpaceMouse window's settings
```

The runner adds the usual `APK.audio/System/Protocols/spacenavigator/…` (config.ini, `incoming/state`, `incoming/api`, selftest) on its own connection.

**Why a separate session.** The MQTT client id is `APK_SpaceNavigator_<host>_<eventN>`: unique per connection (two probes on one id evict each other forever — PLAN-781.01) and stable across a restart (so the Will stays attached). A second probe on a subject whose retained status names another holder is refused, and a second reader of one event node is refused by a per-node `flock` before it touches the broker at all (PLAN-854.01). `build.source_sha` is a digest of this crate's source, compiled in by `build.rs` (PLAN-856.01).

## How it finds the puck

By what the kernel says, not by a vendor list: the first node under `input_dir` that declares six axes (EV_REL or EV_ABS, codes 0..5) and a button in the BTN_MISC range. In the container that is `/dev/input/event0`, the only node there. `node` in `config.ini` (or `APK_SPACENAVIGATOR_NODE`) names one outright. Unplugged, it looks again every `reconnect_ms`.

## Tuning

Every tunable is in `SRC/config.ini`; `APK_PLUGIN_CONFIG` names a replacement file. The declared settings (per-axis deadband, full scale, curve…; pacing; debounce; QoS; grab) are the SpaceMouse window's defaults and are overlaid live by the retained `config` topic. What the probe cannot act on (`reports`, `device` matching, `consumers`, `diag`) it says so about, once.

## On the bench

```
apk-spacenavigator-bench find            which node is the puck
apk-spacenavigator-bench version         the build stamp the status carries
apk-spacenavigator-bench confirm-sense   six prompts, observed vs declared (never sets sense_confirmed)
```

Run the bench tool from the workspace root, `PODS/POD.THICK/DISCOVERY.Engine/SRC`, with
`cargo run -p apkaudio-spacenavigator --bin apk-spacenavigator-bench -- find`. It touches no broker.

## Run, build, test

```bash
COMPOSE_PROFILES=puck docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.SPACENAVIGATOR/Docker/docker-compose.yml' up -d --build
# From PODS/POD.THICK/DISCOVERY.Engine/SRC:
cargo test -p apkaudio-spacenavigator
```

The puck has no panel file of its own: the SpaceMouse window (`PODS/POD.THIN/OS/SpaceMouse`) reads the
topics above. A hand-written `SpaceNavigator.json` panel that nothing loaded was removed (LOOSE-spacenavigator-spacenavigator).

## When something goes wrong

- **No puck** is a steady state, not a failure: said once, then looked for again every `reconnect_ms`
  (`session::run`, `lib.rs::run_agent`). Unplugged mid-session, the same: `device went away`, then the walk.
- **A second probe** on the same node is refused by the per-node `flock` before it touches the broker; on the
  same subject, by the retained status naming another holder (`SRC/src/lock.rs`, `session::subject_holder`).
  A refusal is retried at `reconnect_ms`, said once.
- **Eviction** — three CONNACKs in twenty seconds — ends the agent; the runner exits non-zero and
  `restart: on-failure` restarts it. So does a config key that is missing (`settings::Tunables::load`), and
  `reconnect = false`.
- The Last Will is the status document itself, so a killed probe still says `offline`.
- The loop calls `apk_plugin_runner::tick()` every pass and while waiting, so a wedge is a stall the runner
  exits on.

## Philosophy

- **Identity is what the kernel reports.** The puck is the first node declaring six axes and BTN_MISC buttons —
  no vendor or product list (`SRC/src/evdev.rs`, `config.ini` "the device"; `bench find`).
- **Every tunable is read, none repeated.** A key missing from `config.ini` stops the agent with its name rather
  than a second copy of the number standing in (`SRC/src/settings.rs`, PLAN-704.01).
- **One holder per subject, refused rather than raced.** Per-node lock before the broker, retained-status check
  before publishing, client id unique per connection and stable across restarts (`SRC/src/lock.rs`,
  `SRC/src/session.rs`, PLAN-781.01 / PLAN-854.01).
- **Say a steady state once.** No puck and refusals are logged once, not every retry (`session::run`).
- **A frame is whole or not at all.** The node is drained to exhaustion each wake-up so a published frame never
  mixes two hand positions (`session.rs` loop, `drain_to_exhaustion`).
- **Not zero heartbeat.** Pacing restates on a heartbeat even when nothing moves (`SRC/src/settings.rs`,
  PLAN-694.01).
- **The binary signs its source.** `build.rs` compiles a digest of the crate into the status
  (`build.source_sha`), so the bus says which copy is running (PLAN-856.01).
- **This plugin owns the defaults.** `SRC/config.ini` declares them once; the probe publishes the whole
  declared settings document retained as `defaults` in its status, and the SpaceMouse window
  (`PODS/POD.THIN/OS/SpaceMouse/settings/space-mouse-settings.js`) seeds its fields from that leaf
  (audit 2026-10-30) — no second copy, no test reading another pod's file.

## Wiki

The depth — principles, architecture, delivery — is in the wiki: [Documentation/README.md](Documentation/README.md).

## Plans

Plans live only in `Documentation/🛣Roadmap/roadmap.htm` at the root of APK.audio.

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*

<!-- wiki:smoke -->
**Smoke test** — ✅ PASS 2/2 since 2026-10-30 12:51 EDT — [results](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/SMOKE.md)
<!-- /wiki:smoke -->
