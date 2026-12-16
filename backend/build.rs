use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PLACEHOLDER_CURRICULUM: &str = r#"{"concepts":[{"id":"placeholder","lessonId":"lesson-placeholder"}],"lessons":[{"id":"lesson-placeholder","conceptId":"placeholder","title":"Placeholder","objective":"Placeholder","examples":[],"explanation":[],"rules":[],"contrasts":[],"activities":[{"id":"act-1","dimension":"recognition","type":"choice","prompt":"p1","explanation":"e1","options":["a","b","c"],"answer":0},{"id":"act-2","dimension":"understanding","type":"choice","prompt":"p2","explanation":"e2","options":["a","b","c"],"answer":0},{"id":"act-3","dimension":"construction","type":"input","prompt":"p3","explanation":"e3","answers":["a"],"hint":"h"},{"id":"act-4","dimension":"application","type":"apply","prompt":"p4","explanation":"e4","checklist":["c1","c2","c3"],"modelAnswer":"m"}]}]}"#;

fn collect_files(root: &Path, current: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(current) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|d| d.path())).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_files(root, &path, out);
        } else if path.is_file()
            && let Ok(rel) = path.strip_prefix(root)
        {
            let web_path = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            if !web_path.is_empty() {
                out.push((web_path, path));
            }
        }
    }
}

fn main() {
    println!("cargo:rerun-if-env-changed=LINGOLEVEL_BUILD_COMMIT");
    println!("cargo:rerun-if-env-changed=LINGOLEVEL_ALLOW_EMPTY_DIST");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .expect("backend directory lives inside repository root");

    let git_dir = repo_root.join(".git");
    let git_head = git_dir.join("HEAD");
    if git_head.exists() {
        println!("cargo:rerun-if-changed={}", git_head.display());
        if let Ok(head_raw) = fs::read_to_string(&git_head)
            && let Some(rel_ref) = head_raw.trim().strip_prefix("ref: ")
        {
            println!("cargo:rerun-if-changed={}", git_dir.join(rel_ref).display());
        }
        let packed = git_dir.join("packed-refs");
        if packed.exists() {
            println!("cargo:rerun-if-changed={}", packed.display());
        }
    }

    let dist_dir = repo_root.join("dist");
    let index_html = dist_dir.join("index.html");
    let curriculum_file = manifest_dir.join("generated").join("curriculum.json");

    println!("cargo:rerun-if-changed={}", dist_dir.display());
    println!("cargo:rerun-if-changed={}", curriculum_file.display());

    let profile = env::var("PROFILE").unwrap_or_default();
    let allow_empty = env::var("LINGOLEVEL_ALLOW_EMPTY_DIST").ok().as_deref() == Some("1");

    if profile == "release" && !allow_empty && (!index_html.is_file() || !curriculum_file.is_file())
    {
        panic!(
            "Release build requires prebuilt frontend assets (`dist/index.html`) and exported curriculum (`backend/generated/curriculum.json`). Run `npm ci && npm run build` first (or set LINGOLEVEL_ALLOW_EMPTY_DIST=1 to bypass)."
        );
    }

    let commit = env::var("LINGOLEVEL_BUILD_COMMIT")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            Command::new("git")
                .current_dir(repo_root)
                .args(["rev-parse", "--short=8", "HEAD"])
                .output()
                .ok()
                .filter(|out| out.status.success())
                .and_then(|out| String::from_utf8(out.stdout).ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "unknown".to_string());

    println!("cargo:rustc-env=LINGOLEVEL_BUILD_COMMIT={commit}");

    let mut files = Vec::new();
    if dist_dir.is_dir() {
        collect_files(&dist_dir, &dist_dir, &mut files);
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut generated = String::new();
    if curriculum_file.is_file() {
        let abs = fs::canonicalize(&curriculum_file).unwrap_or(curriculum_file);
        let _ = writeln!(
            generated,
            "pub const CURRICULUM_JSON: &str = include_str!({:?});",
            abs.to_string_lossy()
        );
    } else {
        let _ = writeln!(
            generated,
            "pub const CURRICULUM_JSON: &str = {PLACEHOLDER_CURRICULUM:?};"
        );
    }

    generated.push_str("pub static EMBEDDED_DIST: &[(&str, &[u8])] = &[\n");
    for (web_path, disk_path) in &files {
        let abs = fs::canonicalize(disk_path).unwrap_or_else(|_| disk_path.clone());
        let _ = writeln!(
            generated,
            "    ({web_path:?}, include_bytes!({:?})),",
            abs.to_string_lossy()
        );
    }
    generated.push_str("];\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out_dir.join("embedded.rs"), generated).expect("write embedded.rs");
}
