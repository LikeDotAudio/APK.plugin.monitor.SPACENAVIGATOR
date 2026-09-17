#!/usr/bin/env python3
# Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
# MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
"""🕹️ The one mode whose whole job is to measure, finally measured.

Owns `--confirm-sense` on `spacenavigator_probe.py` -- the declared exit from
`sense_confirmed: false`, the close condition of PLAN-368.01, and the thing
PLAN-430.01, PLAN-431.01 and PLAN-500.01 all defer to. Until this file existed,
NOTHING in `check.sh`'s 135 lanes ran it.

WHY THAT MATTERED, in the concrete. Its event filter read `etype == EV_ABS`.
This bench's SpaceNavigator reports `EV=20017` in `/proc/bus/input/devices` --
SYN, KEY, REL, MSC, LED, and NO EV_ABS bit -- with all six axes on `REL=3f`.
The input core drops an event whose type the device never registered, so no
hand on this puck could ever have moved a number in that loop. Six
`NOT OBSERVED` was the instrument, not the bench. It survived a day and four
plans because `hid-declaration` asserts the DECLARATION of which way is push
and never ran the mode that CONFIRMS it. PLAN-368.01, PLAN-546.01.

HOW IT IS MEASURED WITHOUT A HAND. A `uinput` virtual puck that declares what
the real one declares -- six `EV_REL` axes, two buttons, and deliberately no
`EV_ABS` bit -- is driven through the six prompts as a subprocess. That absent
ABS bit is the load-bearing property: a fixture declaring both event types
passes under the broken filter and tests nothing.

BOTH DIRECTIONS, AND THE SECOND IS THE HALF THAT MATTERS. A fixture proving
only the good path passes just as well with the filter deleted the other way.
So the same puck and the same answers are driven a second time with the filter
narrowed back to `EV_ABS` alone, and that run is REQUIRED to go red.

IT DOES NOT CONFIRM THIS BENCH'S SENSES, and must never be made to. A virtual
device answers the prompts with whatever it was told to answer. This proves the
instrument can read a puck; `sense_confirmed` still needs a hand on a 046d:c626
and is still moved only by the person who watched that run -- BLOCKED-PLAN-368.01.

NEEDS NO ROOT AND NO UDEV RULE where `/dev/uinput` is `crw-rw-rw-`. Where the
node is absent -- a container without it -- this SKIPS LOUDLY and says why: a
silent skip is how a gate that proves nothing reads green.

    python3 "APK:PODS/APK:BareMetal/SRC/Monitor Probes/SpaceNavigator/check-confirm-sense.py"
"""

import ast
import json
import fcntl
import glob
import os
import re
import struct
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
PROBE = os.path.join(HERE, "spacenavigator_probe.py")

UINPUT = "/dev/uinput"

# linux/input-event-codes.h, and the same four names the probe uses.
EV_SYN, EV_KEY, EV_REL, EV_ABS = 0x00, 0x01, 0x02, 0x03
SYN_REPORT = 0x00
BTN_0 = 0x100

# The real puck: 3Dconnexion SpaceNavigator, bus 0003 (USB).
BUS_USB, VENDOR_3DCONNEXION, PRODUCT_SPACENAVIGATOR = 0x03, 0x046D, 0xC626
DEVICE_NAME = b"APK.audio virtual SpaceNavigator (check-confirm-sense)"

# `struct input_event` — the probe's own EVENT_FORMAT, restated here because
# importing the probe to read it would need paho-mqtt before the first line of
# this file could run.
EVENT_FORMAT = "llHHi"

# Comfortably over the probe's CONFIRM_THRESHOLD of 60, and well inside its
# FULL_SCALE of 350: a deliberate push, not a knocked desk.
PUSH_COUNTS = 200

# The probe prints its prompt, THEN drains whatever is already queued so the
# previous axis's release cannot answer this one. Answering the instant the
# prompt appears would put the burst into that drain.
SETTLE_S = 0.25

# The good run ends each prompt on the gesture (over the bar, then half a
# second of stillness), so six answered prompts take about seven seconds. A run
# that observes nothing waits out CONFIRM_TIMEOUT_S six times instead, and this
# ceiling turns that into a failure rather than a two-minute lane.
GOOD_RUN_TIMEOUT_S = 60.0

