# 🔍 Architecture audit — PLUGIN.SPACENAVIGATOR (2026-10-30)

Audited against the APK.audio multi-repo architecture standard: coupling, boundaries, duplication, contracts.
← [Audits](INDEX.md) · Improvements: [🛣Roadmap/IMPROVEMENTS.md](../%F0%9F%9B%A3Roadmap/IMPROVEMENTS.md)

## Bounded context
A 3Dconnexion six-axis puck read from a kernel evdev node and published (axes, buttons, status, telemetry) under `APK.audio/System/BareMetal/HID/SpaceNavigator`. Rust 2024, ~3.2 k lines, two bins (agent, bench tool) and a `build.rs` source digest (all files read).

## Context map
| Talks to | How (topic / endpoint / file / import) | Relationship |
|---|---|---|
| APK.plugin.SDK (`apk-plugin-runner`, `apkaudio-contracts`) | Cargo git dep, `tag = "sdk-v0.5"` ([SRC/Cargo.toml](../../SRC/Cargo.toml)) | Conformist to the SDK (Shared Kernel for topic grammar, self-test, presence, broker auth/backoff) |
| DISCOVERY.Engine | compose `extends: ../../../DISCOVERY.Engine/Docker/plugin-base.yml`; the engine's compose `include:`s this file (`x-apk-plugin: true`) | Customer–Supplier (engine supplies the base service) — by sibling file path, not via the SDK's published `docker/plugin-base.yml` |
| DATABASE.volume.Log-STORAGE | named volume `apk-audio-logs` bound to `Documentation/LOGS`, declared identically here | Shared mutable state (by design: one log volume per node) |
| NODE.BareMetal supervisor / `GET /plugins` | retained `…/incoming/api` written by the runner | Published Language |
| DockTor | container labels `audio.apk.purpose*`, `audio.apk.endpoint.*` | Published Language (labels read by `docker inspect`) |
| POD.THIN/OS SpaceMouse window | reads the retained status, incl. `defaults` (declared once, in `SRC/config.ini`) | Published Language |
| Host input device | `devices:` by-id path → `/dev/input/event0`, `group_add` input GID | Conformist to the kernel evdev ABI |

## Scorecard
| Category | Score (0–3) | Finding |
|---|---|---|
| Coupling & Cohesion | 3 | No file read across repos; the defaults travel on the bus. Compose `extends` is the documented house pattern. |
| Boundary Integrity | 3 | evdev ioctls and `libc` only in `evdev.rs` / `lock.rs`; sessions from the runner's `Session`. |
| Duplication Control | 2 | Defaults declared once here and published; until the OS window adopts `status.defaults` (handoff) its inline copy still exists. |
| Testing & Contracts | 3 | 38 tests incl. the status carrying `defaults`; no silently-skipping cross-repo test left; SDK CI pinned. |
| Change management | 2 | SDK and CI pinned by tag; `build.source_sha` on the status; crate `0.1.0`, release tags are the owner's. |
Score key: 3 meets the standard · 2 minor gaps · 1 significant gaps · 0 absent / violated.

## Findings
1. GOOD — the device is confirmed by what it declares (six axes, BTN_MISC), not a vendor list, and identified by its by-id path rather than `eventN` ([Docker/docker-compose.yml](../../Docker/docker-compose.yml) `devices:` comment; [SRC/src/evdev.rs](../../SRC/src/evdev.rs)).
2. GOOD — `build.rs` digests the crate's own sources into `build.source_sha` ([SRC/build.rs](../../SRC/build.rs)), so a running agent says which code it is.
3. Open on the OS side only: the SpaceMouse window still declares its own field defaults until it seeds them from the retained `status.defaults` (handoff filed to POD.THIN/OS).

Delivered items are recorded in [🌍Publishing/DELIVERY.md](../%F0%9F%8C%8DPublishing/DELIVERY.md).
