"""Build the published v1.0.0 engine, seed a real old profile without a `guide` key,
then open that database in the new debug WebView2 app (3B upgrade acceptance).

Run after a debug custom-protocol build, with the project build environment set.
The legacy engine uses a space-free target directory (override with SIFT_LEGACY_TARGET_DIR).
"""
import io
import json
import os
import sqlite3
import subprocess
import tempfile
import zipfile
from pathlib import Path

from desktop import ROOT, capture, open_test
from playwright.sync_api import expect, sync_playwright

V100 = subprocess.check_output(["git", "rev-parse", "v1.0.0"], cwd=ROOT, text=True).strip()
LEGACY_TARGET = os.environ.get("SIFT_LEGACY_TARGET_DIR") or str(Path(tempfile.gettempdir()) / "sift-legacy-100-target")
FIXTURE = r"""
#[test]
fn seed_sift_guide_upgrade() {
    let root=std::path::PathBuf::from(std::env::var_os("SIFT_GUIDE_UPGRADE_ROOT").unwrap());
    let d=root.join("模拟用户");
    fs::create_dir(root.join("profile")).unwrap();
    lab::init_dirs(&d).unwrap();
    let src=d.join("下载");
    fs::write(src.join("升级归档.txt"),"legacy history").unwrap();
    fs::write(src.join("留在下载.txt"),"stay").unwrap();
    let mut app=Engine::open(&root.join("profile/sift.sqlite3"),Some(d)).unwrap();
    start(&mut app,|c|{c.read_content=false;c.smart_names=false;c.use_history=false;c.reduce_motion=true;c.grace_secs=60;});
    let mut ids=vec![];
    for item in app.scan(0).unwrap().items{
        if item.name=="升级归档.txt" { ids.push(item.id); }
    }
    assert_eq!(ids.len(),1);
    assert_eq!(app.commit(&ids,false).unwrap().done,1);
    let mut config=app.active.clone().unwrap().config;
    config.grace_secs=300;
    app.save_draft(Draft{step:3,config}).unwrap();
}
"""


def seed(root):
    archive = subprocess.check_output(["git", "archive", "--format=zip", V100], cwd=ROOT)
    legacy = root / "source"
    with zipfile.ZipFile(io.BytesIO(archive)) as source:
        source.extractall(legacy)
    with (legacy / "src-tauri/src/tests.rs").open("a", encoding="utf-8") as f:
        f.write(FIXTURE)
    env = dict(
        os.environ,
        SIFT_GUIDE_UPGRADE_ROOT=str(root),
        CARGO_TARGET_DIR=LEGACY_TARGET,
    )
    subprocess.run(
        [
            "cargo",
            "test",
            "--locked",
            "--lib",
            "--manifest-path",
            "src-tauri/Cargo.toml",
            "seed_sift_guide_upgrade",
        ],
        env=env,
        cwd=legacy,
        check=True,
    )
    db = root / "profile/sift.sqlite3"
    assert db.is_file(), db
    with sqlite3.connect(db) as cx:
        keys = {r[0] for r in cx.execute("SELECT k FROM kv")}
        assert "guide" not in keys, keys
        assert "draft" in keys, keys
        rows = [json.loads(r[0])["entry"] for r in cx.execute("SELECT data FROM journal")]
        moved = [r for r in rows if r["status"] == "moved"]
        assert len(moved) >= 1, rows
        draft = json.loads(cx.execute("SELECT data FROM kv WHERE k='draft'").fetchone()[0])
        assert draft["step"] == 3 and draft["config"]["graceSecs"] == 300, draft
    return moved[0]


def state(page):
    return page.evaluate("() => window.__TAURI_INTERNALS__.invoke('request',{req:{op:'state'}})")


def close(proc, browser, p):
    try:
        p.evaluate("() => { window.__TAURI_INTERNALS__.invoke('request',{req:{op:'exit'}}).catch(()=>{}); }")
        proc.wait(timeout=5)
    except Exception:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=6)
    try:
        browser.close()
    except Exception:
        pass