# The mutated run is MEANT to observe nothing, so its per-prompt timeout is
# shortened at the driver rather than waited out.
MUTANT_TIMEOUT_S = 1.5
MUTANT_RUN_TIMEOUT_S = 60.0

PROMPT = re.compile(r"^\s*\[(\d)/6\]")
# The RESULT line, not the header line the probe prints before the first
# prompt ("...is recorded as not observed"), which would abort every run.
NOT_OBSERVED = re.compile(r"\u23ed\ufe0f\s*not observed")

failures = []
checked = []


def check(label, condition, detail=""):
    checked.append(label)
    if condition:
        print(f"  ok    {label}")
    else:
        print(f"  FAIL  {label}{(' — ' + detail) if detail else ''}")
        failures.append(label)


# ------------------------------------------------------------ the virtual puck
#
# The legacy `uinput_user_dev` write, not `UI_DEV_SETUP`: the ioctl form wants a
# kernel newer than the write form does, and this buys nothing in return.


def _ioc(direction, nr, size):
    """`_IOC` out of asm-generic/ioctl.h, for the 'U' (uinput) magic."""
    return (direction << 30) | (size << 16) | (ord("U") << 8) | nr


UI_DEV_CREATE = _ioc(0, 1, 0)
UI_DEV_DESTROY = _ioc(0, 2, 0)
UI_SET_EVBIT = _ioc(1, 100, 4)
UI_SET_KEYBIT = _ioc(1, 101, 4)
UI_SET_RELBIT = _ioc(1, 102, 4)


def _ui_get_sysname(length):
    return _ioc(2, 44, length)


class VirtualPuck:
    """Six `EV_REL` axes, two buttons, and NO `EV_ABS` bit.

    The absent ABS bit is not an omission — it is the whole fixture. It is what
    the device on this bench declares, and it is what made the pre-2026-09-06
    filter structurally incapable of observing a hand.
    """

    def __init__(self):
        self.fd = None
        self.node = None
        self.sysname = None

    def __enter__(self):
        self.fd = os.open(UINPUT, os.O_WRONLY | os.O_NONBLOCK)
        for bit in (EV_SYN, EV_KEY, EV_REL):
            fcntl.ioctl(self.fd, UI_SET_EVBIT, bit)
        for code in range(6):
            fcntl.ioctl(self.fd, UI_SET_RELBIT, code)
        for button in (BTN_0, BTN_0 + 1):
            fcntl.ioctl(self.fd, UI_SET_KEYBIT, button)
        # `struct uinput_user_dev`: name[80], input_id (4 × u16), ff_effects_max,
        # then four ABS_CNT (64) arrays of __s32 left at zero.
        setup = struct.pack(
            "80s4HI", DEVICE_NAME, BUS_USB, VENDOR_3DCONNEXION,
            PRODUCT_SPACENAVIGATOR, 0x0111, 0) + b"\x00" * (64 * 4 * 4)
        os.write(self.fd, setup)
        fcntl.ioctl(self.fd, UI_DEV_CREATE)

        buffer = bytearray(64)
        fcntl.ioctl(self.fd, _ui_get_sysname(len(buffer)), buffer)
        self.sysname = bytes(buffer).split(b"\x00")[0].decode()

        # udev creates the character device asynchronously; asking for it the
        # instant after UI_DEV_CREATE finds nothing.
        deadline = time.time() + 5.0
        while time.time() < deadline:
            found = glob.glob(f"/sys/class/input/{self.sysname}/event*")
            if found:
                node = "/dev/input/" + os.path.basename(found[0])
                if os.access(node, os.R_OK):
                    self.node = node
                    return self
            time.sleep(0.05)
        raise RuntimeError(
            f"the virtual puck was created as {self.sysname} and no readable "
            "/dev/input/eventN appeared for it within 5s")

    def __exit__(self, *_):
        if self.fd is not None:
            try:
                fcntl.ioctl(self.fd, UI_DEV_DESTROY)
            except OSError:
                pass
            os.close(self.fd)
            self.fd = None

    def capabilities(self):
        """The `EV` bitmask the kernel publishes for this device, as an int."""
        with open(f"/sys/class/input/{self.sysname}/capabilities/ev",
                  encoding="utf-8") as handle:
            return int(handle.read().strip(), 16)

    def _emit(self, etype, code, value):
        os.write(self.fd, struct.pack(EVENT_FORMAT, 0, 0, etype, code, value))

    def push(self, axis_index):
        """A held deflection on one axis, then a release.

        Relative axes report deltas, so the burst is several events rather than
        one held value — which is also what a hand on the real puck produces.
        """
        for _ in range(3):
            self._emit(EV_REL, axis_index, PUSH_COUNTS)
            self._emit(EV_SYN, SYN_REPORT, 0)
            time.sleep(0.05)


