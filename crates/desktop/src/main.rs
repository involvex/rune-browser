#![forbid(unsafe_code)]

fn main() {
    // Package is `app`; the lib stem is `rune_browser` for Android `dev.rune.lib_name`.
    rune::run(rune_browser::desktop_spec());
}
