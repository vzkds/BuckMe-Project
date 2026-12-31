//! On Windows, gives the executable its icon, name and version.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=../core/Cargo.toml");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // the core crate holds the version of every app
    let manifest = std::fs::read_to_string("../core/Cargo.toml").expect("../core/Cargo.toml is missing");
    let version = manifest.lines().find_map(|l| l.strip_prefix("version = \"")?.split('"').next()).expect("the core crate has no version");
    let packed = version.split('.').fold(0u64, |v, n| v << 16 | n.parse::<u64>().expect("the version looks like 1.0.0")) << 16;

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico").set_language(0x0416);
    for field in ["ProductName", "FileDescription"] {
        res.set(field, "BuckMe");
    }
    res.set("ProductVersion", version).set("FileVersion", version).set("OriginalFilename", "BuckMe.exe").set("InternalName", "BuckMe");
    res.set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed).set_version_info(winresource::VersionInfo::FILEVERSION, packed);
    res.compile().expect("could not add the icon to the executable");
}
