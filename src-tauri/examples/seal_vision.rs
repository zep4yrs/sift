//! Build-time manifest generation for an independently verified pack.
use std::{
    env,
    fs::{self, File},
    path::PathBuf,
};
fn main() -> anyhow::Result<()> {
    let dir = PathBuf::from(env::args_os().nth(1).expect("path to verified pack"));
    let mut files = fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<Vec<_>, _>>()?;
    files.sort();
    let mut manifest = String::new();
    for p in files {
        if !matches!(
            p.extension().and_then(|s| s.to_str()),
            Some("exe" | "dll" | "gguf")
        ) {
            continue;
        }
        let mut h = blake3::Hasher::new();
        h.update_reader(File::open(&p)?)?;
        let filename = p.file_name().and_then(|v| v.to_str()).unwrap();
        manifest.push_str(&format!(
            "{}\t{}\t{}\n",
            h.finalize(),
            fs::metadata(&p)?.len(),
            filename
        ));
    }
    anyhow::ensure!(
        manifest.contains("sift-vision.exe")
            && manifest.contains("mmproj-GLM-OCR-Q8_0.gguf")
            && manifest.contains("\tGLM-OCR-Q8_0.gguf"),
        "incomplete pack"
    );
    fs::write(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("models/vision-b3.tsv"),
        manifest,
    )?;
    Ok(())
}