# ------------------------------------------------------------ driving the mode


def drive(puck, argv, overall_timeout, abort_on=None):
    """Run a `confirm_sense` and answer its six prompts off the virtual puck.

    Returns `(exit_code, transcript)`. `PYTHONUNBUFFERED` is not a nicety: the
    probe prints with `print()`, which block-buffers onto a pipe, and a prompt
    that arrives after the run is over cannot be answered.

    `abort_on` is for the good run only. A probe that observes nothing waits out
    CONFIRM_TIMEOUT_S six times, so the FIRST "not observed" has already settled
    the question and the remaining hundred seconds only make the person reading
    the failure wait for it.
    """
    environment = dict(os.environ, PYTHONUNBUFFERED="1")
    child = subprocess.Popen(argv, stdout=subprocess.PIPE,
                             stderr=subprocess.STDOUT, text=True,
                             env=environment, cwd=HERE)
    transcript = []
    deadline = time.time() + overall_timeout
    answered = 0
    try:
        while True:
            line = child.stdout.readline()
            if not line:
                break
            transcript.append(line.rstrip("\n"))
            match = PROMPT.match(line)
            if match:
                time.sleep(SETTLE_S)
                puck.push(int(match.group(1)) - 1)
                answered += 1
            if abort_on is not None and abort_on.search(line):
                child.kill()
                transcript.append(
                    "    (abandoned — an answered prompt was not observed, and "
                    "the remaining prompts can only repeat it)")
                break
            if time.time() > deadline:
                child.kill()
                transcript.append(
                    f"    (killed after {overall_timeout:.0f}s — "
                    f"{answered} of 6 prompts answered)")
                break
        child.wait(timeout=10)
    finally:
        if child.poll() is None:
            child.kill()
            child.wait(timeout=10)
    return child.returncode, "\n".join(transcript)


# The mutation. `confirm_sense` reads `EV_REL` and `EV_ABS` off module globals
# at event time, so rebinding EV_REL onto EV_ABS restores the exact filter that
# shipped until 2026-09-06 -- `etype == EV_ABS` -- without writing a mutated
# copy of the probe into the tree, and without the probe growing a test hook.
MUTANT_DRIVER = """
import importlib.util, sys
path, node, timeout = sys.argv[1], sys.argv[2], float(sys.argv[3])
spec = importlib.util.spec_from_file_location('probe_under_mutation', path)
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)
probe.EV_REL = probe.EV_ABS          # the filter, narrowed back to EV_ABS alone
probe.CONFIRM_TIMEOUT_S = timeout    # this run is MEANT to see nothing
sys.exit(probe.confirm_sense(node=node))
"""


# THE PUBLISHING PATH, which the two arms above never touch. `confirm_sense`
# is the MEASURING path -- a person is asked to push an axis and the answer is
# printed -- and until PLAN-782.01 it was the only one held: narrow
# `drain_device`'s filter to `EV_ABS` alone and every check in this file stayed
# green, because the confirm arm never calls `drain_device` and everything else
# here reads source and JSON. A probe with that filter narrowed publishes six
# permanent zeros onto a RETAINED telemetry topic -- a puck that is present,
# online, healthy and motionless forever -- which is quieter than six
# `NOT OBSERVED`, because nothing prints and the frame keeps arriving. It is
# also the path a subscriber actually consumes.
#
# NO BROKER, AND NO TEST HOOK IN THE PROBE. `SpaceNavigatorProbe.__init__` sets
# `self.client = None` and constructs no MQTT client; only `run()` does, and this
# driver never calls it. The mutation is the same rebinding of a module global
# the mutant driver above uses, for the same reason: production code gains
# nothing from knowing it is under test. The driver asserts `client is None` on
# the way out, so the day that stops being true this arm says so rather than
# quietly dialling a broker.
DRAIN_DRIVER = """
import importlib.util, json, sys, time
path, node, seconds, narrow = sys.argv[1], sys.argv[2], float(sys.argv[3]), sys.argv[4]
spec = importlib.util.spec_from_file_location('probe_under_drain', path)
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)
if narrow == 'narrow':
    probe.EV_REL = probe.EV_ABS      # the filter, narrowed to EV_ABS alone
reader = probe.SpaceNavigatorProbe(node=node)
if not reader.open_puck():
    print('OPEN-FAILED', flush=True)
    sys.exit(2)
print('READY', flush=True)
deadline = time.time() + seconds
while time.time() < deadline:
    if not reader.drain_device():
        break
    time.sleep(0.01)
print('AXES ' + json.dumps(reader.axes), flush=True)
print('CLIENT ' + ('none' if reader.client is None else 'CONSTRUCTED'), flush=True)
"""

