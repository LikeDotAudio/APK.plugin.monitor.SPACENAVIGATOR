# APK:plugin:SPACENAVIGATOR

**Documentation:** [Manual](Documentation/%F0%9F%A7%A9Manual%20and%20Artifacts/MANUAL.md) · [Contracts](Documentation/%F0%9F%A4%9DStandards%20and%20Protocols/CONTRACTS.md) · [Character](Documentation/%F0%9F%8F%9BPhilosophy/CHARACTER.md) · [Development ideas](Documentation/%F0%9F%92%A1Notes%20and%20Ideas/DEVELOPMENT-IDEAS.md)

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
It is also in the image: `docker exec Plugin-SPACENAVIGATOR apk-spacenavigator-bench find`.

`confirm-sense` takes the node's EVIOCGRAB for its run (so the desktop holds still while
you push) and **refuses when another reader holds it** — the probe does whenever the
retained `config` says `transport.grab: true` (this bench's does, since 2026-11-08), and
then not one event would reach the form: six NOT OBSERVED with a hand on the puck.

## Confirming the sense by hand (ROAD-3677) — one minute

Nobody has yet moved the cap for the record. Everything else is ready:
`sense_confirmed` is `false`, every axis is `invert: false`, `sensitivity 1`, `deadband 4`,
`full_scale 350`, `curve linear` — so today `unit = raw / 350` on every axis, unsigned and
unswapped. The declared frame is right-handed, **+X right, +Y forward (away from you),
+Z up**; pitch + = nose up, roll + = tilt right, yaw + = counter-clockwise seen from above.

1. Type (from the repo root, in a terminal or as a `! …` line in a Claude session):

   ```
   bash 'PODS/POD.THICK/PLUGINS/PLUGIN.SPACENAVIGATOR/Docker/confirm-sense.sh'
   ```

   It releases the probe's grab for the run (retained `config` with `transport.grab: false`),
   runs the form in `Plugin-SPACENAVIGATOR`, and puts the original `config` back byte for
   byte on any exit, Ctrl+C included.

2. Six prompts, in this order. For each: **push and hold about a second, firmly, then let
   go** — the prompt ends half a second after the cap is still, and gives up after 20 s.

   | # | axis | do this |
   |---|---|---|
   | 1 | x | slide the cap **right** |
   | 2 | y | slide it **forward, away from you** |
   | 3 | z | **lift** it up |
   | 4 | pitch | tilt the **front edge up** (nose up) |
   | 5 | roll | tilt it to the **right** |
   | 6 | yaw | twist it **counter-clockwise** (seen from above) |

3. Read the table it prints. Per axis the verdict is:
   - `agrees` — nothing to do.
   - `INVERTED` — set `invert: true` on that axis in the retained `config` (the SpaceMouse
     window does it), one place for every subscriber; never a sign flip in a consumer.
   - `WRONG AXIS (…)` — an axis-order fault: not fixable from the config; report it.
   - `NOT OBSERVED` — pushed too softly (the bar is 60 counts of 350) or too late; run again.

4. All six `agrees` → flipping `SENSE_CONFIRMED` to `true` in `SRC/src/probe.rs` is the
   deliberate edit the form asks for (it never sets it itself). Say "all six agree" and a
   session can make that edit and rebuild (`up-stack.sh PLUGIN.SPACENAVIGATOR`).

Watching the live mapping instead (no form, the probe's own numbers, `raw` = counts and
`unit` = what every consumer gets):

```
mosquitto_sub -h 127.0.0.1 -t 'APK.audio/System/BareMetal/HID/SpaceNavigator/+/telemetry' | jq -c '{raw,unit}'
```

What is still the owner's after the form: flying each surface (desktop, CAD, Acoustic room
and walls, Mixer, graphs) and tuning `OS.PUCK_ROUTE` speeds
(`PODS/POD.THIN/OS/SpaceMouse/route/route-puck.js`).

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
