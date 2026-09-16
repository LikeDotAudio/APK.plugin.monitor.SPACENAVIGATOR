#!/usr/bin/env python3
# Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
# MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
"""🔒 The node lock runs BEFORE the broker, and this is what holds it to that.

Owns three lines of `SpaceNavigatorProbe.run()` — the order in which the node
lock, the broker discovery and the MQTT client appear.

WHY AN ORDER IS WORTH A CHECKER. `take_node_lock` refuses a second probe on one
event node, and the reason it is worth having is not that it refuses: it is that
it refuses BEFORE `discover_broker` and before `mqtt.Client(...)`, so the
contested subject carries no CONNACK, no retained `online` and no Will at all.
Measured 2026-09-09 on a private broker: ten status messages before the guard,
one `online` after it.

MOVE THE CALL DOWN AND EVERYTHING STILL LOOKS RIGHT. The probe still refuses,
still exits 1, still prints the holder's pid — and quietly starts putting the
flap back on the wire one CONNACK at a time. It is a plausible tidy, too, since
every other guard in that function is bus-shaped. Delete the guard outright and
nothing anywhere goes red either. PLAN-854.01 wrote the guard; PLAN-854.02 is
this file.

IT READS THE SOURCE AND RUNS NOTHING. No puck, no broker, no uinput node, no
root — `ast.parse` and a walk of one function body. Its sibling
`check-confirm-sense.py` drives a virtual device because what it proves is
behaviour; what this proves is a STATEMENT ORDER, and running the probe to
observe an order would need the very broker the order exists to keep out of it.

BOTH FAILURES ARE PROVED, AND THEY ARE PROVED APART. A checker that only ran
against the good tree would pass just as well with its analysis deleted, so the
same analysis is run twice more against a MUTATED syntax tree: once with the
guard moved below `discover_broker`, which must fail naming the ORDER, and once
with the guard removed, which must fail naming the ABSENCE. Those two are
different repairs and a checker that cannot tell them apart sends the reader to
the wrong one.

RENAME TOLERANCE IS A TUPLE, not a regex. `NODE_GUARDS` and `BUS_ACTS` below are
the accepted spellings, in the shape `check_hid_declaration.py` used for
`STATUS_BUILDERS`; folding the guard into another method is a one-line edit here
rather than a silent pass.

    python3 "APK:PODS/APK:BareMetal/SRC/Monitor Probes/SpaceNavigator/check-node-lock-order.py"
"""

import ast
import copy
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
PROBE = os.path.join(HERE, "spacenavigator_probe.py")

CLASS = "SpaceNavigatorProbe"
ENTRY = "run"

# The guard, and every spelling it is allowed to have. One line to widen.
NODE_GUARDS = ("take_node_lock",)

# Everything that must not happen before it. `subject_holder` is here as well as
# `discover_broker` because it opens its own client to ask the wire who holds the
# subject — it is a second CONNACK, not merely a read.
BUS_ACTS = ("discover_broker", "subject_holder")

# `mqtt.Client(...)` is a call on a module, not on `self`, so it is matched by
# its own shape below rather than by name alone.
CLIENT_MODULE, CLIENT_ATTR = "mqtt", "Client"

# The refusal must name a pid. `/proc/<pid>` is how it turns the number in the
# lock file into something an operator can act on.
PROC = "/proc/"
REFUSAL = "report_node_taken"


def find_function(tree, class_name, function_name):
    for node in ast.walk(tree):
        if isinstance(node, ast.ClassDef) and node.name == class_name:
            for item in node.body:
                if isinstance(item, ast.FunctionDef) and item.name == function_name:
                    return item
    return None


def _is_guard(call):
    return isinstance(call.func, ast.Attribute) and call.func.attr in NODE_GUARDS


def _is_bus(call):
    func = call.func
    if isinstance(func, ast.Attribute) and func.attr in BUS_ACTS:
        return True
    return (isinstance(func, ast.Attribute) and func.attr == CLIENT_ATTR
            and isinstance(func.value, ast.Name) and func.value.id == CLIENT_MODULE)


def first_positions(function):
    """`(guard index, bus index, bus name)` by STATEMENT position in the body.

    The statement index and not the line number: a comment block between two
    statements moves every line below it and moves no statement, and this file
    must not go red on somebody writing down why.
    """
    guard_at, bus_at, bus_name = None, None, None
    for index, statement in enumerate(function.body):
        for node in ast.walk(statement):
            if not isinstance(node, ast.Call):
                continue
            if guard_at is None and _is_guard(node):
                guard_at = index
            if bus_at is None and _is_bus(node):
                bus_at = index
                bus_name = getattr(node.func, "attr", "?")
        if guard_at is not None and bus_at is not None:
            break
    return guard_at, bus_at, bus_name


