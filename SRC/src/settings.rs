// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! How this puck is tuned: the process's tunables out of `config.ini`, the
//! declared settings document the retained `config` topic may overlay, and
//! the one function that conditions a raw count with them.
//!
//! A puck has far more settings than it has axes — which body, read how,
//! conditioned by which curve, paced at which rate — and the prototype this
//! grew out of carried them as constants in three programs that disagreed
//! about the full scale. So they are declared once, in the SpaceMouse window
//! (`APK:OS/SpaceMouse/settings/space-mouse-settings.js`), published RETAINED
//! on `config`, and read here. Retained matters: the tuning is waiting on the
//! wire before this process starts, so a restart comes back configured.
//!
//! THE DEFAULTS ARE THE WINDOW'S DEFAULTS, and they live in `config.ini`, not
//! here. A save in the window publishes its own defaults for every key nobody
//! touched, so a default that differs between the two reconfigures the probe
//! instead of describing it. `tests::the_defaults_are_the_windows` holds them
//! together, reading both files rather than retyping either.
//!
//! WHY `pacing.heartbeat_s` IS NOT ZERO (PLAN-694.01). `on_change` means a
//! HELD deflection publishes once and then says nothing, so a hand pushing and
//! a dead transport are the same silence and no subscriber can write a
//! staleness guard. Measured on the real puck (200 beats at 20 Hz, +Y held):
//! heartbeat 0 published 1 frame in 10.06 s; heartbeat 2 published 5, longest
//! silence 2.03 s. Half a message a second is the price of silence meaning
//! something — 40× below the rate the loop runs at under a hand.

use serde_json::{Map, Value, json};

/// The order is the device's, not ours: 0..2 translate, 3..5 rotate.
pub const AXIS_NAMES: [&str; 6] = ["x", "y", "z", "pitch", "roll", "yaw"];

/// Groups this probe cannot act on, named rather than ignored: a setting that
/// is accepted and not applied is worse than one refused, because the window
/// that sent it shows it taking effect.
pub const UNHONOURED: [(&str, &str); 4] = [
    (
        "reports",
        "this probe reads the kernel event node, which has already decoded the reports",
    ),
    (
        "device",
        "the node is found by what it declares; only device.reconnect and device.reconnect_ms apply at runtime",
    ),
    (
        "consumers",
        "a note about who subscribes, which is not the probe's business",
    ),
    ("diag", "drawn by the window, not published by the probe"),
];

/// Everything the process was started with. Read from `config.ini` (or the
/// file `APK_PLUGIN_CONFIG` names), every key required.
#[derive(Debug, Clone)]
pub struct Tunables {
    pub node: String,
    pub input_dir: String,
    pub read_events: usize,
    pub synthetic: bool,
    /// The contract's bareMetal target (`HID`), checked against
    /// `topics::BAREMETAL_TARGETS` when the file is read.
    pub target: String,
    /// The address segments between the target and the host (`SpaceNavigator`).
    pub branch: Vec<String>,
    pub host: String,
    pub client_id_prefix: String,
    pub client_id: String,
    pub take_over: bool,
    pub subject_wait_ms: u64,
    pub eviction_connects: usize,
    pub eviction_window_s: f64,
    pub lock_dirs: Vec<String>,
    pub keepalive_s: u64,
    pub confirm_threshold: i32,
    pub confirm_timeout_s: f64,
    pub confirm_settle_ms: u64,
    /// The declared settings document before any bus overlay.
    pub defaults: Value,
}

/// The config section's keys as strings, with a lookup that names what is
/// missing.
struct Section<'a>(&'a Map<String, Value>);

