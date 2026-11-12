// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! Unit tests for [`crate::probe`] — moved out of line (ROAD-3758).

use super::*;
use crate::evdev::{EV_ABS, EV_SYN};

fn tunables() -> Tunables {
    Tunables::from_ini(crate::CONFIG_INI).unwrap()
}

fn probe() -> Probe {
    let mut p = Probe::new(&tunables(), "bench", "T0").unwrap();
    p.node = Some("/dev/input/event9".into());
    p.derive_client_id("APK_SpaceNavigator");
    p
}

fn ev(kind: u16, code: u16, value: i32) -> Event {
    Event { kind, code, value }
}

#[test]
fn topics_are_base_branch_host() {
    let p = probe();
    assert_eq!(
        p.topics.telemetry,
        "APK.audio/System/BareMetal/HID/SpaceNavigator/bench/telemetry"
    );
    assert_eq!(
        p.topics.status,
        "APK.audio/System/BareMetal/HID/SpaceNavigator/bench/status"
    );
    assert_eq!(
        p.topics.control,
        "APK.audio/System/BareMetal/HID/SpaceNavigator/bench/control"
    );
    assert_eq!(
        p.topics.config,
        "APK.audio/System/BareMetal/HID/SpaceNavigator/bench/config"
    );
}

/// The subject is the contract's bareMetal family: a target outside
/// BAREMETAL_TARGETS, or a branch the grammar refuses, is an error at
/// load rather than a topic nothing subscribes to.
#[test]
fn the_subject_is_built_by_the_contract() {
    let t = tunables();
    assert_eq!(
        p_root(&t),
        apkaudio_contracts::topics::baremetal("HID", &["SpaceNavigator", "bench"]).unwrap()
    );
    assert!(Topics::new("NotATarget", &t.branch, "bench").is_err());
    assert!(Topics::new("HID", &["Space Navigator".to_string()], "bench").is_err());
    assert!(Topics::new("HID", &t.branch, "host.example.org").is_ok());
    let bad = crate::CONFIG_INI.replace("target = HID", "target = Nowhere");
    assert!(Tunables::from_ini(&bad).unwrap_err().contains("target"));
}

fn p_root(t: &Tunables) -> String {
    Probe::new(t, "bench", "T0").unwrap().topics.root
}

#[test]
fn the_client_id_is_host_and_node_and_a_given_one_stands() {
    let p = probe();
    assert_eq!(p.client_id, "APK_SpaceNavigator_bench_event9");
    let mut none = Probe::new(&tunables(), "bench", "T0").unwrap();
    assert_eq!(
        none.derive_client_id("APK_SpaceNavigator"),
        "APK_SpaceNavigator_bench_nonode"
    );
    let mut t = tunables();
    t.client_id = "mine".into();
    let mut given = Probe::new(&t, "bench", "T0").unwrap();
    given.node = Some("/dev/input/event3".into());
    assert_eq!(given.derive_client_id("APK_SpaceNavigator"), "mine");
}

#[test]
fn three_connacks_in_the_window_is_an_eviction_loop() {
    let mut p = probe();
    assert!(!p.note_connect(0.0));
    assert!(
        !p.note_connect(30.0),
        "an old connect ages out of the window"
    );
    assert!(!p.note_connect(31.0));
    assert!(p.note_connect(32.0));
}

#[test]
fn both_rel_and_abs_move_the_axes_and_btn_misc_the_buttons() {
    // `check-confirm-sense.py`'s finding: an EV_ABS-only filter saw
    // nothing on a puck that reports EV_REL alone.
    let mut p = probe();
    p.fold(&[
        ev(EV_REL, 1, 175),
        ev(EV_ABS, 5, -40),
        ev(EV_KEY, BTN_0 + 1, 1),
        ev(EV_SYN, 0, 0),
    ]);
    assert_eq!(p.axes, [0, 175, 0, 0, 0, -40]);
    assert_eq!(p.raw_buttons, [0, 1]);
    // Out-of-range codes are not axes and not buttons.
    p.fold(&[
        ev(EV_REL, 8, 1),
        ev(EV_KEY, BTN_0 + 2, 1),
        ev(EV_KEY, 0x110, 1),
    ]);
    assert_eq!(p.axes, [0, 175, 0, 0, 0, -40]);
    assert_eq!(p.raw_buttons, [0, 1]);
}

#[test]
fn a_bounce_inside_repeat_ms_is_one_press_and_a_release_is_never_lost() {
    let mut p = probe();
    let window = number_or(&p.settings["buttons"], "repeat_ms", 0.0) / 1000.0;
    p.raw_buttons = [1, 0];
    p.debounce(10.0);
    assert_eq!(p.buttons, [1, 0]);
    p.raw_buttons = [0, 0];
    p.debounce(10.0 + window / 2.0);
    assert_eq!(p.buttons, [1, 0], "a release inside the window is held");
    p.debounce(10.0 + window * 1.01);
    assert_eq!(p.buttons, [0, 0], "and lands once the window has passed");
}

