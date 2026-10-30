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
cargo test -p apkaudio-spacenavigator     # 37 unit tests, no device, no broker
```

The runner's self test (`System/Protocols/spacenavigator/…/selftest`) runs `self_test::self_test` in the
live container.

## Not automated

- No CI workflow in this repo; tests run by hand.
- No image is published to a registry; every node builds `apk-plugins:local` itself.
- Axis sense on real hardware (`bench confirm-sense`) needs a person moving the puck.
- Pushing the submodule and bumping the root pointer is `.apk.scripts/deploy_all.py`, run by hand.
