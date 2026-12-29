fn main() {
    // One look on every system; the system's own dialogs and menus stay its own.
    let look = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    // Tests look things up on the screen by their names, which only a plain debug build keeps.
    let plain = std::env::var("OPT_LEVEL").is_ok_and(|level| level == "0");
    let look = if plain { look.with_debug_info(true) } else { look };
    slint_build::compile_with_config("app.slint", look).expect("the interface should compile");
}