impl Section<'_> {
    fn text(&self, key: &str) -> Result<String, String> {
        self.0
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("config.ini [spacenavigator] has no `{key}`"))
    }
    fn flag(&self, key: &str) -> Result<bool, String> {
        match self.text(key)?.to_ascii_lowercase().as_str() {
            "true" | "yes" | "on" | "1" => Ok(true),
            "false" | "no" | "off" | "0" => Ok(false),
            other => Err(format!("`{key} = {other}` is not a boolean")),
        }
    }
    fn number<T: std::str::FromStr>(&self, key: &str) -> Result<T, String> {
        let text = self.text(key)?;
        text.parse()
            .map_err(|_| format!("`{key} = {text}` is not a number"))
    }
    /// A number as JSON: an integer stays an integer, so `20` reads back `20`.
    fn json_number(&self, key: &str) -> Result<Value, String> {
        let text = self.text(key)?;
        if let Ok(i) = text.parse::<i64>() {
            return Ok(json!(i));
        }
        text.parse::<f64>()
            .map(|f| json!(f))
            .map_err(|_| format!("`{key} = {text}` is not a number"))
    }
}

impl Tunables {
    pub fn from_ini(text: &str) -> Result<Tunables, String> {
        let config = apk_plugin_runner::ini_to_json(text);
        let section = config
            .get(crate::self_test::MODULE)
            .and_then(Value::as_object)
            .ok_or_else(|| format!("config.ini has no [{}] section", crate::self_test::MODULE))?;
        let s = Section(section);

        let axis = json!({
            "enabled": s.flag("axis_enabled")?,
            "invert": s.flag("invert")?,
            "full_scale": s.json_number("full_scale")?,
            "deadband": s.json_number("deadband")?,
            "sensitivity": s.json_number("sensitivity")?,
            "curve": s.text("curve")?,
            "gamma": s.json_number("gamma")?,
            "smoothing": s.json_number("smoothing")?,
            "clamp": s.flag("clamp")?,
            "role": s.text("role")?,
        });
        let axes: Map<String, Value> = AXIS_NAMES
            .iter()
            .map(|n| (n.to_string(), axis.clone()))
            .collect();
        let defaults = json!({
            "axes": axes,
            "pacing": {
                "rate_hz": s.json_number("rate_hz")?,
                "when": s.text("when")?,
                "heartbeat_s": s.json_number("heartbeat_s")?,
                "zero_frame": s.flag("zero_frame")?,
                "zero_after_ms": s.json_number("zero_after_ms")?,
            },
            "buttons": { "repeat_ms": s.json_number("repeat_ms")? },
            // The window's QoS fields are enums whose values are STRINGS.
            "bus": {
                "telemetry_qos": s.text("telemetry_qos")?,
                "status_qos": s.text("status_qos")?,
                "retain_status": s.flag("retain_status")?,
            },
            "transport": {
                "mode": s.text("mode")?,
                "grab": s.flag("grab")?,
                "drain_to_exhaustion": s.flag("drain_to_exhaustion")?,
            },
            "device": {
                "reconnect": s.flag("reconnect")?,
                "reconnect_ms": s.json_number("reconnect_ms")?,
            },
        });

        let node = std::env::var("APK_SPACENAVIGATOR_NODE")
            .ok()
            .filter(|n| !n.trim().is_empty())
            .map_or_else(|| s.text("node"), Ok)?;
        let tunables = Tunables {
            node,
            input_dir: s.text("input_dir")?,
            read_events: s.number("read_events")?,
            synthetic: s.flag("synthetic")?,
            target: s.text("target")?,
            branch: s
                .text("branch")?
                .split('/')
                .map(|b| b.trim().to_string())
                .filter(|b| !b.is_empty())
                .collect(),
            host: s.text("host")?,
            client_id_prefix: s.text("client_id_prefix")?,
            client_id: s.text("client_id")?,
            take_over: s.flag("take_over")?,
            subject_wait_ms: s.number("subject_wait_ms")?,
            eviction_connects: s.number("eviction_connects")?,
            eviction_window_s: s.number("eviction_window_s")?,
            lock_dirs: s
                .text("lock_dirs")?
                .split(',')
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty())
                .collect(),
            keepalive_s: s.number("keepalive_s")?,
            confirm_threshold: s.number("confirm_threshold")?,
            confirm_timeout_s: s.number("confirm_timeout_s")?,
            confirm_settle_ms: s.number("confirm_settle_ms")?,
            defaults,
        };
        // A subject the contract will not build stops the agent HERE, with
        // the key named, not at the first publish. The host is a stand-in when
        // `host` is empty (the kernel's name is read later, per session).
        let host = if tunables.host.trim().is_empty() { "host" } else { tunables.host.trim() };
        crate::probe::Topics::new(&tunables.target, &tunables.branch, host)
            .map_err(|e| format!("config.ini [spacenavigator] `target`/`branch`/`host`: {e}"))?;
        Ok(tunables)
    }

    /// The compiled-in `config.ini`, or the file `APK_PLUGIN_CONFIG` names —
    /// the same choice the runner makes for what it publishes, so the file
    /// on the bus is the file in force.
    pub fn load() -> Result<Tunables, String> {
        let text = match std::env::var("APK_PLUGIN_CONFIG") {
            Ok(path) if !path.trim().is_empty() => std::fs::read_to_string(&path)
                .map_err(|e| format!("APK_PLUGIN_CONFIG={path}: {e}"))?,
            _ => crate::CONFIG_INI.to_string(),
        };
        Tunables::from_ini(&text)
    }
}

