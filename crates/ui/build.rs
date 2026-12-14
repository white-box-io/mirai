fn main() {
    let target_is_msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if target_is_msvc {
        println!("cargo:rustc-link-arg-examples=/STACK:16777216");
    }
}
