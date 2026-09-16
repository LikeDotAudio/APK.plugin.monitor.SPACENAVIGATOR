#!/usr/bin/env python3
# Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
# MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
"""⏱️ The pacing is on the wire, and this is what holds it there.

Owns one key of `SpaceNavigatorProbe.status_payload` — `pacing` — and the five
numbers inside it, against the settings window that seeds them.

WHY A DECLARATION IS WORTH A CHECKER. `on_change` means a HELD deflection
publishes once and then says nothing. A hand pushing and a dead transport are
the same silence on that wire, so no subscriber can write a staleness guard at
all unless the producer says how often it intends to speak — which is why
PLAN-694.01 put `pacing` on the retained status beside the axis convention, and
why PLAN-625.01 sat blocked for a day without it. Deleting the key today leaves
every other checker in this directory green.

THE ASSERTION HAD A HOME AND LOST IT. `.apk.scripts/check_hid_declaration.py`
carried eight of these, the eighth walking `status_payload` with `ast` to prove
`AXIS_CONVENTION` reaches the payload; PLAN-780.01 was carved to add a ninth for
`pacing` and never landed. That whole tree was deleted on 2026-09-10, so this
lands beside its subject instead, the way `check-node-lock-order.py` and
`check-confirm-sense.py` already do.

NUMBERS ARE READ, NEVER RETYPED. The five keys and their values come out of the
probe's own `DEFAULT_SETTINGS` and out of the window's own field list; nothing
below is a literal copy of either. A checker that retypes the number it checks
passes the day somebody changes one of them and forgets the other, which is the
entire failure it exists to catch.

AST FOR THE PAYLOAD, NOT GREP. A grep for `"pacing"` passes on the comment above
the key — PLAN-694.01's own close condition did exactly that — so the payload is
parsed and the key is looked for among the returned dict's keys.

THE FAILURE IS PROVED. The same analysis is run against a MUTATED tree with the
key removed, because a checker that only ever ran against the good tree would
pass just as well with its analysis deleted.

    python3 "APK:PODS/APK:BareMetal/SRC/Monitor Probes/SpaceNavigator/check-pacing-declaration.py"
"""

import ast
import copy
import importlib.util
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
PROBE = os.path.join(HERE, "spacenavigator_probe.py")
# The settings window lives in another stack. Four levels up is `APK:PODS/`
# — `SpaceNavigator/` → `Monitor Probes/` → `SRC/` → `APK:BareMetal/` — which is
# the level the 2026-09-06 split made the crossing point between stacks.
WINDOW = os.path.normpath(os.path.join(
    HERE, "..", "..", "..", "..",
    "APK:audio:WebPortal", "SRC", "APK:OS", "SpaceMouse", "settings",
    "space-mouse-settings.js"))

CLASS = "SpaceNavigatorProbe"
# Every spelling the builder is allowed to have. One line to widen, the shape
# `check_hid_declaration.py` used for `STATUS_BUILDERS`.
STATUS_BUILDERS = ("status_payload",)
GROUP = "pacing"

failures = []


def check(label, condition, detail=""):
    if condition:
        print(f"  ok    {label}")
    else:
        print(f"  FAIL  {label}{(' — ' + detail) if detail else ''}")
        failures.append(label)


def builder(tree):
    """The status builder's function node, or None."""
    for node in ast.walk(tree):
        if isinstance(node, ast.ClassDef) and node.name == CLASS:
            for item in node.body:
                if isinstance(item, ast.FunctionDef) and item.name in STATUS_BUILDERS:
                    return item
    return None


def payload_keys(function):
    """Every string key of every dict literal in the builder.

    Every dict and not just the outermost, because the builder assigns the
    document to a local and then adds `at` to it conditionally; pinning the
    shape to one expression would break on a tidy that changes nothing.
    """
    keys = set()
    for node in ast.walk(function):
        if isinstance(node, ast.Dict):
            for key in node.keys:
                if isinstance(key, ast.Constant) and isinstance(key.value, str):
                    keys.add(key.value)
    return keys