def verify(root, chromium, item, log):
    src, dst = Path(item["source"]), Path(item["destination"])
    errors = []
    proc, browser, p = open_test(root, chromium)
    p.on("pageerror", lambda e: errors.append(e.stack))
    button = lambda label: p.get_by_role("button", name=label, exact=True).first
    try:
        s = state(p)
        assert s["active"] and not s["lab"], s
        assert s["draft"]["step"] == 3 and s["draft"]["config"]["graceSecs"] == 300, s["draft"]
        c = s["config"]
        assert c["graceSecs"] == 60 and c["reduceMotion"], c
        assert not any(c[k] for k in ("readContent", "smartNames", "useHistory",
                                     "keepIndex", "autoIndex", "mediaTags")), c
        assert s["entries"] and all(e["status"] == "moved" for e in s["entries"]), s["entries"]
        g = s["guide"]
        assert g["legacy"] is True and g["dismissed"] is True and g["status"] == "not_started", g
        assert not g["skipped"] and not g["completed"], g
        expect(p.locator("main[data-guide-step]")).to_have_count(0)
        assert dst.read_text(encoding="utf-8") == "legacy history"
        assert not src.exists()
        assert (src.parent / "留在下载.txt").read_text(encoding="utf-8") == "stay"
        log.append(f"first open: active={s['active']} guide={g} draftStep={s['draft']['step']} entries={len(s['entries'])}")
        capture(p, "96-guide-upgrade-real-old")
    finally:
        close(proc, browser, p)
    with sqlite3.connect(root / "profile/sift.sqlite3") as cx:
        row = cx.execute("SELECT data FROM kv WHERE k='guide'").fetchone()
        assert row, "guide key should be created lazily on first open"
        saved = json.loads(row[0])
        assert saved["legacy"] is True and saved["status"] == "not_started", saved
        log.append(f"migrated guide kv: {saved}")

    # Restart once: the upgraded profile must stay quiet.
    proc, browser, p = open_test(root, chromium)
    p.on("pageerror", lambda e: errors.append(e.stack))
    button = lambda label: p.get_by_role("button", name=label, exact=True).first
    try:
        expect(button("预览已有文件")).to_be_visible(timeout=13000)
        expect(p.locator("main[data-guide-step]")).to_have_count(0)
        s = state(p)
        assert s["guide"]["legacy"] is True and s["guide"]["dismissed"] is True, s["guide"]
        assert s["guide"]["status"] == "not_started", s["guide"]
        assert s["draft"]["step"] == 3 and s["draft"]["config"]["graceSecs"] == 300
        assert dst.read_text(encoding="utf-8") == "legacy history" and not src.exists()
        log.append("restart: guide stays quiet, draft and history unchanged")
        # The old archive record is still undoable and restores the original name/place.
        button("撤销上次归档").click()
        expect(p.get_by_role("dialog")).to_contain_text("撤销 1 项")
        button("确认撤销").click()
        expect(p.locator(".toast")).to_contain_text("已恢复 1 项", timeout=12000)
        assert src.read_text(encoding="utf-8") == "legacy history" and not dst.exists()
        s = state(p)
        assert s["entries"][0]["status"] == "undone", s["entries"]
        assert (src.parent / "留在下载.txt").read_text(encoding="utf-8") == "stay"
        log.append("undo old record: restored original name/place")
        # Re-open from Settings > Preferences: guide appears, auth and history stay unchanged.
        button("设置").click()
        button("偏好").click()
        expect(p.locator(".guide-pref")).to_contain_text("已关闭")
        before = state(p)
        button("重新打开引导").click()
        expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step", "restored", timeout=13000)
        expect(p.locator("main[data-guide-step]")).to_contain_text("已恢复到「下载」")
        after = state(p)
        assert after["guide"]["legacy"] is False and after["guide"]["dismissed"] is False, after["guide"]
        assert after["guide"]["status"] == "not_started", after["guide"]
        assert after["config"] == before["config"], (after["config"], before["config"])
        assert after["entries"] == before["entries"]
        assert after["draft"] == before["draft"]
        assert src.read_text(encoding="utf-8") == "legacy history" and not dst.exists()
        log.append("reopen from settings: guide restored step shown; config/history/draft unchanged")
        capture(p, "97-guide-upgrade-real-reopened")
        assert not errors, errors
    except Exception:
        capture(p, "guide-upgrade-failure")
        raise
    finally:
        close(proc, browser, p)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="SiftGuideUpgrade-", ignore_cleanup_errors=True) as tmp:
        root = Path(tmp)
        log = []
        record = seed(root)
        with sync_playwright() as pw:
            verify(root, pw.chromium, record, log)
        for line in log:
            print(line)
        print(f"PASS v1.0.0 real profile upgrade (guide absent -> legacy quiet -> undo -> reopen) sha={V100}")
