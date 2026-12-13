//! Embeds the cantera icon in the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/cantera.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/cantera.ico")
        .compile()
        .expect("embed the icon");
}
