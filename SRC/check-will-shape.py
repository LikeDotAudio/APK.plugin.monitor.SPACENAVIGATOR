#!/usr/bin/env python3
# Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
# MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
"""🪦 The Will is the status document with `state` flipped — held to it, at last.

Owns the shape of the payload `spacenavigator_probe.py` hands `will_set`.
PLAN-852.01 made that payload the STATUS document rather than five keys written
out by hand, because death was erasing the axes, the full scale and the pacing
from the retained topic — the fields a subscriber arriving at an unplugged bench
needs most, being the only ones it cannot re-derive from silence. PLAN-852.03
then added the two `tuning_*` keys that say the Will's tuning is frozen.

BOTH OF THOSE WERE PROVED IN A SCRATCHPAD AND NEITHER PROOF WAS IN THE TREE.
`check_hid_declaration.py` CHECK 8 read `status_payload` and so proved the
convention reached the BUILDER, saying nothing about what reached the Will. That
script is gone now with the rest of its folder, and this file is what stands in
its place for this one question. Three regressions were invisible to everything
in the repository (PLAN-852.02):

  1. Somebody hand-writes a narrow dict back into `will_set`.
  2. `at` comes back on the Will, or `connected_at` is renamed to `at`.
  3. `status_payload` grows a key that only makes sense live, and the Will
     inherits it.

TWO ARMS, AND THEY FAIL DIFFERENTLY. The first reads the SOURCE: the argument to
`will_set` must be built from `status_payload` and must not be a dict literal —
which catches regression 1 even if the hand-written dict happens to agree with
the builder on the day. The second RUNS the probe with a stubbed client and
diffs the captured Will against a live status — which catches 2 and 3, and
catches 1 as well once the shapes drift apart.

NO BROKER, NO PUCK, NO ROOT. `--synthetic` gives the probe a device, the stub
client raises on `connect` so `run(run_once=True)` returns 1 the moment the Will
is lodged, and nothing opens a socket. The probe grows no test hook for any of
it: the stub is bound onto the module's own `mqtt` name from outside, the same
move `check-confirm-sense.py` beside this file makes with its event constants.

AND THE MUTATION IS THE HALF THAT MATTERS. A file that only proves the good path
passes just as well with its own assertions deleted, so the exact regression
PLAN-852.02 names — a five-key dict written back into `will_set` — is applied to
a copy of the probe in a temp directory and both arms are REQUIRED to go red.

    python3 "APK:PODS/APK:BareMetal/SRC/Monitor Probes/SpaceNavigator/check-will-shape.py"
"""

import ast
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
PROBE = os.path.join(HERE, "spacenavigator_probe.py")
# The probe puts this on `sys.path` itself, computed off its OWN `__file__` — so
# a mutated copy in a temp directory looks two levels up from /tmp and cannot
# import `mqtt_broker_discovery` at all. The driver below supplies it, or every
# mutation "fails" on an ImportError and the arms asserting that it fails pass
# without the defect ever being reached. Same relative path the probe uses.
# Checkout spelling first (`APK:plugin:SPACENAVIGATOR/SRC` → `POD:APK/`), then
# the image's (`BareMetal/Monitor Probes/SpaceNavigator` → `BareMetal/`).
SHARED = next(
    (os.path.abspath(p) for p in (
        os.path.join(HERE, "..", "..", "APK:BareMetal", "SRC", "Baremetal:Manager"),
        os.path.join(HERE, "..", "..", "Baremetal:Manager"))
     if os.path.isdir(p)),
    os.path.abspath(os.path.join(HERE, "..", "..", "Baremetal:Manager")))

failures = 0
asserted = 0


def ok(name, cond, why=""):
    global failures, asserted
    asserted += 1
    print(f"  {'ok  ' if cond else 'FAIL'}  {name}")
    if not cond:
        failures += 1
        if why:
            print(f"        {why}")
    return cond


# ---------------------------------------------------------------------------
# ARM 1 — the source. What is handed to `will_set`?
# ---------------------------------------------------------------------------

def _enclosing(tree, target):
    """The FunctionDef that contains `target`, or None."""
    for node in ast.walk(tree):
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            if any(n is target for n in ast.walk(node)):
                return node
    return None


