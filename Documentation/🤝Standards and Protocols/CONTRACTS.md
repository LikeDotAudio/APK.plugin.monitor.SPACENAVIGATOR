# PLUGIN.SPACENAVIGATOR contracts

← [Standards and Protocols](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

Every contract that this code keeps. The paths are under `SRC/`.

## MQTT topics (under `APK.audio/System/BareMetal/HID/SpaceNavigator/<host>/`)

| Topic | Direction | Retained | Payload | Kept by |
|---|---|---|---|---|
| `telemetry` | publish | no | `{probe, host, at, raw, unit, buttons, moving}` | `src/probe.rs` |
| `status` | publish, also the last will | yes | holder, state, `axes`, `convention`, `sense_confirmed`, `full_scale`, `pacing`, `build`, `defaults` | `SRC/src/probe.rs:544` |
| `control` | subscribe | | `ping`, `poll`, `zero` | `src/probe.rs` |
| `config` | subscribe | retained by the writer | the settings overlay | `SRC/src/probe.rs:343` |

The puck uses its own session with client id `APK_SpaceNavigator_<host>_<eventN>` (`SRC/src/probe.rs:235`). Consumers: the SpaceMouse window, the Scanalyzer relay and the NMOS bridge.

## Axis convention

Right-handed: +X right, +Y forward, +Z up; `pitch`, `roll`, `yaw` (`SRC/src/probe.rs:47`).

## Device input

A Linux evdev node with six axes (codes 0 to 5, `EV_REL` or `EV_ABS`) and a `BTN_MISC` button (`SRC/src/evdev.rs:42`). `EVIOCGRAB` when `transport.grab` is true.

## Environment

`APK_SPACENAVIGATOR_DEVICE`, `APK_INPUT_GID` (compose), `APK_SPACENAVIGATOR_NODE` (`SRC/src/settings.rs:172`), `APK_PLUGIN_CONFIG`.

## Configuration (`config.ini`, `[spacenavigator]`)

Device (`node`, `input_dir`), session (`client_id_prefix`, `take_over`, `eviction_connects` 3, `eviction_window_s` 20), axes (`full_scale` 350, `deadband` 4, `sensitivity`, `curve`, `invert`), pacing (`rate_hz` 20, `when` = `on_change`, `heartbeat_s` 2), and `grab`. A missing key stops the agent with its name (`SRC/src/settings.rs:89`).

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

## Payload details

| Item | Contract | Kept by |
|---|---|---|
| Subject | `target` `HID`, `branch` `SpaceNavigator` (split on `/`), then the host name | `SRC/src/probe.rs:119`, `SRC/config.ini:45` |
| `telemetry.raw`, `.unit` | keys `x`, `y`, `z`, `pitch`, `roll`, `yaw`; unit is shaped, four decimals, clamped to -1..1 | `SRC/src/probe.rs:520`, `SRC/src/settings.rs:302` |
| `telemetry.buttons` | `{left, right}` | `SRC/src/probe.rs:528` |
| `status` fields | `probe`, `host`, `state` (`online`, `offline`), `at`, `client_id`, `device` (`name`, `model`, `vendor`, `product`), `node`, `axes`, `frame`, `convention`, `sense_confirmed` (false), `full_scale`, `pacing`, `rate_hz`, `transport` (`grab`, `grabbed`), `settings_from`, `tuning_as_of`, `tuning_frozen`, `config_topic`, `defaults`, `build` | `SRC/src/probe.rs:564` |
| Last will | the status with `state` `offline`, `connected_at`, `tuning_frozen` true, no `at` | `SRC/src/probe.rs:610` |
| `build` | `source_sha` (12 hex digits of the source), `running_from`, `image_rev` (`APK_IMAGE_REV`), `image_built` (`APK_IMAGE_BUILT`) | `SRC/src/probe.rs:84`, `SRC/build.rs:40` |
| `config` payload | `{settings, by, at}` or the bare settings object; empty restores the defaults; merged over the defaults | `SRC/src/probe.rs:343` |
| Overlay groups | `axes`, `pacing` (`rate_hz`, `when` = `on_change` or `every_beat`, `heartbeat_s`, `zero_frame`, `zero_after_ms`), `buttons.repeat_ms`, `bus` (`telemetry_qos`, `status_qos`, `retain_status`), `transport` (`mode`, `grab`, `drain_to_exhaustion`), `device` (`reconnect`, `reconnect_ms` only). `reports`, `consumers`, `diag` are not applied | `SRC/src/settings.rs:39`, `:145` |
| Axis settings | `enabled`, `invert`, `full_scale`, `deadband`, `sensitivity`, `curve` (`linear`, `squared`, `cubed`, `gamma`), `gamma`, `smoothing`, `clamp`, `role` | `SRC/src/settings.rs:129`, `:302` |
| `control` payload | `ping` (status), `poll` or `zero` (a frame); a bare word or `{"command": ...}` | `SRC/src/session.rs:415`, `SRC/src/probe.rs:622` |
| QoS | telemetry 0, status 1 (config keys); subscriptions 0; holder question 1 | `SRC/src/session.rs:383` |

A second reader of one node is refused by a lock file `apk-spacenavigator-<node>.lock` with the PID, in the first writable directory of `lock_dirs` (`SRC/src/lock.rs:55`). A retained `status` from another online `client_id` also refuses the probe unless `take_over` (`SRC/src/session.rs:218`, `:474`). `eviction_connects` connections in `eviction_window_s` end the session (`SRC/src/session.rs:359`).

The remaining `config.ini` keys are `raise`, `node`, `input_dir`, `read_events`, `synthetic`, `reconnect`, `reconnect_ms`, `target`, `branch`, `host`, `client_id`, `subject_wait_ms`, `lock_dirs`, `keepalive_s`, `confirm_threshold`, `confirm_timeout_s`, `confirm_settle_ms` (`SRC/config.ini`).

## Host script

`Docker/confirm-sense.sh` reads `APK_BROKER_HOST` (127.0.0.1), `APK_BROKER_PORT` (1883), `APK_SPACENAVIGATOR_CONTAINER` (`Plugin-SPACENAVIGATOR`) and `APK_SPACENAVIGATOR_HOST`; it sets the retained `config` to release the grab, then puts it back (`Docker/confirm-sense.sh:22`).

## Exported API

Crate `apkaudio_spacenavigator`: modules `bench`, `evdev`, `lock`, `probe`, `self_test`, `session`, `settings`; `run_agent`, `CONFIG_INI`.

## Container and build

| Item | Contract | Kept by |
|---|---|---|
| Compose | project `apk-audio`, service `spacenavigator`, container `Plugin-SPACENAVIGATOR`, profile `puck`, extends `plugin-bridge` | `Docker/docker-compose.yml` |
| From `plugin-bridge` | bridge network with `host.docker.internal`, `MQTT_HOST` from `APK_PLUGIN_BRIDGE_MQTT_HOST` (default `broker`), all capabilities dropped, read-only root, shared log and MAC cache volumes, healthcheck `apk-plugin-health` | `DISCOVERY.Engine/Docker/plugin-base.yml` |
| Other | `uts: host`; `restart: on-failure`; device `${APK_SPACENAVIGATOR_DEVICE}` (default the by-id path) mapped to `/dev/input/event0`; group `APK_INPUT_GID` (default 995) | `Docker/docker-compose.yml` |
| CI | reusable workflow `APK.plugin.SDK/.github/workflows/plugin-ci.yml@sdk-v2.5` | `.github/workflows/ci.yml` |

## Self-test checks

Names in the report, kept by `SRC/src/self_test.rs`: `landing_spots_build`, `config_section_still_names_this_module`, `every_tunable_is_declared`, `an_input_event_round_trips`, `the_will_is_the_status_document`. The exported entry is `self_test_json(depth_word)`.

## Log lines and problem records (shared runner)

| Topic | Retained | Content | Kept by (engine tree) |
|---|---|---|---|
| `APK.audio/System/Log/spacenavigator/{level}` | no | contract `LogLine` | `DISCOVERY.Engine/SRC/RUNNER/src/report.rs:5`, `:273` |
| `APK.audio/System/Problems/spacenavigator/{key}` | yes, cleared when the fault ends | contract `ProblemRecord` | `DISCOVERY.Engine/SRC/RUNNER/src/report.rs:177`, `:185` |

## Audit coverage

Line-by-line contract audit. Blank lines, punctuation-only lines, comment lines, Rust `use` lines and `#[cfg(test)]` modules were filtered out before reading; their contents are not audited.

Read: `Docker/docker-compose.yml`, `.github/workflows/ci.yml`, `Docker/confirm-sense.sh`, `SRC/Cargo.toml`, `agent.toml`, `build.rs`, `config.ini`, `SRC/src/bin/*.rs`, `bench.rs`, `evdev.rs`, `lib.rs`, `lock.rs`, `probe.rs`, `self_test.rs`, `session.rs`, `settings.rs`.

Not read: `SRC/src/probe/tests.rs` (tests), `README.md` and other `Documentation/` pages, lock files, pictures, `.gitignore`.

The runner line references under `DISCOVERY.Engine/SRC/RUNNER/` belong to another repository. Only those lines and their neighbours were checked, not that whole source.

*Part of APK.audio. MIT Licence.*
