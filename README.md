# APK:plugin:SPACENAVIGATOR

A 3Dconnexion SpaceNavigator's six axes and two buttons on the bus, one container.

| | |
|---|---|
| **Recipe** | `Docker/docker-compose.yml` — no Dockerfile: it runs a script from the shared `plugins-python` image built by `APK:plugins:Build` |
| **Source** | `SRC/` (this repository — https://github.com/LikeDotAudio/APK.plugin.monitor.SPACENAVIGATOR.git) — script `SRC/spacenavigator_probe.py`; the plugin image copies `SRC/` in |
| **Profile** | `puck` |
| **Talks to** | the broker; `/dev/input/by-id/…` (`APK_SPACENAVIGATOR_DEVICE`, `APK_INPUT_GID`) |

Was the `spacenavigator` roster entry (off by default) and the device line in `APK:BareMetal/Docker/docker-compose.hardware.yml`. Runs on `apk-plugins-python:local`. Moved into its own container by PLAN-3316.01 (steps 7 and 8).

---

*© 2026 — Written & Maintained by Anthony P. Kuzub. MIT Licence.*