def _payload_name(payload):
    """The local the payload is serialised FROM, e.g. `will` in `json.dumps(will)`."""
    for node in ast.walk(payload):
        if isinstance(node, ast.Name):
            return node.id
    return None


def source_verdict(path):
    """(complaints, call_count) for one probe file.

    THE DOCUMENT MUST COME OFF `status_payload`, AND THE CHECK FOLLOWS THE NAME.
    `will_set(topic, json.dumps(will))` hands over a Name, so looking only at the
    argument proves nothing — the regression PLAN-852.02 names writes the literal
    one line earlier, into `will`. So the local is traced back to its assignment
    inside the same function: it must be built by a `status_payload(…)` call and
    must not be a dict LITERAL, whether or not the keys happen to match today. A
    second hand-kept copy of a document is the defect; a wrong copy is only the
    symptom.

    Later `will["k"] = …` lines are fine and deliberately unpoliced — that is how
    `connected_at` and the two `tuning_*` keys get on, and the wire arm below is
    what says whether they are the right ones.
    """
    tree = ast.parse(open(path, encoding="utf-8").read())
    calls = [n for n in ast.walk(tree)
             if isinstance(n, ast.Call)
             and isinstance(n.func, ast.Attribute)
             and n.func.attr == "will_set"]
    if not calls:
        return ["no `will_set` call at all — the probe registers no Last Will"], 0

    complaints = []
    for call in calls:
        payload = call.args[1] if len(call.args) > 1 else None
        if payload is None:
            complaints.append("a `will_set` call with no payload argument")
            continue
        if any(isinstance(n, ast.Dict) for n in ast.walk(payload)):
            complaints.append("the Will payload is a dict LITERAL at the call site")
            continue
        name = _payload_name(payload)
        fn = _enclosing(tree, call)
        if name is None or fn is None:
            complaints.append("cannot tell what the Will payload is built from")
            continue
        built_here = [a for a in ast.walk(fn)
                      if isinstance(a, ast.Assign)
                      and any(isinstance(t, ast.Name) and t.id == name for t in a.targets)]
        if not built_here:
            complaints.append(f"`{name}` is handed to `will_set` and assigned nowhere in "
                              f"`{fn.name}` — this file cannot see what it is")
            continue
        for assign in built_here:
            if any(isinstance(n, ast.Dict) for n in ast.walk(assign.value)):
                complaints.append(
                    f"`{name}` is a dict LITERAL — that is the hand-written five-key "
                    f"document PLAN-852.01 removed, and death erases the convention with it")
            elif not any(isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute)
                         and n.func.attr == "status_payload" for n in ast.walk(assign.value)):
                complaints.append(f"`{name}` is not built by `status_payload` — the Will and "
                                  f"the live status are two documents again")
    return complaints, len(calls)


# ---------------------------------------------------------------------------
# ARM 2 — the wire. What bytes does `will_set` actually receive?
# ---------------------------------------------------------------------------

# The keys a Will is ALLOWED to differ on, and why each one is here. Anything
# else differing is regression 3: a field that only makes sense live, inherited
# by a document the broker fires hours later.
#
#   state         — the whole point; `offline` rather than `online`.
#   at            — live only. A Will is composed at CONNECT and fired
#                   arbitrarily later; measured 2026-09-07, fifteen firings
#                   across thirty seconds every one carrying the same 04:39:08.
#   connected_at  — Will only, and the replacement for `at`: a key that says
#                   what it is and that no consumer can read as a time of death.
#   tuning_frozen / tuning_as_of
#                 — paho reads a Will only before CONNECT, so its tuning cannot
#                   be re-armed. These two say so outright rather than leaving a
#                   staleness guard to infer it (PLAN-852.03).
WILL_ONLY = {"connected_at"}
LIVE_ONLY = {"at"}
MAY_DIFFER = {"state", "tuning_frozen", "tuning_as_of"}

