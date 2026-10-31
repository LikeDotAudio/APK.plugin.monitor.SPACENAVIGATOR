# Principles — PLUGIN.SPACENAVIGATOR

What this puck agent keeps, each with the code that keeps it. Ecosystem rules are the root's —
[Doctrine](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Doctrine/readme.Doctrine.md) and [Bare Metal](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Bare%20Metal/readme.Bare%20Metal.md);
this page cites them, it does not restate them.

| Principle | Kept by |
|---|---|
| **Identity is what the kernel declares.** The puck is the first evdev node with six axes (EV_REL or EV_ABS codes 0..5) and a BTN_MISC button; no vendor/product table. | `SRC/src/evdev.rs:138-142` (`Capabilities`), `evdev::find` (`:305`) |
| **Every tunable is read, none repeated.** A key missing from `config.ini` stops the agent by name. | `settings::Tunables::load` (`SRC/src/settings.rs:202`), test `a_missing_key_stops_the_agent_by_name` |
| **This plugin owns the defaults.** `config.ini` declares them once; the retained status carries them as `defaults` and the SpaceMouse window seeds from that leaf. | `Probe::status_payload` (`SRC/src/probe.rs`, `defaults`); tests `the_status_carries_the_convention_…`, `the_defaults_cover_every_pacing_field` |
| **The second claimant stands down** ([Doctrine](../../../../../../Documentation/%F0%9F%8F%9BPhilosophy/Doctrine/readme.The%20second%20claimant%20stands%20down%20and%20verifies.md)). A per-node `flock` before the broker, then the retained status's `client_id` checked before publishing. | `lock::take` (`SRC/src/lock.rs:91`), `session::subject_holder` (`SRC/src/session.rs:214`), `session::run` (`:451-473`) |
| **A client id unique per connection and stable across restarts** (`APK_SpaceNavigator_<host>_<eventN>`), so the Will stays attached and two probes never evict each other. | `Probe::derive_client_id` (`SRC/src/probe.rs:221`) |
| **Dead is said even when killed.** The Last Will is the status document itself, retained. | `session::run` `set_last_will` (`SRC/src/session.rs:480`), self-test `will_carries_the_status` (`SRC/src/self_test.rs:65`) |
| **A frame is whole or not at all.** The node is drained to exhaustion each wake-up. | `session::run` loop (`SRC/src/session.rs:502-517`) |
| **Not zero heartbeat.** Pacing restates on `heartbeat_s` even with no motion. | `Probe::due_heartbeat` (`SRC/src/probe.rs:434`) |
| **Say a steady state once.** No puck and refusals log once per kind, then retry quietly. | `session::run` `said(...)`, `lib::run_agent` (`SRC/src/lib.rs:63`) |
| **The binary signs its source.** `build.rs` digests `Cargo.toml`, `build.rs`, `config.ini`, `src/` into `build.source_sha`. | `SRC/build.rs:20-40`, `probe::build_stamp` (`SRC/src/probe.rs:84`) |
| **What it cannot act on, it says so.** `reports`, `device`, `consumers`, `diag` are named as unhonoured, once. | `settings::UNHONOURED` (`SRC/src/settings.rs:37`), `probe.rs:351` |

## Where the code bends a rule

- The compose default device path names a vendor (`usb-3Dconnexion_SpaceNavigator-event-if00`,
  `Docker/docker-compose.yml`). It is only the mount source; the agent still confirms the node by its
  declared capabilities, and `APK_SPACENAVIGATOR_DEVICE` replaces it.
- `sense_confirmed` is a compile-time `false` (`SRC/src/probe.rs:44`); `bench confirm-sense` reports but
  never sets it, so the axis convention is declared, not measured.

## Kept by design (audit 2026-10-30)

* **Compose `extends` DISCOVERY.Engine's `plugin-base.yml`; the image builds the engine `[patch]`.**
  One plugin image and base service per node (`.apk.scripts/plugin_standalone.py` docstring).
* **Its own broker session, with its own Will and its own client id.** The puck's subject carries a
  retained status whose Last Will is the same document and names the connection that wrote it;
  that session is opened with the runner's `Session` (`with_client_id`, `last_will`), so only the
  addressed id and the Will are this plugin's.