DRAIN_SECONDS = 4.0
DRAIN_RUN_TIMEOUT_S = 30.0


def drain(puck, narrow):
    """Read the virtual puck through `drain_device` and return its axes.

    Returns `(axes, constructed_a_client, transcript)`. `axes` is None if the
    child never got as far as reporting them.
    """
    argv = [sys.executable, "-c", DRAIN_DRIVER, PROBE, puck.node,
            str(DRAIN_SECONDS), "narrow" if narrow else "wide"]
    environment = dict(os.environ, PYTHONUNBUFFERED="1")
    child = subprocess.Popen(argv, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                             text=True, env=environment, cwd=HERE)
    transcript, axes, client = [], None, None
    deadline = time.time() + DRAIN_RUN_TIMEOUT_S
    try:
        while True:
            line = child.stdout.readline()
            if not line:
                break
            transcript.append(line.rstrip("\n"))
            if line.startswith("READY"):
                # The reader is on the node. Push every axis, one after another,
                # exactly as the confirm arm answers a prompt.
                for axis in range(6):
                    puck.push(axis)
            elif line.startswith("AXES "):
                axes = json.loads(line[5:])
            elif line.startswith("CLIENT "):
                client = line[7:].strip()
            if time.time() > deadline:
                child.kill()
                transcript.append(f"    (killed after {DRAIN_RUN_TIMEOUT_S:.0f}s)")
                break
        child.wait(timeout=10)
    finally:
        if child.poll() is None:
            child.kill()
            child.wait(timeout=10)
    return axes, client, "\n".join(transcript)


# ------------------------------------- the flag this fixture may never move


def sense_stays_unconfirmed():
    """`sense_confirmed` is published as a literal `False`, and no measuring
    mode assigns it.

    PLAN-368.01's first "must not be broken": the flag is moved only by a person
    who read a recorded observation. A mode that flipped it would make it mean
    "this ran" instead of "somebody checked" — and this fixture, which answers
    the prompts itself, would then be confirming a convention nobody saw.
    """
    with open(PROBE, encoding="utf-8") as handle:
        tree = ast.parse(handle.read(), filename=PROBE)
    published_false = False
    assigns_it = []
    for node in ast.walk(tree):
        if (isinstance(node, ast.Dict)
                and any(isinstance(key, ast.Constant) and key.value == "sense_confirmed"
                        for key in node.keys if key is not None)):
            for key, value in zip(node.keys, node.values):
                if (isinstance(key, ast.Constant) and key.value == "sense_confirmed"
                        and isinstance(value, ast.Constant) and value.value is False):
                    published_false = True
        if isinstance(node, (ast.Assign, ast.AugAssign, ast.AnnAssign)):
            for target in ast.walk(node):
                if (isinstance(target, ast.Subscript)
                        and isinstance(target.slice, ast.Constant)
                        and target.slice.value == "sense_confirmed"):
                    assigns_it.append(getattr(node, "lineno", 0))
    return published_false, assigns_it