#[test]
fn on_change_speaks_once_then_owes_a_heartbeat() {
    let mut p = probe();
    let beat = number_or(&p.settings["pacing"], "heartbeat_s", 0.0);
    p.axes[1] = 175;
    let frame = p.telemetry(false, 1.0, "A").expect("a change is news");
    assert_eq!(frame["raw"]["y"], json!(175));
    assert_eq!(frame["moving"], json!(true));
    assert!(
        p.telemetry(false, 1.05, "A").is_none(),
        "a held deflection is not news"
    );
    assert!(
        p.telemetry(false, 1.0 + beat, "A").is_some(),
        "but a heartbeat is owed"
    );
    assert!(
        p.telemetry(true, 1.0 + beat + 0.01, "A").is_some(),
        "and a poll always answers"
    );
}

#[test]
fn letting_go_sends_one_zero_frame_after_zero_after_ms() {
    let mut p = probe();
    p.settings["pacing"]["heartbeat_s"] = json!(0);
    let after = number_or(&p.settings["pacing"], "zero_after_ms", 0.0) / 1000.0;
    p.axes[0] = 200;
    assert!(p.telemetry(false, 1.0, "A").is_some());
    p.axes[0] = 0;
    // The change itself is a frame, and it reads still.
    let release = p.telemetry(false, 1.05, "A").unwrap();
    assert_eq!(release["moving"], json!(false));
    assert!(p.telemetry(false, 1.0 + after / 2.0, "A").is_none());
    assert!(
        p.telemetry(false, 1.0 + after + 0.01, "A").is_some(),
        "one explicit zero"
    );
    assert!(
        p.telemetry(false, 1.0 + after + 5.0, "A").is_none(),
        "and only one"
    );
}

#[test]
fn every_beat_speaks_every_beat() {
    let mut p = probe();
    p.settings["pacing"]["when"] = json!("every_beat");
    assert!(p.telemetry(false, 1.0, "A").is_some());
    assert!(p.telemetry(false, 1.05, "A").is_some());
}

#[test]
fn the_telemetry_frame_has_the_subscribers_keys() {
    let mut p = probe();
    p.buttons = [1, 0];
    let frame = p.telemetry(true, 0.0, "AT").unwrap();
    for key in ["probe", "host", "at", "raw", "unit", "buttons", "moving"] {
        assert!(frame.get(key).is_some(), "{key}");
    }
    assert_eq!(frame["buttons"], json!({"left": 1, "right": 0}));
    assert_eq!(frame["raw"].as_object().unwrap().len(), 6);
    assert_eq!(frame["unit"].as_object().unwrap().len(), 6);
}

#[test]
fn the_status_carries_the_convention_the_whole_pacing_group_and_the_build() {
    let p = probe();
    let status = p.status_payload("online", Some("AT"));
    assert_eq!(status["axes"], json!(AXIS_NAMES));
    assert_eq!(status["frame"], json!(AXIS_FRAME));
    assert_eq!(status["sense_confirmed"], json!(false));
    assert_eq!(
        status["convention"]["y"]["positive"],
        json!("forward, away from the operator")
    );
    // `check-pacing-declaration.py`: the WHOLE group reaches the wire, so
    // a key added to the defaults reaches it without a second edit.
    let declared = p.defaults["pacing"].as_object().unwrap();
    for key in declared.keys() {
        assert!(
            status["pacing"].get(key).is_some(),
            "pacing.{key} missing from the status"
        );
    }
    assert_eq!(status["pacing"]["rate_hz"], json!(p.rate));
    assert_eq!(status["rate_hz"], json!(p.rate));
    assert_eq!(status["full_scale"].as_object().unwrap().len(), 6);
    assert_eq!(
        status["client_id"],
        json!("APK_SpaceNavigator_bench_event9")
    );
    assert_eq!(status["config_topic"], json!(p.topics.config));
    assert_eq!(status["build"]["source_sha"].as_str().unwrap().len(), 12);
    assert_eq!(status["at"], json!("AT"));
    assert_eq!(status["tuning_frozen"], json!(false));
    // The ONE published copy of the declared defaults (the window reads it).
    assert_eq!(status["defaults"], p.defaults);
    // Small enough for rumqttc's default 10 KiB packet ceiling, Will included.
    assert!(status.to_string().len() < 8 * 1024, "{}", status.to_string().len());
}

