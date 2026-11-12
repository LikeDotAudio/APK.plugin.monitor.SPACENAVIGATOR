// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! The bench tool's three verbs — `find`, `version`, `confirm-sense` — none of
//! which touches a broker. They were `--find`, `--version` and
//! `--confirm-sense` on the Python probe; the plugin binary is the runner's
//! and takes no arguments, so they live in `apk-spacenavigator-bench`.
//!
//! CONFIRMING THE SENSE (PLAN-368.01). `sense_confirmed` is published false
//! because the axis convention is a decision, not a measurement. This is the
//! form the person with a hand on the puck fills in: six prompts, and for each
//! the axis with the LARGEST deflection is recorded, not merely the sign of
//! the expected one — a sign error and an ORDER error look identical on the
//! wire. It does NOT set `sense_confirmed` and must not be made to: the flag
//! means "somebody checked", never "this mode ran".

use crate::evdev::{self, EV_ABS, EV_REL, Node};
use crate::probe::{AXIS_CONVENTION, AXIS_FRAME};
use crate::settings::{AXIS_NAMES, Tunables};
use std::time::{Duration, Instant};

/// `version`: the same `build` block the retained status carries, so the
/// two are compared by eye — run it in the container and in the checkout and
/// a difference IS the drift (PLAN-856.01).
pub fn version() -> i32 {
    if let Some(stamp) = crate::probe::build_stamp().as_object() {
        for (key, value) in stamp {
            println!("{key:13} {}", value.as_str().unwrap_or_default());
        }
    }
    0
}

fn open(t: &Tunables, node: Option<&str>) -> Option<(Node, String)> {
    match node
        .map(str::to_string)
        .or_else(|| (!t.node.trim().is_empty()).then(|| t.node.trim().to_string()))
    {
        Some(path) => match Node::open(&path) {
            Ok(n) => {
                let name = n
                    .identity()
                    .map(|i| i.name)
                    .unwrap_or_else(|_| path.clone());
                Some((n, name))
            }
            Err(e) => {
                println!("❌ Cannot read {path} — {e}");
                None
            }
        },
        None => evdev::find(&t.input_dir).map(|(n, i)| (n, i.name)),
    }
}

/// `find`: which node is the puck, by what it declares, touching no broker.
pub fn find(t: &Tunables) -> i32 {
    match evdev::find(&t.input_dir) {
        Some((node, identity)) => {
            println!("🕹️ {}", identity.name);
            println!("   node    {}", node.path);
            println!(
                "   usb id  {:04x}:{:04x}",
                identity.vendor, identity.product
            );
            0
        }
        None => {
            println!(
                "❌ No node under {} declares six axes and BTN_MISC buttons.",
                t.input_dir
            );
            1
        }
    }
}

/// What one prompt saw: the loudest axis and its peak, and the prompted
/// axis's own peak. None when nothing crossed the threshold.
pub type Observed = Option<(usize, i32)>;

/// The loudest axis of a prompt's peaks, if it crossed `threshold`.
pub fn loudest(peak: &[i32; 6], threshold: i32) -> Observed {
    let (index, value) = peak
        .iter()
        .enumerate()
        .max_by_key(|(_, v)| v.abs())
        .map(|(i, v)| (i, *v))?;
    (value.abs() >= threshold).then_some((index, value))
}

/// The verdict on one axis: `agrees`, `INVERTED`, `WRONG AXIS (…)` or
/// `NOT OBSERVED`, and whether it passes.
pub fn verdict(axis: usize, seen: Observed) -> (String, bool) {
    match seen {
        None => ("NOT OBSERVED".into(), false),
        Some((moved, _)) if moved != axis => (format!("WRONG AXIS ({})", AXIS_NAMES[moved]), false),
        Some((_, value)) if value > 0 => ("agrees".into(), true),
        Some(_) => ("INVERTED".into(), false),
    }
}