/// Overlay onto a copy of base, key by key, nested objects recursed.
///
/// Not a replace: a config payload naming one axis must not wipe the other
/// five, and a payload from a newer window carrying a group this probe has
/// never heard of must not erase the groups it has.
pub fn merge(base: &Value, overlay: &Value) -> Value {
    let mut out = base.clone();
    if let (Some(out_map), Some(over)) = (out.as_object_mut(), overlay.as_object()) {
        for (key, value) in over {
            let merged = match out_map.get(key) {
                Some(existing) if existing.is_object() && value.is_object() => {
                    merge(existing, value)
                }
                _ => value.clone(),
            };
            out_map.insert(key.clone(), merged);
        }
    }
    out
}

/// Python's truth: null, false, zero, "" and empty containers are false.
/// The config topic is written by a browser, and "0" vs 0 vs false is not a
/// distinction the window promises to keep.
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// A key's truth, or `default` when the key is absent.
pub fn flag_or(obj: &Value, key: &str, default: bool) -> bool {
    match obj.get(key) {
        None => default,
        v => truthy(v),
    }
}

/// A number, accepting a numeric string (the window's enums are strings).
pub fn number(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    }
}

/// `float(x or fallback)`: absent, null or ZERO takes the fallback. A zero
/// full scale or a zero sensitivity is a field somebody cleared, not a
/// request to divide by nothing or silence the axis.
pub fn number_or(obj: &Value, key: &str, fallback: f64) -> f64 {
    number(obj.get(key))
        .filter(|f| *f != 0.0)
        .unwrap_or(fallback)
}

