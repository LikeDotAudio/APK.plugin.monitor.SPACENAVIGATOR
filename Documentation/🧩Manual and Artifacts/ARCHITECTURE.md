# Architecture — PLUGIN.SPACENAVIGATOR

## Use it

- Start: `COMPOSE_PROFILES=puck docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.SPACENAVIGATOR/Docker/docker-compose.yml' up -d --build`,
  or with the other plugins through `PODS/POD.THICK/DISCOVERY.Engine/Docker/docker-compose.yml` (it `include:`s this file).
  Only a node whose roles name `puck` starts it.
- Read: `APK.audio/System/BareMetal/HID/SpaceNavigator/<host>/telemetry` (six axes + buttons, paced) and
  `…/status` (retained; also the Will).
- Drive: publish `ping`, `poll` or `zero` to `…/control`; publish settings retained to `…/config` (the
  SpaceMouse window does this).
- Bench, no broker: `cargo run -p apkaudio-spacenavigator --bin apk-spacenavigator-bench -- find|version|confirm-sense`
  from `PODS/POD.THICK/DISCOVERY.Engine/SRC`. Against the live probe: `Docker/confirm-sense.sh` releases
  the probe's grab for the form and restores the retained config (README, *Confirming the sense by hand*).

## Inside

```
apk-spacenavigator (SRC/src/bin/apk-spacenavigator.rs)
  apk_plugin_runner::main!(token="spacenavigator", run=[run_agent])
    │   runner: config.ini on System/Protocols/spacenavigator/…, incoming/api, self test, watchdog
    ▼
lib::run_agent ── Tunables::load (config.ini, APK_PLUGIN_CONFIG) ── loop session::run, wait reconnect_ms
    ▼
session::run
  open_puck ── evdev::find (first node declaring 6 axes + BTN_MISC) ── optional EVIOCGRAB
  claim     ── lock::take: flock on a file named for the node (before any broker)
  subject_holder ── read retained status; refuse if another client_id holds it
  connect with Last Will = status document (retained)
  loop: tick() → node.wait → node.drain → Probe::fold → Probe::due… → publish telemetry
        control topic → ping/poll/zero; config topic → settings::merge overlay
```

| File | Owns |
|---|---|
| `SRC/src/evdev.rs` | ioctls, `input_event` decode, capability test, `find` |
| `SRC/src/lock.rs` | per-node `flock` claim and naming the holder |
| `SRC/src/settings.rs` | `config.ini` → `Tunables`; axis shaping (deadband, full scale, curve); overlay merge |
| `SRC/src/probe.rs` | topics, payloads (telemetry, status, Will), client id, pacing, eviction count, control words |
| `SRC/src/session.rs` | one MQTT session per plugged-in puck; the publish loop |
| `SRC/src/self_test.rs` | `Depth::Own` checks: config section, record decode, Will shape |
| `SRC/src/bench.rs` | `find`, `version`, `confirm-sense` |
| `SRC/build.rs` | `APK_SOURCE_SHA` digest |
| `SRC/config.ini` | every tunable, `[spacenavigator]` section |

Ending a session: unplug → `device went away` → retry; refusal → retry at `reconnect_ms`; eviction (three
CONNACKs in twenty seconds) or a config that does not load → `run_agent` returns and the container exits
non-zero for `restart: on-failure`.

The puck presents no panel file: the SpaceMouse window in `PODS/POD.THIN/OS/SpaceMouse` reads the topics.
