//! Embeds the cantera icon in the Windows executable.

fn main() {
    println!("cargo:rerun-if-changed=../cantera-gui/assets/cantera.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("../cantera-gui/assets/cantera.ico")
        .compile()
        .expect("embed the icon");
}