def without_pacing(function):
    """The same builder with the `pacing` key taken out of every dict."""
    mutant = copy.deepcopy(function)
    for node in ast.walk(mutant):
        if isinstance(node, ast.Dict):
            kept = [(k, v) for k, v in zip(node.keys, node.values)
                    if not (isinstance(k, ast.Constant) and k.value == GROUP)]
            node.keys = [k for k, _ in kept]
            node.values = [v for _, v in kept]
    return mutant


def window_defaults():
    """`pacing.*` field defaults out of the settings window, as JS writes them."""
    with open(WINDOW, encoding="utf-8") as handle:
        text = handle.read()
    found = {}
    for match in re.finditer(r"key:\s*'pacing\.([a-z_]+)'(.*?)(?=\n\s*\{ key:|\n\s*\]\s*\})",
                             text, re.S):
        name, body = match.group(1), match.group(2)
        default = re.search(r"default:\s*('([^']*)'|true|false|-?\d+(?:\.\d+)?)", body)
        if not default:
            continue
        raw = default.group(1)
        if raw.startswith("'"):
            found[name] = default.group(2)
        elif raw in ("true", "false"):
            found[name] = raw == "true"
        else:
            found[name] = float(raw) if "." in raw else int(raw)
    return found


def main():
    for path in (PROBE, WINDOW):
        if not os.path.isfile(path):
            print(f"  ✗ missing {path}")
            return 1

    spec = importlib.util.spec_from_file_location("apk_spacenavigator_probe", PROBE)
    probe = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(probe)

    declared = probe.DEFAULT_SETTINGS.get(GROUP, {})
    check("the probe declares a pacing group at all", bool(declared), str(declared))

    with open(PROBE, encoding="utf-8") as handle:
        tree = ast.parse(handle.read(), filename=PROBE)
    function = builder(tree)
    check(f"the status builder is one of {STATUS_BUILDERS}", function is not None,
          "rename it here as well, or this checker goes quiet rather than red")
    if function is None:
        return 1

    keys = payload_keys(function)
    check("the pacing group reaches the retained status",
          GROUP in keys,
          "a subscriber cannot write a staleness guard against a producer that "
          "never says how often it intends to speak — PLAN-694.01")

    # The whole group, not just its name. A payload carrying `pacing` with the
    # heartbeat dropped out of it is the same silence with a label on it.
    source = ast.get_source_segment(open(PROBE, encoding="utf-8").read(), function) or ""
    spread = f"**self.settings.get(\"{GROUP}\", {{}})" in source
    check("...and it carries the WHOLE group rather than a hand-picked key or two",
          spread,
          "the payload should spread the declared group, so a key added to "
          "DEFAULT_SETTINGS reaches the wire without a second edit here")

    # The heartbeat is the one number that reconfigures the probe when it is
    # wrong, because the window's defaults are the seed for what a save
    # publishes onto the retained config topic.
    check("the heartbeat is not zero", declared.get("heartbeat_s") not in (0, None),
          f"heartbeat_s={declared.get('heartbeat_s')!r} — `on_change` with no beat is "
          "a wire on which a held deflection and a dead transport look identical")

    window = window_defaults()
    check("the settings window declares the same five pacing fields",
          set(window) == set(declared),
          f"probe {sorted(declared)} vs window {sorted(window)}")
    for name, value in sorted(declared.items()):
        if name not in window:
            continue
        check(f"...and they agree on `{name}`", window[name] == value,
              f"probe {value!r}, window {window[name]!r} — the window's defaults are "
              "the seed for what a save publishes onto the retained config topic, so "
              "a difference here reconfigures the probe rather than describing it")

    # The mutation arm. Without it this file would pass just as well with the
    # analysis above deleted.
    check("with the key removed, this checker goes red",
          GROUP not in payload_keys(without_pacing(function)),
          "the mutant still reports the group, so the analysis is not reading the payload")

    print()
    if failures:
        print(f"pacing declaration: {len(failures)} assertion(s) failed")
        return 1
    print("pacing declaration: the group is on the retained status, whole, and the "
          "probe and the settings window agree on every number in it.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
