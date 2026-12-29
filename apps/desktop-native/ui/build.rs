fn main() {
    // One look on every system; the system's own dialogs and menus stay its own.
    let look = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("app.slint", look).expect("the interface should compile");
}
