use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

fn mime_for(path: &Path) -> &'static str {
    match path.extension().and_then(|s| s.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ttf" => "font/ttf",
        "woff2" => "font/woff2",
        "json" => "application/json",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn collect_assets(dist_root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            println!("cargo:rerun-if-changed={}", path.display());
            collect_assets(dist_root, &path, out);
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(dist_root) {
                let web_path = format!("/{}", rel.to_string_lossy().replace('\\', "/"));
                println!("cargo:rerun-if-changed={}", path.display());
                out.push((web_path, path));
            }
        }
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dist_dir = manifest_dir.join("../../dist");
    let web_html = dist_dir.join("web.html");
    let assets_dir = dist_dir.join("assets");

    println!("cargo:rerun-if-changed={}", dist_dir.display());
    println!("cargo:rerun-if-changed={}", web_html.display());
    println!("cargo:rerun-if-changed={}", assets_dir.display());

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let generated = out_dir.join("embedded_web.rs");
    let mut file = fs::File::create(&generated).expect("create embedded_web.rs");

    if !web_html.is_file() {
        writeln!(
            file,
            "pub const HAS_EMBEDDED_WEB: bool = false;\n\
             pub fn embedded_asset(_path: &str) -> Option<(&'static [u8], &'static str)> {{ None }}"
        )
        .unwrap();
        return;
    }

    let mut entries = vec![("/web.html".to_string(), web_html)];
    collect_assets(&dist_dir, &assets_dir, &mut entries);

    writeln!(file, "pub const HAS_EMBEDDED_WEB: bool = true;").unwrap();
    writeln!(
        file,
        "pub fn embedded_asset(path: &str) -> Option<(&'static [u8], &'static str)> {{"
    )
    .unwrap();
    writeln!(file, "    match path {{").unwrap();
    for (web_path, disk_path) in entries {
        let canonical = fs::canonicalize(&disk_path).unwrap_or(disk_path);
        let mime = mime_for(&canonical);
        writeln!(
            file,
            "        {web_path:?} => Some((include_bytes!({:?}), {mime:?})),",
            canonical.to_string_lossy()
        )
        .unwrap();
    }
    writeln!(file, "        _ => None,").unwrap();
    writeln!(file, "    }}").unwrap();
    writeln!(file, "}}").unwrap();
}
