"""Stage and verify both Windows builds, two recordings and the optional GLM pack.

This only prepares local files. It never creates a tag or contacts a hosting
service. The manifest is also part of the tagged source and the CNB mirror.
"""
import hashlib
import json
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

from archives import ROOT, VERSION, DEST, checksum, make_source, write_checksums, main as archives

OUT = ROOT / ".local" / f"publish-{VERSION}"
NOTES = ROOT / "docs/releases" / VERSION
PACK = DEST / "Sift-GLM-OCR"
MODEL = OUT / f"Sift-GLM-OCR-{VERSION}-Q8-CPU.zip"


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def media(path):
    data = json.loads(subprocess.check_output([
        "ffprobe", "-loglevel", "error", "-of", "json", "-show_streams",
        "-show_format", str(path)
    ]))
    require(len(data["streams"]) == 1, f"Expected one silent video stream in {path}")
    stream = data["streams"][0]
    require(stream["codec_name"] == "h264" and stream["width"] >= 900
            and float(data["format"]["duration"]) > 5, f"Invalid demo {path}")
    subprocess.run(["ffmpeg", "-v", "error", "-xerror", "-i", str(path),
                    "-f", "null", "-"], check=True)
    print(path.name, round(float(data["format"]["duration"]), 1), "s", flush=True)


def model():
    names = {line.split("\t")[-1] for line in
             (ROOT / "src-tauri/models/vision-b3.tsv").read_text("utf-8").splitlines() if line}
    names.update({"LICENSE-llama.cpp.txt", "LICENSE-GLM-OCR.txt", "LICENSE-LLVM-OpenMP",
                  "LICENSE-Sift.txt", "LICENSE-Sift-NOTICE.txt", "README.md"})
    require(set(p.name for p in PACK.iterdir()) == names, "Unexpected model directory contents")
    for name in names:
        p = PACK / name
        require(p.is_file() and not p.is_symlink() and p.resolve().parent == PACK.resolve()
                and p.stat().st_size > 0, f"Invalid model component {name}")
    # Reuse the large archive only when every member still matches the build.
    def verified(path):
        with zipfile.ZipFile(path) as z:
            expected = {"Sift-GLM-OCR/" + name for name in names}
            if set(z.namelist()) != expected or len(z.namelist()) != len(expected):
                return False
            for entry in z.namelist():
                with z.open(entry) as item:
                    if hashlib.file_digest(item, "sha256").hexdigest() != checksum(DEST / entry):
                        return False
        return True

    if not MODEL.exists() or not verified(MODEL):
        temp = MODEL.with_suffix(".zip.part")
        with zipfile.ZipFile(temp, "w", zipfile.ZIP_DEFLATED, compresslevel=6) as z:
            for name in sorted(names):
                z.write(PACK / name, "Sift-GLM-OCR/" + name)
        require(verified(temp), "GLM archive verification failed")
        temp.replace(MODEL)
    print("Verified model and notices", len(names), "files", flush=True)


def stage():
    require((NOTES / "README.md").is_file(), "Write release notes before staging")
    OUT.mkdir(exist_ok=True, parents=True)
    if sys.argv[1:] == ["--model-only"]:
        model()
        return
    require(not sys.argv[1:], "Usage: python scripts/stage-release.py [--model-only]")
    for edition in (DEST, DEST / "Lite"):
        shutil.copyfile(ROOT / "docs/使用说明.md", edition / "使用说明.md")
    archives()
    sources = {}
    for lite in (False, True):
        base = DEST / "Lite" if lite else DEST
        flavor = "-Lite" if lite else ""
        prefix = f"Sift-{VERSION}{flavor}-Windows-x64-"
        sources[prefix + "portable.zip"] = base / f"拾序-Sift-{VERSION}{flavor}-免安装.zip"
        sources[prefix + "setup.exe"] = base / f"拾序-Sift-{VERSION}-x64-setup.exe"
    for slug, label in (("auto-sort", "自动归档与撤销"), ("group-review", "分组校验与撤销")):
        demo = DEST / f"拾序-{label}.mp4"
        media(demo)
        sources[f"Sift-{VERSION}-{slug}.mp4"] = demo
    for name, source in sources.items():
        target = OUT / name
        require(source.is_file() and source.stat().st_size > 0 and not target.is_symlink(), name)
        shutil.copyfile(source, target)
        require(checksum(target) == checksum(source), f"Copy failed for {name}")
    model()
    # The application pins the exact release archive. Changing its timestamps
    # changes its digest, even when every extracted file is identical.
    installer = (ROOT / "src-tauri/src/model_install.rs").read_text("utf-8")
    require(f'const SHA: &str = "{checksum(MODEL)}";' in installer, "Update the model pin and rebuild both editions before publication")
    require(f"const LENGTH: u64 = {MODEL.stat().st_size:_};" in installer, "Model archive length differs from the installer")
    paths = [OUT / name for name in sources] + [MODEL]
    require(set(OUT.iterdir()) - {OUT / "SHA256SUMS.txt"} == set(paths), "Unexpected staged files")
    manifest = "".join(f"{checksum(p)}  {p.name}\n" for p in paths).encode("ascii")
    for folder in (OUT, NOTES):
        (folder / "SHA256SUMS.txt").write_bytes(manifest)
    subprocess.run(["node", "scripts/mirror-release.mjs", "check"], cwd=ROOT, check=True)
    # Include the final checksum manifest in the local source archive as well.
    make_source()
    write_checksums()
    print(f"Ready to publish {len(paths) + 1} files in {OUT}")


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    stage()