def verdict(function):
    """`(ok, code, message)`. `code` is 'order', 'absent' or 'ok'."""
    guard_at, bus_at, bus_name = first_positions(function)
    if guard_at is None:
        return (False, "absent",
                f"nothing in {CLASS}.{ENTRY}() calls any of {NODE_GUARDS}. The node lock is "
                "what stops two probes on one event node deriving one client id and evicting "
                "each other's session; without it the first thing on the wire is a flap. "
                "If it was renamed, add the new spelling to NODE_GUARDS above. PLAN-854.01.")
    if bus_at is None:
        return (True, "ok",
                f"{CLASS}.{ENTRY}() reaches the guard and never touches the bus in this "
                "function — nothing can precede it.")
    if guard_at > bus_at:
        return (False, "order",
                f"the node lock is taken at statement {guard_at} of {CLASS}.{ENTRY}(), AFTER "
                f"`{bus_name}` at statement {bus_at}. The guard still refuses and still exits 1 "
                "— and by then the contested subject has a CONNACK, a retained `online` and a "
                "Will on the wire, which is the entire thing it exists to prevent. Ten status "
                "messages became one when it moved above. Move it back. PLAN-854.02.")
    return (True, "ok",
            f"the node lock is taken at statement {guard_at}, ahead of `{bus_name}` at "
            f"statement {bus_at}.")


def without_guard(function):
    """The same function with the guard statement removed — the ABSENT mutant."""
    mutant = copy.deepcopy(function)
    guard_at, _, _ = first_positions(mutant)
    if guard_at is not None:
        mutant.body.pop(guard_at)
    return mutant


def guard_moved_down(function):
    """The same function with the guard moved below the first bus act — the ORDER mutant."""
    mutant = copy.deepcopy(function)
    guard_at, bus_at, _ = first_positions(mutant)
    if guard_at is None or bus_at is None:
        return mutant
    statement = mutant.body.pop(guard_at)
    # `bus_at` was measured before the pop; after removing an earlier statement
    # the bus act sits one lower, and the guard goes immediately after it.
    mutant.body.insert(bus_at, statement)
    return mutant


def names_a_pid(tree):
    """Does the refusal read `/proc/<pid>`?"""
    refusal = find_function(tree, CLASS, REFUSAL)
    if refusal is None:
        return False, f"{CLASS} has no {REFUSAL}()"
    for node in ast.walk(refusal):
        if isinstance(node, ast.Constant) and isinstance(node.value, str) and PROC in node.value:
            return True, f"{REFUSAL}() reads {PROC}<pid>"
    return False, (f"{REFUSAL}() never mentions {PROC!r}. A refusal that says only "
                   "\"somebody has it\" is one the operator cannot act on, which is why the "
                   "pid is written INTO the lock file rather than the lock being anonymous "
                   "the way an EVIOCGRAB EBUSY is. PLAN-854.01 step 3.")


failures = []


def check(label, condition, detail=""):
    if condition:
        print(f"  ok    {label}")
    else:
        print(f"  FAIL  {label}{(' — ' + detail) if detail else ''}")
        failures.append(label)


def main():
    if not os.path.exists(PROBE):
        print(f"❌ the probe is not at {PROBE}")
        return 1
    tree = ast.parse(open(PROBE, encoding="utf-8").read(), filename=PROBE)

    entry = find_function(tree, CLASS, ENTRY)
    if entry is None:
        print(f"❌ {CLASS}.{ENTRY}() is not in {PROBE} — this checker is looking at the "
              "wrong thing and must be repaired, not deleted.")
        return 1

    print(f"🔒 node lock order — {CLASS}.{ENTRY}()")

    ok, code, message = verdict(entry)
    check("the node lock is taken before the broker is discovered or a client is built",
          ok and code == "ok", message)

    named, detail = names_a_pid(tree)
    check("and the refusal names the holder's pid rather than 'somebody has it'",
          named, detail)

    # --- the two mutants, and they must fail DIFFERENTLY --------------------
    moved_ok, moved_code, moved_message = verdict(guard_moved_down(entry))
    check("with the guard moved below the broker, this checker goes red",
          not moved_ok, moved_message)
    check("...and it says ORDER, not absence",
          moved_code == "order",
          f"reported {moved_code!r} — an operator sent to re-add a guard that is "
          "right there will not find the three lines that actually moved")

    gone_ok, gone_code, gone_message = verdict(without_guard(entry))
    check("with the guard deleted outright, this checker goes red",
          not gone_ok, gone_message)
    check("...and it says ABSENCE, not order",
          gone_code == "absent",
          f"reported {gone_code!r} — the two failures are different repairs and "
          "must not arrive under one message")

    print()
    if failures:
        print(f"node lock order: {len(failures)} assertion(s) failed")
        return 1
    print("node lock order: the lock is taken before the wire is touched, the refusal "
          "names a pid, and both ways of losing that go red here.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
