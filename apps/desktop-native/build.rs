// Picks which Kontinue this build talks to.
// Everything in these files is public: addresses and Clerk's publishable key.

use std::{env, fs};

const KEYS: [&str; 3] = ["CLERK_PUBLISHABLE_KEY", "CONVEX_URL", "WEB_APP_URL"];

fn main() {
    // macOS reads why the app wants the microphone from here when it runs outside
    // a bundle, and stops an app that asks without saying.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=Info.plist");
        println!("cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,__info_plist,{}/Info.plist", env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    }
    let file = if env::var("PROFILE").as_deref() == Ok("release") { ".env.production" } else { ".env.development" };
    println!("cargo:rerun-if-changed={file}");
    let text = fs::read_to_string(file).unwrap_or_default();
    for key in KEYS {
        println!("cargo:rerun-if-env-changed=KONTINUE_{key}");
        let saved = || text.lines().find_map(|line| line.strip_prefix(&format!("VITE_{key}="))).map(|value| value.trim().to_string());
        let value = env::var(format!("KONTINUE_{key}")).ok().or_else(saved).unwrap_or_default();
        println!("cargo:rustc-env=KONTINUE_{key}={}", value.trim_end_matches('/'));
    }
}
