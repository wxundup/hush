use std::{env, fs, path::{Path, PathBuf}};

/// The noise models need Microsoft's C++ runtime, and a fresh Windows does not have it. Ships the copy that comes with the build tools.
fn runtime() {
    let subs = |p: &Path| fs::read_dir(p).map(|d| d.flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default();
    let mut found: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).flat_map(|p| subs(&Path::new(&p).join("Microsoft Visual Studio")))
        .flat_map(|year| subs(&year)).flat_map(|edition| subs(&edition.join("VC/Redist/MSVC"))).flat_map(|version| subs(&version.join("x64")))
        .filter(|p| p.to_string_lossy().ends_with(".CRT") && p.join("msvcp140.dll").exists()).collect();
    found.sort_by_key(|p| p.file_name().map(|n| n.to_owned()));
    let from = found.pop().expect("Install the Visual Studio C++ build tools. Hush ships their runtime.");
    fs::create_dir_all("runtime").unwrap();
    for n in ["msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll"] {
        let (a, b) = (fs::read(from.join(n)).unwrap(), Path::new("runtime").join(n));
        if fs::read(&b).ok().as_ref() != Some(&a) { fs::write(b, a).unwrap(); }
    }
}
/// Runs the camera models on any graphics card. Windows has its own copy, but on older versions it is too old.
fn directml() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()); let from = out.ancestors().map(|p| p.join("DirectML.dll")).find(|p| p.exists()).expect("The ort crate should have put DirectML.dll in the target folder.");
    let to = Path::new("runtime/DirectML.dll"); if fs::metadata(to).map(|m| m.len()).ok() != fs::metadata(&from).map(|m| m.len()).ok() { fs::copy(&from, to).unwrap(); }
}
fn main() { runtime(); directml(); tauri_build::build() }
