//! Donne son icône au programme Windows. Rien à faire ailleurs.

fn main() {
    println!("cargo:rerun-if-changed=packaging/windows");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        embed_resource::compile_for(
            "packaging/windows/peripheriques.rc",
            ["peripheriques-linux"],
            embed_resource::NONE,
        )
        .manifest_optional()
        .expect("icône du programme");
    }
}
