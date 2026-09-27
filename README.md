# APK:plugin:SPACENAVIGATOR

A six-axis puck (3Dconnexion SpaceNavigator, or anything the kernel reports the same way) on the bus: six axes and two buttons, one container.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: it runs a binary from the shared plugin image built by `APK:discovery` |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.monitor.SPACENAVIGATOR.git) — crate `apkaudio-spacenavigator`, bin `apk-spacenavigator`, bus token `spacenavigator` |
| **Profile** | `puck` |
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

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*