CAPTURE_DRIVER = r'''
import importlib.util, json, os, sys
path, siblings, shared = sys.argv[1], sys.argv[2], sys.argv[3]
# THREE DIRECTORIES, and the last two are why a MUTANT runs at all: the probe
# resolves its shared-module path off its own `__file__`, so a copy in /tmp looks
# two levels above /tmp and finds nothing. Without them a mutation "fails" on an
# ImportError and the arm asserting that it fails passes for the wrong reason —
# which it did, until 2026-09-10.
sys.path.insert(0, shared)
sys.path.insert(0, siblings)
sys.path.insert(0, os.path.dirname(path))
spec = importlib.util.spec_from_file_location("probe_under_will", path)
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)

captured = {}


class StubClient:
    """Records the Will and refuses to connect, so `run` stops right after it."""

    def __init__(self, *a, **k):
        pass

    def will_set(self, topic, payload, qos=0, retain=False):
        captured.update(topic=topic, payload=payload, qos=qos, retain=retain)

    def connect(self, *a, **k):
        raise OSError("no broker, on purpose")

    def loop_start(self):
        pass

    def loop_stop(self):
        pass

    def disconnect(self):
        pass

    def publish(self, *a, **k):
        pass

    def subscribe(self, *a, **k):
        pass


class StubMqtt:
    Client = StubClient

    class CallbackAPIVersion:
        VERSION2 = 2


probe.mqtt = StubMqtt

# `--take-over` because `subject_holder` would otherwise ask a bus that is not
# there; port 1 because the stub refuses anyway and a real port would be a lie.
p = probe.SpaceNavigatorProbe(broker="127.0.0.1", port=1, synthetic=True, take_over=True)
rc = p.run(run_once=True)
if not captured:
    print(json.dumps({"error": f"run() returned {rc} and lodged no Will at all"}))
    sys.exit(0)
print(json.dumps({
    "will": json.loads(captured["payload"]),
    "live": p.status_payload("online", at="A-LIVE-STAMP"),
    "topic": captured["topic"],
    "status_topic": p.status_topic,
    "qos": captured["qos"],
    "retain": captured["retain"],
}))
'''


def capture(path):
    """Run the probe under a stub client and hand back its Will and a live status."""
    proc = subprocess.run([sys.executable, "-c", CAPTURE_DRIVER, path, HERE, SHARED],
                          capture_output=True, text=True, timeout=120)
    line = [l for l in proc.stdout.splitlines() if l.startswith("{")]
    if not line:
        return {"error": f"driver produced no JSON (exit {proc.returncode})\n"
                         f"{proc.stdout[-400:]}{proc.stderr[-400:]}"}
    return json.loads(line[-1])


def wire_verdict(seen):
    """The complaints a captured Will earns, or [] when it is the status document.

    A DRIVER THAT DID NOT RUN IS NOT A COMPLAINT ABOUT THE WILL, and it is
    tagged so: the mutation arms below assert that a MUTANT earns complaints, and
    a mutant that failed to import would otherwise satisfy them without the
    defect ever being seen.
    """
    if "error" in seen:
        return ["!driver: " + seen["error"]]
    will, live = seen["will"], seen["live"]
    out = []
    extra = (set(will) - set(live)) - WILL_ONLY
    missing = (set(live) - set(will)) - LIVE_ONLY
    if extra:
        out.append(f"the Will carries {sorted(extra)}, which a live status does not")
    if missing:
        out.append(f"the Will has LOST {sorted(missing)} — death erases them from the "
                   f"retained topic, which is the whole of PLAN-852.01")
    if "at" in will:
        out.append("`at` is back on the Will — a stamp that reads as a time of death "
                   "and is the hour of CONNECT")
    if "connected_at" not in will:
        out.append("`connected_at` is gone; nothing on the Will says when it was composed")
    drifted = sorted(k for k in (set(will) & set(live)) - MAY_DIFFER if will[k] != live[k])
    if drifted:
        out.append(f"the Will and the live status disagree on {drifted}, which is neither "
                   f"`state` nor a declared tuning key")
    if will.get("state") != "offline":
        out.append(f"the Will says state={will.get('state')!r}; a fired Will means offline")
    if seen["topic"] != seen["status_topic"]:
        out.append(f"the Will is lodged on {seen['topic']}, not on the status topic "
                   f"{seen['status_topic']} — it would overwrite nothing")
    if not seen["retain"]:
        out.append("the Will is not retained — a subscriber arriving after the death "
                   "reads nothing at all")
    return out


# ---------------------------------------------------------------------------
# The run.
# ---------------------------------------------------------------------------

