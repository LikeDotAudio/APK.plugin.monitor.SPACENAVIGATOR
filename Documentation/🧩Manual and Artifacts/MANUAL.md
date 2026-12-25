# PLUGIN.SPACENAVIGATOR operator manual

← [Manual and Artifacts](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

This manual is in ASD-STE100 Simplified Technical English.

## Purpose

This plugin puts a six-axis puck on the bus. Six axes and two buttons go to every subscriber.

## Before you start

- The broker must run on the node.
- Connect the puck before you start the container. A `devices:` entry for an absent puck stops the container.
- Set `APK_SPACENAVIGATOR_DEVICE` to the event node of the puck.
- Set `APK_INPUT_GID` to the group number of `input`.

## Start the plugin

1. Open a terminal in the APK.audio monorepo.
2. Start the container:

```sh
COMPOSE_PROFILES=puck docker compose -f 'PODS/POD.THICK/PLUGINS/PLUGIN.SPACENAVIGATOR/Docker/docker-compose.yml' up -d --build
```

3. Move the puck and subscribe to `APK.audio/System/BareMetal/HID/SpaceNavigator/+/telemetry`.

## Screen description

The SpaceMouse window of the desktop reads these topics and changes the settings. This plugin has no panel of its own.

![Axis frame and convention in the source](../%F0%9F%93%B8Shots/axes.png)

The picture shows the output of `sed` on `probe.rs`. `SENSE_CONFIRMED` is `false`: nobody has yet proved the directions by hand.

## Confirm the direction of each axis

1. Run this script:

```sh
bash 'PODS/POD.THICK/PLUGINS/PLUGIN.SPACENAVIGATOR/Docker/confirm-sense.sh'
```

2. Obey each of the six prompts. Push, hold one second, then release.
3. Read the result for each axis: `agrees`, `INVERTED`, `WRONG AXIS` or `NOT OBSERVED`.
4. For `INVERTED`, set `invert` to `true` for that axis in the retained `config`.

## Tune the puck

1. Open the SpaceMouse window.
2. Change dead band, sensitivity or curve. The window publishes the retained `config`.

## Troubleshooting

| Problem | Cause | Action |
|---|---|---|
| The container does not start | The event node is absent | Connect the puck and check the path |
| `status` shows another holder | A second probe runs | Stop one of them |
| All six prompts show `NOT OBSERVED` | A reader holds the node | Use `confirm-sense.sh`, which releases the grab |
| The values do not move | The puck is unplugged | Connect it; the plugin looks again every 2 seconds |

## Limits

- One probe reads one puck.
- The settings keys `reports`, `device`, `consumers` and `diag` are not acted on.

*Part of APK.audio. MIT Licence.*
