use std::{path::Path, process::Command};

// Only inspect this checkout at build time. An exported source tree may have no
// Git metadata, or live inside an unrelated repository.
fn revision() -> Option<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent()?;
    if !root.join(".git").exists() {
        return None;
    }
    let git = |args: &[&str]| {
        let result = Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .ok()?;
        if !result.status.success() {
            return None;
        }
        Some(String::from_utf8(result.stdout).ok()?.trim().to_owned())
    };
    // Follow both detached CI checkouts and symbolic HEADs, including worktrees.
    let watch = |name: &str| {
        if let Some(file) = git(&["rev-parse", "--git-path", name]) {
            let file = root.join(file);
            if file.is_file() {
                println!("cargo:rerun-if-changed={}", file.display());
            }
        }
    };
    watch("HEAD");
    if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"]) {
        watch(&branch);
        watch("packed-refs");
    }
    let id = git(&["rev-parse", "--verify", "HEAD"])?;
    (matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| id[..12].to_owned())
}

fn main() {
    if let Some(id) = revision() {
        println!("cargo:rustc-env=SIFT_BUILD_REVISION={id}");
    }
    tauri_build::build()
}
