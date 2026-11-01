// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
apk_plugin_runner::main!(
    token = "spacenavigator",
    lib = apkaudio_spacenavigator,
    run = [run_agent],
    // ROAD-3478: compiled in; loopback telemetry on 127.0.0.1:8218 — `running`
    // until the puck sends an evdev event, `serving` after.
    manifest = "agent.toml"
);