/// `confirm-sense`: walk a person through the six axes and report observed
/// against declared. 0 when all six were seen and agree, 1 otherwise.
pub fn confirm_sense(t: &Tunables, node: Option<&str>) -> i32 {
    let Some((node, name)) = open(t, node) else {
        println!("❌ No puck found. Plug it in, or name the node.");
        return 1;
    };
    // ANOTHER READER'S EVIOCGRAB MAKES THIS FORM BLIND. The probe grabs when its
    // retained config says `transport.grab: true`, and then not one event reaches
    // this node's other readers: six NOT OBSERVED with a hand on the puck, which
    // reads as a dead axis. So take the grab ourselves first: EBUSY is the probe
    // (or anything else) holding it, and the form is not run. Held, it also keeps
    // the desktop still while the puck is pushed; closing the node releases it.
    if let Err(e) = node.grab(true) {
        println!("❌ {} is grabbed by another reader ({e}).", node.path);
        println!("   Every event goes to that reader alone, so this form would see nothing.");
        println!("   The probe grabs when its retained config says transport.grab = true:");
        println!("   release it (Docker/confirm-sense.sh does, and puts it back), then run again.");
        return 1;
    }
    let timeout = Duration::from_secs_f64(t.confirm_timeout_s);
    let settle = Duration::from_millis(t.confirm_settle_ms);
    println!("🕹️ Confirming the axis sense of {name} on {}", node.path);
    println!("   Declared frame: {AXIS_FRAME}");
    println!("   Six prompts. Push and HOLD, firmly, then let the puck centre.");
    println!(
        "   Each prompt gives up after {:.0}s and is recorded as not observed.\n",
        t.confirm_timeout_s
    );

    let mut results = Vec::new();
    for (index, (axis, _, motion, positive)) in AXIS_CONVENTION.iter().enumerate() {
        println!(
            "  [{}/6] {axis:5} — {motion}. Push {}.",
            index + 1,
            positive.to_uppercase()
        );
        // Drain what is queued, so the last axis's release does not answer.
        let _ = node.drain(t.read_events, true);
        let mut peak = [0i32; 6];
        let mut last_event: Option<Instant> = None;
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if node.wait(200) {
                // BOTH types, as the probe reads them. An EV_ABS-only filter
                // saw nothing on a puck that is `EV=20017` — six NOT OBSERVED
                // was the instrument, not the bench.
                for e in node.drain(t.read_events, true).unwrap_or_default() {
                    if (e.kind == EV_REL || e.kind == EV_ABS) && (e.code as usize) < peak.len() {
                        if e.value.abs() > peak[e.code as usize].abs() {
                            peak[e.code as usize] = e.value;
                        }
                        if e.value != 0 {
                            last_event = Some(Instant::now());
                        }
                    }
                }
            }
            // Over the bar, then stillness: the gesture is complete.
            if last_event.is_some_and(|at| at.elapsed() > settle)
                && loudest(&peak, t.confirm_threshold).is_some()
            {
                break;
            }
        }
        let seen = loudest(&peak, t.confirm_threshold);
        match seen {
            None => println!("        ⏭️  not observed — nothing moved\n"),
            Some((moved, value)) => {
                let note = if moved == index {
                    String::new()
                } else {
                    format!("  ⚠️ that is {}, not {axis}", AXIS_NAMES[moved])
                };
                println!(
                    "        saw {}{} on {}{note}\n",
                    if value > 0 { "+" } else { "−" },
                    value.abs(),
                    AXIS_NAMES[moved]
                );
            }
        }
        results.push(seen);
    }

    println!("{}", "─".repeat(72));
    println!("  axis    declared positive                      observed        verdict");
    println!("{}", "─".repeat(72));
    let mut ok = true;
    for (index, seen) in results.iter().enumerate() {
        let (word, pass) = verdict(index, *seen);
        ok &= pass;
        let observed = seen.map_or("—".to_string(), |(_, v)| {
            format!("{}{}", if v > 0 { "+" } else { "−" }, v.abs())
        });
        println!(
            "  {:6}  {:38} {observed:>8}  {word}",
            AXIS_NAMES[index], AXIS_CONVENTION[index].3
        );
    }
    println!("{}", "─".repeat(72));
    if ok {
        println!("\n✅ All six agree with the declared convention.");
        println!("   This is the recorded observation PLAN-368.01 step 2 asks for.");
        println!("   `sense_confirmed` is STILL published false: flipping it is a deliberate");
        println!("   edit by the person who watched this run, not something this mode does.");
    } else {
        println!("\n⚠️  The declaration and the puck disagree, or an axis went unseen.");
        println!("   An INVERTED axis is corrected by `invert: true` on that axis in the");
        println!("   retained config — one place, every subscriber at once — and NOT by a");
        println!("   sign flip in a consumer. A WRONG AXIS result is an axis-order fault and");
        println!("   is not fixable from the config at all.");
    }
    println!("\n   node {} · {}", node.path, crate::session::iso_now());
    let _ = node.grab(false);
    i32::from(!ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loudest_axis_is_recorded_not_the_prompted_one() {
        assert_eq!(loudest(&[0, 200, 0, 0, -80, 0], 60), Some((1, 200)));
        assert_eq!(loudest(&[0, 0, 0, 0, -80, 0], 60), Some((4, -80)));
        assert_eq!(loudest(&[10, -20, 0, 0, 0, 5], 60), None);
    }

    #[test]
    fn each_verdict_names_its_repair() {
        assert_eq!(verdict(1, Some((1, 200))), ("agrees".into(), true));
        assert_eq!(verdict(1, Some((1, -200))), ("INVERTED".into(), false));
        assert_eq!(
            verdict(3, Some((4, 150))),
            ("WRONG AXIS (roll)".into(), false)
        );
        assert_eq!(verdict(0, None), ("NOT OBSERVED".into(), false));
    }
}
