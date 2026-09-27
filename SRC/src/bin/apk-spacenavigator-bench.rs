// Part of the APK.audio project — http://APK.audio — made by Anthony Kuzub
// MIT Licence. Free, for everyone, for ever. Full text in LICENSE at the root.
//! `apk-spacenavigator-bench find | version | confirm-sense [/dev/input/eventN]`
//! — the puck on the bench, without the bus. See `apkaudio_spacenavigator::bench`.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let tunables = match apkaudio_spacenavigator::settings::Tunables::load() {
        Ok(t) => t,
        Err(why) => {
            eprintln!("🛑 {why}");
            std::process::exit(2);
        }
    };
    let code = match args.first().map(String::as_str) {
        Some("find") => apkaudio_spacenavigator::bench::find(&tunables),
        Some("version") => apkaudio_spacenavigator::bench::version(),
        Some("confirm-sense") => apkaudio_spacenavigator::bench::confirm_sense(
            &tunables,
            args.get(1).map(String::as_str),
        ),
        _ => {
            eprintln!(
                "usage: apk-spacenavigator-bench find | version | confirm-sense [/dev/input/eventN]"
            );
            2
        }
    };
    std::process::exit(code);
}
