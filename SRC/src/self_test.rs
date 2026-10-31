// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! spacenavigator's self test — the config reads, the kernel's records decode,
//! and the Will is still the status document.
//!
//! Owns: the checks THIS crate can make about itself, and nothing about how
//! they are asked for — `apkaudio_contracts::self_test` owns the inputs and
//! the words the answer may carry. At [`Depth::Own`] nothing leaves the
//! process: no device is opened and no broker is asked.

use apkaudio_contracts::self_test::{Check, Depth, Report};

/// The topic segment this crate owns, and the `[section]` of config.ini.
pub const MODULE: &str = "spacenavigator";

pub fn self_test(depth: Depth) -> Report {
    let mut report = Report::new(MODULE, depth);

    // The house pair every crate answers (PLUGINS/_template): this crate can
    // address its own self-test mailbox, and under the name config.ini uses.
    report.record(Check::from_result(
        "landing_spots_build",
        Depth::Own,
        "both inputs and all three readbacks address a legal topic",
        landing_spots(),
    ));

    report.record(Check::from_result(
        "config_section_still_names_this_module",
        Depth::Own,
        "config.ini declares this module under the name the bus knows it by",
        if crate::CONFIG_INI
            .lines()
            .any(|l| l.trim() == format!("[{MODULE}]"))
        {
            Ok(())
        } else {
            Err(format!("config.ini does not declare [{MODULE}]"))
        },
    ));

    report.record(Check::from_result(
        "every_tunable_is_declared",
        Depth::Own,
        "config.ini carries every key the agent reads",
        crate::settings::Tunables::from_ini(crate::CONFIG_INI).map(|_| ()),
    ));

    report.record(Check::from_result(
        "an_input_event_round_trips",
        Depth::Own,
        "a record in the kernel's layout decodes to the axis it carries",
        {
            let bytes = crate::evdev::encode(crate::evdev::EV_REL, 4, -123);
            let events = crate::evdev::decode(&bytes);
            if events.len() == 1 && events[0].code == 4 && events[0].value == -123 {
                Ok(())
            } else {
                Err(format!("decoded {events:?}"))
            }
        },
    ));

    report.record(Check::from_result(
        "the_will_is_the_status_document",
        Depth::Own,
        "the Last Will carries the convention and the pacing a dead bench cannot re-derive",
        will_carries_the_status(),
    ));

    report
}

fn will_carries_the_status() -> Result<(), String> {
    let tunables = crate::settings::Tunables::from_ini(crate::CONFIG_INI)?;
    let probe = crate::probe::Probe::new(&tunables, "selftest", "T0")?;
    let live = probe.status_payload("online", Some("T1"));
    let will = probe.will("T0");
    for key in live
        .as_object()
        .map(|o| o.keys().cloned().collect::<Vec<_>>())
        .unwrap_or_default()
    {
        if key != "at" && will.get(&key).is_none() {
            return Err(format!("the Will has lost `{key}`"));
        }
    }
    if will.get("at").is_some() {
        return Err("`at` is on the Will".into());
    }
    Ok(())
}

/// The four self-test topics, built. An error here is a module name that
/// stopped being a legal topic segment, which would silently detach this crate
/// from its own mailbox rather than fail anywhere visible.
fn landing_spots() -> Result<(), String> {
    use apkaudio_contracts::self_test as st;
    st::engage_topic(MODULE).map_err(|e| format!("{e:?}"))?;
    st::run_topic(MODULE).map_err(|e| format!("{e:?}"))?;
    apkaudio_contracts::baremetal_io::module_incoming(MODULE, st::LEAF_RESULT).map_err(|e| format!("{e:?}"))?;
    apkaudio_contracts::baremetal_io::module_incoming(MODULE, st::LEAF_REPORT).map_err(|e| format!("{e:?}"))?;
    Ok(())
}

pub fn self_test_json(depth_word: &str) -> String {
    apkaudio_contracts::self_test::run_as_json(MODULE, depth_word, self_test)
}

#[cfg(test)]
mod tests {
    use super::*;
    use apkaudio_contracts::self_test::Verdict;

    #[test]
    fn the_self_test_passes_against_this_build() {
        let report = self_test(Depth::Own);
        assert_eq!(report.verdict(), Verdict::Pass, "{}", report.headline());
    }

    #[test]
    fn the_module_name_is_a_legal_topic_segment() {
        assert!(apkaudio_contracts::topics::is_segment(MODULE));
        assert_eq!(landing_spots(), Ok(()));
    }

    #[test]
    fn the_json_door_answers_what_the_typed_one_does() {
        let typed = self_test(Depth::Own);
        let parsed = apkaudio_contracts::self_test::Report::from_json(&self_test_json("self"))
            .expect("the door emits a report this crate can read back");
        assert_eq!(parsed.verdict(), typed.verdict());
        assert_eq!(parsed.counts(), typed.counts());
    }
}
