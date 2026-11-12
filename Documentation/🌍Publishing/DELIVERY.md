# Delivery — PLUGIN.SPACENAVIGATOR

| | |
|---|---|
| **Source** | this repo, https://github.com/LikeDotAudio/APK.plugin.monitor.SPACENAVIGATOR.git, a submodule of APK.audio at `PODS/POD.THICK/PLUGINS/PLUGIN.SPACENAVIGATOR` |
| **Built by** | `PODS/POD.THICK/DISCOVERY.Engine/Docker/Dockerfile`: the crate is a member of the `DISCOVERY.Engine/SRC` workspace (`Cargo.toml` members list), the Dockerfile `COPY`s all of `PODS/POD.THICK/PLUGINS` and runs `cargo build --release --locked --bins`; the binaries land in `/usr/local/bin` of the shared image `apk-plugins:local` |
| **Container** | `Plugin-SPACENAVIGATOR`, service `spacenavigator` in `Docker/docker-compose.yml`, `extends: plugin-bridge` from `DISCOVERY.Engine/Docker/plugin-base.yml`; profile `puck`; `restart: on-failure`; one evdev node mapped in |
| **Started by** | DockTor bringing up project `apk-audio` with `--profile` per node role, or the compose command in the README |
| **Lands** | on the node with the puck plugged in; its output is MQTT topics on the pod broker. No port, no web page, no live URL |

## Test

```bash
cd PODS/POD.THICK/DISCOVERY.Engine/SRC
cargo test -p apkaudio-spacenavigator     # 38 unit tests, no device, no broker
```

The runner's self test (`System/Protocols/spacenavigator/…/selftest`) runs `self_test::self_test` in the
live container.

## Not automated

- This repo's CI runs the SDK's `plugin-ci.yml@sdk-v0.9`; the monorepo runs nothing here.
- No image is published to a registry; every node builds `apk-plugins:local` itself.
- Axis sense on real hardware (`bench confirm-sense`) needs a person moving the puck.
- Pushing the submodule and bumping the root pointer is `.apk.scripts/deploy_all.py`, run by hand.

## Delivered from the 2026-10-30 audit

Part of the plugin image (`apk-plugins:local`) as `Plugin-SPACENAVIGATOR`; the OS SpaceMouse window is its UI. Live after the next `up-stack.sh` of the plugins (needs owner).

- **One owner of the pacing defaults** — the retained status document now carries `defaults`, the whole declared settings document from `SRC/config.ini` (`Probe::status_payload`, tested; under 8 KiB with the Will). The cross-repo test `the_defaults_are_the_windows` that read `POD.THIN/OS/.../space-mouse-settings.js` is deleted; `the_defaults_cover_every_pacing_field` holds the shape here. The window side (seed its fields from `status.defaults`, drop its own copy) is a handoff to the OS owner.
- **`libc` back in the device modules** — `session::hostname` reads `/proc/sys/kernel/hostname` (what `gethostname(2)` returns); `libc` is used only by `evdev.rs` / `lock.rs`.
- **SDK bus session** — both sessions come from `apk_plugin_runner::session::Session`: the subject query with the runner's unique id, the puck session with `with_client_id` (its id is addressed by the retained status) and `last_will`. The pump keeps `broker_backoff::step` because it must see the error to stop. Standalone needs the next SDK tag (needs owner).
- **CI pinned** — `plugin-ci.yml@sdk-v0.5`. Release tags: needs owner.
- **Shared volumes included** — compose includes `plugin-volumes.yml`; `docker compose config` byte-identical.
- **Compose `extends` plugin-base.yml** — Kept by design (PRINCIPLES.md).

Tested: `cd PODS/POD.THICK/DISCOVERY.Engine/SRC && cargo test -p apkaudio-spacenavigator` — 38 passed, no warnings.
- **SDK tag `sdk-v0.7`** (02098f4 → ac26fbd) — `SRC/Cargo.toml` (runner and contracts) and `.github/workflows/ci.yml` (`plugin-ci.yml@sdk-v0.7`). v0.7 carries the runner's `session`, `unkept` and `docker/plugin-volumes.yml`, so the standalone build the items above waited on now works. Verified 2026-10-31: `git archive HEAD`, extracted alone, `cd SRC && cargo test` 38 passed.
- **SDK `sdk-v0.9`** (PLAN-3432.01) — `SRC/Cargo.toml` takes the SDK at `tag = "sdk-v0.9"`; `.github/workflows/ci.yml` calls `plugin-ci.yml@sdk-v0.9`. Verified 2026-10-31: the tree alone (`git archive`, no `.cargo` patch) against GitHub, `cargo test --workspace --locked` in `SRC` — 38 pass; one `apkaudio-contracts` in the lock.

## Delivered 2026-11-11 – 2026-11-12

From this repository's own commits (the commit message is the record):

- ROAD-3677: confirm-sense refuses when the node is grabbed; Docker/confirm-sense.sh releases the probe's grab for the form and restores the retained config (`2dcf87c`)
- pin sdk-v2.4 (ROAD-3731: contracts 2.4.0 published) (`f328918`)
- ROAD-3731: error/warn prints go through apk_plugin_runner::elog! (2 lines) so they reach System/Log/<token>/<level> (`6e976d8`)
- probe.rs: inline tests moved to probe/tests.rs (ROAD-3758) (`ccafd0d`)

## Releases
- **Released `2.0.0`, tag `v2.0.0`** (2026-11-01, ROAD-3452, the owner's V2) — on `sdk-v2.0` (contracts 2.0.0); every manifest says 2.0.0; GitHub release `v2.0.0`.
