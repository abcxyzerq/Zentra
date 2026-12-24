//! `src/local/` holds indicators that lie only on the owner's computer, outside git.
//! `ZENTRA_PUBLIC` leaves them out of a build that others get.
fn main() {
    println!("cargo:rustc-check-cfg=cfg(local_indicators)");
    println!("cargo:rerun-if-env-changed=ZENTRA_PUBLIC");
    println!("cargo:rerun-if-changed=src/local");
    if std::env::var_os("ZENTRA_PUBLIC").is_none() && std::path::Path::new("src/local/mod.rs").is_file() {
        println!("cargo:rustc-cfg=local_indicators");
    }
}