/// One raw count, conditioned — the whole of what a setting can do to an axis.
///
/// In this order, and the order is the point: invert before the deadband, so
/// the deadband is symmetric about the hardware's zero; the deadband before
/// the scale, so raising sensitivity does not raise the noise floor; the curve
/// after the scale, so it shapes the OUTPUT range; smoothing last but for the
/// clamp. `defaults` is the declared axis, which stands in for a cleared field.
///
/// Returns (unit, moving). `moving` is decided at the deadband — an axis
/// conditioned to a very small number by a low sensitivity is still an axis a
/// hand is on.
pub fn shape(value: i32, axis: &Value, defaults: &Value, previous: f64) -> (f64, bool) {
    if !flag_or(axis, "enabled", true) {
        return (0.0, false);
    }
    let raw = if truthy(axis.get("invert")) {
        -f64::from(value)
    } else {
        f64::from(value)
    };

    let deadband = number_or(axis, "deadband", 0.0);
    if raw.abs() <= deadband {
        return (0.0, false);
    }

    let full = number_or(axis, "full_scale", number_or(defaults, "full_scale", 1.0));
    let sensitivity = number_or(axis, "sensitivity", number_or(defaults, "sensitivity", 1.0));
    let mut unit = (raw / full) * sensitivity;

    match axis
        .get("curve")
        .and_then(Value::as_str)
        .unwrap_or("linear")
    {
        "squared" => unit = (unit * unit).copysign(unit),
        "cubed" => unit = unit.abs().powi(3).copysign(unit),
        "gamma" => {
            let gamma = number_or(axis, "gamma", number_or(defaults, "gamma", 1.0));
            unit = unit.abs().powf(gamma).copysign(unit);
        }
        _ => {}
    }

    let alpha = number_or(axis, "smoothing", 0.0);
    if alpha > 0.0 {
        unit = alpha * previous + (1.0 - alpha) * unit;
    }

    if flag_or(axis, "clamp", true) {
        unit = unit.clamp(-1.0, 1.0);
    }
    ((unit * 10_000.0).round() / 10_000.0, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defaults() -> Tunables {
        Tunables::from_ini(crate::CONFIG_INI).expect("the shipped config.ini is complete")
    }

    fn axis() -> Value {
        defaults().defaults["axes"]["x"].clone()
    }

    #[test]
    fn the_shipped_config_names_every_tunable() {
        let t = defaults();
        assert_eq!(t.defaults["axes"].as_object().map(|a| a.len()), Some(6));
        assert!(!t.lock_dirs.is_empty());
    }

    #[test]
    fn a_missing_key_stops_the_agent_by_name() {
        let without = crate::CONFIG_INI.replace("heartbeat_s = 2", "");
        let err = Tunables::from_ini(&without).unwrap_err();
        assert!(err.contains("heartbeat_s"), "{err}");
    }

    #[test]
    fn merge_overlays_one_axis_and_keeps_the_rest() {
        let base = defaults().defaults;
        let merged = merge(
            &base,
            &json!({"axes": {"y": {"invert": true}}, "newer": {"k": 1}}),
        );
        assert_eq!(merged["axes"]["y"]["invert"], json!(true));
        assert_eq!(
            merged["axes"]["y"]["deadband"],
            base["axes"]["y"]["deadband"]
        );
        assert_eq!(merged["axes"]["x"], base["axes"]["x"]);
        assert_eq!(merged["pacing"], base["pacing"]);
        assert_eq!(merged["newer"]["k"], json!(1));
    }

    #[test]
    fn the_deadband_is_rest_and_is_symmetric_about_the_hardwares_zero() {
        let a = axis();
        let band = number_or(&a, "deadband", 0.0) as i32;
        assert_eq!(shape(band, &a, &a, 0.0), (0.0, false));
        assert_eq!(shape(-band, &a, &a, 0.0), (0.0, false));
        let inverted = merge(&a, &json!({"invert": true}));
        assert_eq!(shape(band, &inverted, &a, 0.0), (0.0, false));
        assert!(shape(band + 1, &a, &a, 0.0).1);
    }

    #[test]
    fn a_count_normalises_against_the_full_scale_and_clamps() {
        let a = axis();
        let full = number_or(&a, "full_scale", 0.0);
        let (unit, moving) = shape((full / 2.0) as i32, &a, &a, 0.0);
        assert!(moving);
        assert!((unit - 0.5).abs() < 1e-3, "{unit}");
        assert_eq!(shape((full * 3.0) as i32, &a, &a, 0.0).0, 1.0);
        assert_eq!(shape(-(full * 3.0) as i32, &a, &a, 0.0).0, -1.0);
        let inverted = merge(&a, &json!({"invert": true}));
        assert!((shape((full / 2.0) as i32, &inverted, &a, 0.0).0 + 0.5).abs() < 1e-3);
    }

    #[test]
    fn curves_keep_the_sign_and_bend_the_magnitude() {
        let a = merge(&axis(), &json!({"full_scale": 100, "deadband": 0}));
        let squared = merge(&a, &json!({"curve": "squared"}));
        assert_eq!(shape(-50, &squared, &a, 0.0).0, -0.25);
        let cubed = merge(&a, &json!({"curve": "cubed"}));
        assert_eq!(shape(50, &cubed, &a, 0.0).0, 0.125);
        let gamma = merge(&a, &json!({"curve": "gamma", "gamma": 3}));
        assert_eq!(shape(-50, &gamma, &a, 0.0).0, -0.125);
    }

    #[test]
    fn smoothing_blends_with_the_previous_unit_and_a_disabled_axis_is_silent() {
        let a = merge(
            &axis(),
            &json!({"full_scale": 100, "deadband": 0, "smoothing": 0.5}),
        );
        assert_eq!(shape(50, &a, &a, 1.0).0, 0.75);
        let off = merge(&a, &json!({"enabled": false}));
        assert_eq!(shape(90, &off, &a, 0.0), (0.0, false));
    }

    #[test]
    fn a_cleared_field_falls_back_to_the_declared_one_not_to_zero() {
        let a = axis();
        let cleared = merge(&a, &json!({"full_scale": 0, "sensitivity": null}));
        assert_eq!(shape(175, &cleared, &a, 0.0), shape(175, &a, &a, 0.0));
    }

    /// `check-pacing-declaration.py`, re-expressed. The probe's declared
    /// defaults and the SpaceMouse window's field defaults are the same
    /// numbers, READ from both files — a checker that retypes the number it
    /// checks passes the day somebody changes one and forgets the other.
    #[test]
    fn the_defaults_are_the_windows() {
        let window = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../../POD.THIN/OS/SpaceMouse/settings/space-mouse-settings.js"
        );
        let Ok(text) = std::fs::read_to_string(window) else {
            // Loud, not silent: a skipped gate that reads green is how a
            // checker proves nothing. The window lives in another pod.
            eprintln!("⚠️  SKIPPED the_defaults_are_the_windows: {window} is not in this checkout");
            return;
        };
        let declared = defaults().defaults;
        let fields = window_defaults(&text);
        let pacing: Vec<&String> = fields.keys().filter(|k| k.starts_with("pacing.")).collect();
        let ours: Vec<String> = declared["pacing"]
            .as_object()
            .unwrap()
            .keys()
            .map(|k| format!("pacing.{k}"))
            .collect();
        let mut theirs: Vec<String> = pacing.iter().map(|k| k.to_string()).collect();
        theirs.sort();
        let mut ours_sorted = ours.clone();
        ours_sorted.sort();
        assert_eq!(
            ours_sorted, theirs,
            "the probe and the window declare different pacing fields"
        );
        for key in ours.iter().chain(
            [
                "buttons.repeat_ms".to_string(),
                "transport.grab".to_string(),
            ]
            .iter(),
        ) {
            let (group, leaf) = key.split_once('.').unwrap();
            let mine = &declared[group][leaf];
            let window_value = fields
                .get(key)
                .unwrap_or_else(|| panic!("the window has no {key}"));
            let same = match (number(Some(mine)), number(Some(window_value))) {
                (Some(a), Some(b)) if !mine.is_string() => a == b,
                _ => mine == window_value,
            };
            assert!(same, "{key}: probe {mine}, window {window_value}");
        }
        // The one number with an argument behind it (PLAN-694.01).
        assert!(
            number_or(&declared["pacing"], "heartbeat_s", 0.0) > 0.0,
            "heartbeat_s is zero"
        );
    }

    /// `key: 'group.leaf'` → its `default:`, as the JS writes it.
    fn window_defaults(text: &str) -> std::collections::BTreeMap<String, Value> {
        let mut out = std::collections::BTreeMap::new();
        for chunk in text.split("{ key: '").skip(1) {
            let Some((key, body)) = chunk.split_once('\'') else {
                continue;
            };
            let body = body.split("{ key:").next().unwrap_or(body);
            let Some(after) = body.split_once("default:").map(|(_, a)| a.trim_start()) else {
                continue;
            };
            let value = if let Some(rest) = after.strip_prefix('\'') {
                json!(rest.split('\'').next().unwrap_or(""))
            } else {
                let token: String = after
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-')
                    .collect();
                match token.as_str() {
                    "true" => json!(true),
                    "false" => json!(false),
                    t => t.parse::<f64>().map(|f| json!(f)).unwrap_or(Value::Null),
                }
            };
            out.insert(key.to_string(), value);
        }
        out
    }
}
