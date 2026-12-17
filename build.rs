// SPDX-License-Identifier: GPL-2.0-or-later
//! What day-build does before this project compiles: today, the typed `res::` constants
//! generated from `resource/` (https://daybrite.dev/docs/resources).
fn main() {
    // Older releases of the speech part report completion only. A part that also
    // provides native boundary callbacks advertises that API through Cargo links metadata.
    println!("cargo::rustc-check-cfg=cfg(stanza_speech_boundaries)");
    if std::env::var_os("DEP_DAY_PART_SPEECH_BOUNDARIES").is_some() {
        println!("cargo::rustc-cfg=stanza_speech_boundaries");
    }
    println!("cargo::rustc-check-cfg=cfg(stanza_speech_rate)");
    if std::env::var_os("DEP_DAY_PART_SPEECH_RATE").is_some() {
        println!("cargo::rustc-cfg=stanza_speech_rate");
    }
    println!("cargo:rerun-if-env-changed=STANZA_STOREFRONT");
    let storefront = std::env::var("STANZA_STOREFRONT").unwrap_or_else(|_| {
        match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
            Ok("android") => "google-play".into(),
            Ok("ios") => "apple-app-store".into(),
            _ => "unrestricted".into(),
        }
    });
    assert!(
        matches!(
            storefront.as_str(),
            "google-play" | "apple-app-store" | "unrestricted"
        ),
        "STANZA_STOREFRONT must be google-play, apple-app-store, or unrestricted"
    );
    println!("cargo:rustc-env=STANZA_STOREFRONT={storefront}");
    println!("cargo:rerun-if-env-changed=STANZA_CATALOG_CONFIG_URL");
    day_build::prebuild_project().expect("day-build: prebuild");
}