def main():
    for path, what in ((PROBE, "the probe"),):
        if not os.path.exists(path):
            print(f"  ❌ {what} is not at {path}. "
                  "A missing path is a hard failure, never a skip.")
            return 1

    if not os.path.exists(UINPUT) or not os.access(UINPUT, os.W_OK):
        print("    ⏭️  SKIPPED — no writable /dev/uinput on this host.")
        print("    This lane drives `--confirm-sense` against a VIRTUAL puck, and")
        print("    nothing here can stand in for that: the defect it reproduces is")
        print("    a kernel event-type filter, so it needs a kernel device that")
        print("    declares EV_REL and no EV_ABS. On a bare bench /dev/uinput is")
        print("    crw-rw-rw- and no root is needed; in a container, run with")
        print("    `--device /dev/uinput`.")
        print("    NOT RUN is not the same as passing. The rest of hid-declaration")
        print("    still ran; the confirm-sense arm did not.")
        return 0

    published_false, assigns_it = sense_stays_unconfirmed()
    check("`sense_confirmed` is still published as a literal False", published_false)
    check("no mode in the probe assigns `sense_confirmed`", not assigns_it,
          f"assigned at line(s) {assigns_it}")

    try:
        puck_context = VirtualPuck()
        puck = puck_context.__enter__()
    except (OSError, RuntimeError) as exc:
        print(f"  FAIL  the virtual puck could not be created — {exc}")
        return 1

    try:
        print(f"    virtual puck {puck.sysname} on {puck.node} · "
              f"046d:c626 · six EV_REL axes")

        # The fixture's own load-bearing property, asserted rather than assumed.
        capabilities = puck.capabilities()
        check("the virtual puck declares EV_REL", bool(capabilities & (1 << EV_REL)),
              f"EV=0x{capabilities:x}")
        check("the virtual puck declares NO EV_ABS — the property that reproduces "
              "the defect", not capabilities & (1 << EV_ABS), f"EV=0x{capabilities:x}")

        # 1 · the declared exit, driven as the person would drive it
        code, transcript = drive(
            puck, [sys.executable, PROBE, "--confirm-sense", "--node", puck.node],
            GOOD_RUN_TIMEOUT_S, abort_on=NOT_OBSERVED)
        agrees = transcript.count("agrees")
        check("`--confirm-sense` exits 0 against a puck that answers every prompt",
              code == 0, f"exit {code}\n{transcript}")
        check("all six axes are reported as `agrees`", agrees == 6,
              f"{agrees} of 6\n{transcript}")
        # "reaches its report" is half of this on purpose: an abandoned run
        # prints no verdict table at all, and a bad-verdict search over a
        # transcript that never got there passes vacuously.
        check("the good run reaches its report, and no axis in it is NOT "
              "OBSERVED, INVERTED or WRONG AXIS",
              "verdict" in transcript
              and not re.search(r"NOT OBSERVED|INVERTED|WRONG AXIS", transcript),
              transcript)

        # 2 · and it goes red when the filter is narrowed back
        code, transcript = drive(
            puck, [sys.executable, "-c", MUTANT_DRIVER, PROBE, puck.node,
                   str(MUTANT_TIMEOUT_S)],
            MUTANT_RUN_TIMEOUT_S)
        not_observed = transcript.count("NOT OBSERVED")
        check("with the filter narrowed back to EV_ABS alone, `confirm_sense` "
              "FAILS", code == 1, f"exit {code}\n{transcript}")
        check("...and it fails the way the defect failed: six NOT OBSERVED",
              not_observed == 6, f"{not_observed} of 6\n{transcript}")

        # 3 · the PUBLISHING path, both directions. One direction is not enough:
        #     an arm that only asserts movement passes with the filter deleted
        #     the other way, which is the whole lesson of PLAN-546.01.
        axes, client, transcript = drain(puck, narrow=False)
        check("`drain_device` reads six EV_REL axes off the puck",
              axes is not None and all(value != 0 for value in axes),
              f"axes={axes}\n{transcript}")
        check("...and no MQTT client was constructed to do it",
              client == "none", f"client={client}\n{transcript}")

        axes, client, transcript = drain(puck, narrow=True)
        check("with `drain_device`'s filter narrowed to EV_ABS alone, every axis "
              "stays at zero — the six-permanent-zeros frame",
              axes is not None and all(value == 0 for value in axes),
              f"axes={axes}\n{transcript}")
    finally:
        puck_context.__exit__(None, None, None)

    print(f"    {len(checked) - len(failures)}/{len(checked)}")
    if failures:
        return 1
    print("  ✅ both paths read a puck that declares six EV_REL axes and no "
          "EV_ABS, and both stop reading it the moment the filter narrows — "
          "`--confirm-sense`, which a person drives, and `drain_device`, which "
          "is what a subscriber consumes.")
    print("    ⚠ this is the INSTRUMENT, not the bench: a virtual puck answers "
          "with whatever it was told to answer, so `sense_confirmed` is still "
          "false and still needs a hand on a 046d:c626.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
