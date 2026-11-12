#!/usr/bin/env bash
# Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
# MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
#
# confirm-sense.sh — the six-prompt axis-sense form (ROAD-3677), run against the
# live probe's container with the probe's EVIOCGRAB released for the form's length.
#
#     bash 'PODS/POD.THICK/PLUGINS/PLUGIN.SPACENAVIGATOR/Docker/confirm-sense.sh'
#
# WHY THE GRAB: when the retained config says transport.grab = true the probe
# holds the node exclusively and no other reader gets one event, so the form
# would print six NOT OBSERVED with a hand on the puck (it now refuses instead).
# This publishes the same retained config with grab false, waits for the status
# to say grabbed false, runs the form (which grabs the node itself, so the
# desktop does not fly while you push), and puts the original config back —
# byte for byte — on any exit, Ctrl+C included.
#
# Touches nothing else: no axis setting, no sense_confirmed (that flag is a
# deliberate edit by the person who watched the run — SRC/src/probe.rs).
set -euo pipefail

BROKER=${APK_BROKER_HOST:-127.0.0.1}
PORT=${APK_BROKER_PORT:-1883}
CONTAINER=${APK_SPACENAVIGATOR_CONTAINER:-Plugin-SPACENAVIGATOR}
# compose shares the host's UTS namespace (uts: host), so the subject is this machine's name
HOST=${APK_SPACENAVIGATOR_HOST:-$(cat /proc/sys/kernel/hostname)}
BASE="APK.audio/System/BareMetal/HID/SpaceNavigator/$HOST"

for tool in mosquitto_sub mosquitto_pub jq docker; do
    command -v "$tool" >/dev/null || { echo "❌ needs $tool on PATH"; exit 2; }
done
docker inspect -f '{{.State.Running}}' "$CONTAINER" 2>/dev/null | grep -q true \
    || { echo "❌ $CONTAINER is not running (COMPOSE_PROFILES=puck … up -d)"; exit 2; }

grabbed() {
    mosquitto_sub -h "$BROKER" -p "$PORT" -t "$BASE/status" -C 1 -W 3 2>/dev/null | jq -r '.transport.grabbed // false'
}

original=$(mosquitto_sub -h "$BROKER" -p "$PORT" -t "$BASE/config" -C 1 -W 3 2>/dev/null || true)
released=0
restore() {
    if [ "$released" = 1 ]; then
        mosquitto_pub -h "$BROKER" -p "$PORT" -r -q 1 -t "$BASE/config" -m "$original"
        for _ in 1 2 3 4 5 6 7 8 9 10; do
            [ "$(grabbed)" = true ] && break
            sleep 0.5
        done
        echo "↩️  retained config put back (transport.grab = true); probe grabbed: $(grabbed)"
    fi
}
trap restore EXIT

if [ -n "$original" ] && [ "$(jq -r '.settings.transport.grab // false' <<<"$original")" = true ]; then
    jq -c --arg at "$(date -u +%Y-%m-%dT%H:%M:%S.000Z)" \
        '.settings.transport.grab = false | .by = "confirm-sense.sh" | .at = $at' <<<"$original" |
        mosquitto_pub -h "$BROKER" -p "$PORT" -r -q 1 -t "$BASE/config" -s
    released=1
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        [ "$(grabbed)" = false ] && break
        sleep 0.5
    done
    echo "🔓 probe's grab released for the form (status grabbed: $(grabbed))"
fi

# -t only when there is a terminal: the form reads the node, never stdin.
tty=(); [ -t 1 ] && tty=(-t)
docker exec "${tty[@]}" "$CONTAINER" apk-spacenavigator-bench confirm-sense
