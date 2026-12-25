# PLUGIN.SPACENAVIGATOR contracts

← [Standards and Protocols](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

Every contract that this code keeps. The paths are under `SRC/`.

## MQTT topics (under `APK.audio/System/BareMetal/HID/SpaceNavigator/<host>/`)

| Topic | Direction | Retained | Payload | Kept by |
|---|---|---|---|---|
| `telemetry` | publish | no | `{probe, host, at, raw, unit, buttons, moving}` | `src/probe.rs` |
| `status` | publish, also the last will | yes | holder, state, `axes`, `convention`, `sense_confirmed`, `full_scale`, `pacing`, `build`, `defaults` | `SRC/src/probe.rs:44` |
| `control` | subscribe | | `ping`, `poll`, `zero` | `src/probe.rs` |
| `config` | subscribe | retained by the writer | the settings overlay | `SRC/src/probe.rs:359` |

The puck uses its own session with client id `APK_SpaceNavigator_<host>_<eventN>` (`SRC/src/session.rs:10`). Consumers: the SpaceMouse window, the Scanalyzer relay and the NMOS bridge.

## Axis convention

Right-handed: +X right, +Y forward, +Z up; `pitch`, `roll`, `yaw` (`SRC/src/probe.rs:47`).

## Device input

A Linux evdev node with six axes (codes 0 to 5, `EV_REL` or `EV_ABS`) and a `BTN_MISC` button (`SRC/src/evdev.rs:42`). `EVIOCGRAB` when `transport.grab` is true.

## Environment

`APK_SPACENAVIGATOR_DEVICE`, `APK_INPUT_GID` (compose), `APK_SPACENAVIGATOR_NODE` (`SRC/src/settings.rs:172`), `APK_PLUGIN_CONFIG`.

## Configuration (`config.ini`, `[spacenavigator]`)

Device (`node`, `input_dir`), session (`client_id_prefix`, `take_over`, `eviction_connects` 3, `eviction_window_s` 20), axes (`full_scale` 350, `deadband` 4, `sensitivity`, `curve`, `invert`), pacing (`rate_hz` 20, `when` = `on_change`, `heartbeat_s` 2), and `grab`. A missing key stops the agent with its name (`SRC/src/settings.rs:222`).

## Command line

`apk-spacenavigator-bench find | version | confirm-sense [/dev/input/eventN]` (`SRC/src/bin/apk-spacenavigator-bench.rs:24`).

## Shared runner contracts

The binary is built on `apk-plugin-runner` (the `APK.plugin.SDK` repository). The runner keeps these contracts for this module. The file paths are those of the monorepo engine tree.

| Contract | Value | Kept by |
|---|---|---|
| Broker | `MQTT_HOST`, `MQTT_PORT`, `APK_MQTT_USERNAME`, `APK_MQTT_PASSWORD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:338`, `DISCOVERY.Engine/SRC/RUNNER/src/session.rs:27` |
| Config, retained | `APK.audio/System/Protocols/spacenavigator/config` (`config.ini` as JSON), `/status` = `online`, `/host` on a broker that the bench owns | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:181` |
| Last will, retained | `APK.audio/System/Protocols/spacenavigator/incoming/state` = `unavailable` | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:36` |
| Tick | `APK.audio/System/Protocols/spacenavigator/incoming/telemetry` with `uptime_s`, `pid`, `last_tick_age_s` | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:68` |
| API description, retained | `APK.audio/System/Protocols/spacenavigator/incoming/api`; `APK.audio/System/Protocols/spacenavigator/outgoing/api_get` asks for it again | `DISCOVERY.Engine/SRC/RUNNER/src/api.rs:5` |
| Self test | `APK.audio/System/Protocols/spacenavigator/outgoing/selftest` and `/outgoing/selftest_run`; the result comes back in `incoming/` | `DISCOVERY.Engine/SRC/RUNNER/src/wire.rs:337` |
| Config override | `APK_PLUGIN_CONFIG` = a `config.ini` file that replaces the compiled-in one | `DISCOVERY.Engine/SRC/RUNNER/src/group.rs:34` |
| Watchdog and stop | `APK_PLUGIN_STALL_SECS` (default 120), `APK_PLUGIN_DRAIN_SECS` (default 8), `APK_POD` | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:370` |
| Command line | no argument runs the agent; `--help` and `--version` print and exit | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:365` |
| Disable | `enabled = false`: the process idles and reports "disabled in config" | `DISCOVERY.Engine/SRC/RUNNER/src/lib.rs:434` |
| Loopback telemetry | `GET /status` and `GET /telemetry` on `127.0.0.1:8218`; `APK_TELEMETRY_PORT` moves it, `0` turns it off | `agent.toml` `[telemetry]`, `DISCOVERY.Engine/SRC/RUNNER/src/loopback.rs:53` |

*Part of APK.audio. MIT Licence.*