print("🪦 the Will is the status document with `state` flipped\n")

complaints, calls = source_verdict(PROBE)
ok("the Will payload is built from `status_payload`, not from a dict literal",
   not complaints, "; ".join(complaints))
ok("there is exactly one `will_set` call to hold", calls == 1,
   f"found {calls} — a second Will is a second shape nobody diffs")

seen = capture(PROBE)
wire = wire_verdict(seen)
ok("the captured Will differs from a live status only where it is allowed to",
   not wire, "; ".join(wire))
if "error" not in seen:
    ok("...and it carries the fields a dead bench cannot re-derive from silence",
       all(k in seen["will"] for k in ("axes", "frame", "convention", "full_scale", "pacing")),
       f"the Will holds {sorted(seen['will'])}")
    ok("...retained, at qos 1, on the status topic",
       seen["retain"] and seen["qos"] == 1 and seen["topic"] == seen["status_topic"])

# ---------------------------------------------------------------------------
# THE MUTATION. Exactly the regression PLAN-852.02 names, applied to a copy.
# ---------------------------------------------------------------------------
NARROW = ('        will = {"probe": "SpaceNavigator", "host": self.hostname,\n'
          '                "client_id": self.client_id, "state": "offline",\n'
          '                "at": datetime.now().isoformat()}\n')

with tempfile.TemporaryDirectory() as tmp:
    mutant = os.path.join(tmp, "spacenavigator_probe.py")
    src = open(PROBE, encoding="utf-8").read()
    marker = '        will = self.status_payload("offline")\n'
    if marker not in src:
        ok("the mutation still has something to mutate", False,
           "`will = self.status_payload(\"offline\")` is not in the probe — this file "
           "is testing a shape that has moved, which is worse than not testing it")
    else:
        open(mutant, "w", encoding="utf-8").write(src.replace(marker, NARROW))
        # The driver puts the MUTANT's own directory on `sys.path`, and the probe
        # imports `mqtt_broker_discovery` from beside itself — so the real
        # directory goes on too, or the mutant fails to import for the wrong
        # reason and this arm passes on an error rather than on the defect.
        m_complaints, _ = source_verdict(mutant)
        ok("MUTATED: a hand-written five-key dict in `will_set` is caught by the source arm",
           bool(m_complaints),
           "the source arm passed against the exact document PLAN-852.01 removed")
        m_wire = [c for c in wire_verdict(capture(mutant)) if not c.startswith("!driver")]
        ok("MUTATED: ...and by the wire arm, which sees the fields death erased",
           bool(m_wire),
           "the wire arm passed against a Will missing axes, full_scale and pacing")

    # REGRESSION 2, ON ITS OWN. The narrow-dict mutant above trips almost every
    # assertion at once, which means it cannot tell whether the `at` rule is
    # doing any work. This one changes exactly one thing: the Will keeps the
    # whole status document and stamps it `at` again — the stamp a consumer
    # reads as a time of death and that is really the hour of CONNECT.
    renamed = os.path.join(tmp, "renamed.py")
    stamp = '        will["connected_at"] = connected_at\n'
    alt = '        will = self.status_payload("offline")\n'
    src = open(PROBE, encoding="utf-8").read()
    if stamp in src:
        open(renamed, "w", encoding="utf-8").write(
            src.replace(stamp, '        will["at"] = connected_at\n'))
    else:
        open(renamed, "w", encoding="utf-8").write(
            src.replace(alt, alt + '        will["at"] = datetime.now().isoformat()\n'))
    r_wire = [c for c in wire_verdict(capture(renamed)) if not c.startswith("!driver")]
    ok("MUTATED: `at` back on the Will is caught on its own, source arm untouched",
       any("`at` is back" in c or "connected_at" in c for c in r_wire),
       f"the wire arm said {r_wire!r}")

print(f"\n    {asserted - failures} passing / {failures} failing")
if failures:
    print("  ❌ the Will is no longer the status document — PLAN-852.01, PLAN-852.02")
    sys.exit(1)
print("  ✅ the Will carries what the live status carries, differing only on `state`,")
print("     on `at` → `connected_at`, and on the two keys that say its tuning is frozen.")
sys.exit(0)
