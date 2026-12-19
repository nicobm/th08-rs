//! Build script: version line (TH08_VERSION / TH08_CHANNEL / TH08_RELEASE_TAG).

fn main() {
    println!("cargo:rerun-if-env-changed=TH08_VERSION");
    println!("cargo:rerun-if-env-changed=TH08_CHANNEL");
    println!("cargo:rerun-if-env-changed=TH08_RELEASE_TAG");
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let version = env("TH08_VERSION")
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").expect("cargo sets it"));
    println!("cargo:rustc-env=TH08_VERSION={version}");
    println!(
        "cargo:rustc-env=TH08_CHANNEL={}",
        env("TH08_CHANNEL").unwrap_or_default()
    );
    println!(
        "cargo:rustc-env=TH08_RELEASE_TAG={}",
        env("TH08_RELEASE_TAG").unwrap_or_default()
    );
}