/// `check-will-shape.py`, re-expressed: the Will differs from a live
/// status only on `state`, on `at` → `connected_at`, and on the two keys
/// that say its tuning is frozen.
#[test]
fn the_will_is_the_status_with_state_flipped() {
    let p = probe();
    let live = p.status_payload("online", Some("A-LIVE-STAMP"));
    let will = p.will("CONNECT");
    let (live, will) = (live.as_object().unwrap(), will.as_object().unwrap());
    let may_differ = ["state", "tuning_frozen", "tuning_as_of"];
    for (key, value) in live {
        if key == "at" {
            continue;
        }
        let theirs = will
            .get(key)
            .unwrap_or_else(|| panic!("the Will has LOST `{key}`"));
        if !may_differ.contains(&key.as_str()) {
            assert_eq!(
                theirs, value,
                "the Will and the live status disagree on `{key}`"
            );
        }
    }
    for key in will.keys() {
        assert!(
            live.contains_key(key) || key == "connected_at",
            "the Will alone carries `{key}`"
        );
    }
    assert!(
        !will.contains_key("at"),
        "`at` on a Will reads as a time of death"
    );
    assert_eq!(will["connected_at"], json!("CONNECT"));
    assert_eq!(will["state"], json!("offline"));
    assert_eq!(will["tuning_frozen"], json!(true));
    assert_eq!(will["tuning_as_of"], json!("CONNECT"));
    for key in ["axes", "frame", "convention", "full_scale", "pacing"] {
        assert!(
            will.contains_key(key),
            "a dead bench cannot re-derive `{key}`"
        );
    }
}

#[test]
fn a_config_overlays_names_what_it_cannot_honour_and_clearing_is_defaults() {
    let mut p = probe();
    let doc = json!({"by": "tester", "settings": {"pacing": {"rate_hz": 50}, "diag": {}, "transport": {"grab": true}}});
    let adopted = p.honour_settings(doc.to_string().as_bytes(), "T1");
    assert_eq!(
        adopted,
        Adopted::Applied {
            from: "tester".into(),
            ignored: vec!["diag"]
        }
    );
    assert_eq!(p.rate, 50);
    assert!(p.wants_grab());
    assert_eq!(
        p.status_payload("online", None)["settings_from"],
        json!("tester")
    );
    assert_eq!(p.settings_at, "T1");

    assert!(matches!(
        p.honour_settings(b"{not json", "T2"),
        Adopted::Refused(_)
    ));
    assert_eq!(p.rate, 50, "a refused document changes nothing");
    assert!(matches!(
        p.honour_settings(b"[1,2]", "T2"),
        Adopted::Refused(_)
    ));

    assert_eq!(p.honour_settings(b"", "T3"), Adopted::Cleared);
    assert_eq!(p.settings, p.defaults);
    assert_eq!(p.settings_from, "default");
    assert!(!p.wants_grab());
    // A bare document with no `settings` wrapper and no `by` is the bus's.
    assert!(matches!(
        p.honour_settings(br#"{"pacing":{"rate_hz":0}}"#, "T4"),
        Adopted::Applied { .. }
    ));
    assert_eq!(p.settings_from, "bus");
    assert!(
        p.rate >= 1,
        "a zero rate is clamped, never a divide by zero"
    );
}

#[test]
fn control_is_three_words_from_json_or_bare() {
    assert_eq!(control_word(br#"{"command":"poll"}"#), "poll");
    assert_eq!(control_word(b" zero\n"), "zero");
    assert_eq!(control_word(br#"{"other":1}"#), "");
}

#[test]
fn a_retained_online_by_another_id_holds_the_subject() {
    let status = json!({"state": "online", "client_id": "APK_SpaceNavigator_bench_event0"});
    assert_eq!(
        holder_of(&status, "APK_SpaceNavigator_bench_event9").as_deref(),
        Some("APK_SpaceNavigator_bench_event0")
    );
    assert_eq!(
        holder_of(&status, "APK_SpaceNavigator_bench_event0"),
        None,
        "our own id is a restart"
    );
    assert_eq!(
        holder_of(&json!({"state": "offline", "client_id": "x"}), "y"),
        None
    );
    assert_eq!(
        holder_of(&json!({"state": "online"}), "y"),
        None,
        "a pre-781.01 document names nobody"
    );
}

#[test]
fn synthetic_rests_and_stays_inside_the_full_scale() {
    let mut p = probe();
    let full = number_or(&p.defaults["axes"]["x"], "full_scale", 0.0) as i32;
    for _ in 0..(21 * p.rate / 2) {
        p.drain_synthetic();
        assert!(p.axes.iter().all(|v| v.abs() <= full));
    }
    assert_eq!(
        p.axes, [0; 6],
        "the twelve-second cycle rests from nine to twelve"
    );
}
