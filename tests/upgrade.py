"""Build the published v0.1.1 engine and open its real database in the new WebView2 app.

Run after a debug custom-protocol build, with the MSVC environment set. Both
versions use disposable profiles. No installed copy of Sift is launched.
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

V011 = "1692f953555173587e773b294d0aca28533a2b52"
FIXTURE = r"""
#[test]
fn seed_sift_legacy_upgrade() {
    let root=std::path::PathBuf::from(std::env::var_os("SIFT_LEGACY_ROOT").unwrap());
    let d=root.join("模拟用户");
    fs::create_dir(root.join("profile")).unwrap();
    lab::init_dirs(&d).unwrap();
    let src=d.join("下载");
    fs::write(src.join("留在下载.txt"),"stay").unwrap();
    fs::write(src.join("研究笔记.txt"),"paper").unwrap();
    fs::write(src.join("项目报告.txt"),"report").unwrap();
    let mut app=Engine::open(&root.join("profile/sift.sqlite3"),Some(d)).unwrap();
    start(&mut app,|c|{c.read_content=false;c.smart_names=false;c.reduce_motion=true;c.grace_secs=60;});
    let mut ids=vec![];
    for item in app.scan(0).unwrap().items{
        if item.name=="留在下载.txt" {app.keep(&[item.id],true).unwrap();}
        else {ids.push(item.id);}
    }
    assert_eq!(app.commit(&ids,false).unwrap().done,2);
    let mut config=app.active.clone().unwrap().config;
    config.grace_secs=300;
    app.save_draft(Draft{step:3,config}).unwrap();
}
"""


def seed(root):
    archive = subprocess.check_output(["git", "archive", "--format=zip", V011], cwd=ROOT)
    legacy = root / "source"
    with zipfile.ZipFile(io.BytesIO(archive)) as source:
        source.extractall(legacy)
    with (legacy / "src-tauri/src/tests.rs").open("a", encoding="utf-8") as f:
        f.write(FIXTURE)
    env = dict(os.environ, SIFT_LEGACY_ROOT=str(root),
               CARGO_TARGET_DIR=str(ROOT / "src-tauri/target"))
    subprocess.run(["cargo", "test", "--offline", "--locked", "--lib",
                    "--manifest-path", "src-tauri/Cargo.toml", "seed_sift_legacy_upgrade"],
                   env=env, cwd=legacy, check=True)
    db = root / "profile/sift.sqlite3"
    assert db.is_file()
    with sqlite3.connect(db) as cx:
        rows = [json.loads(r[0])["entry"] for r in cx.execute("SELECT data FROM journal")]
        assert len(rows) == 2
        item = next(r for r in rows if r["source"].endswith("研究笔记.txt"))
        # Reproduce an interruption where another file has since taken the old name.
        cx.execute("""UPDATE journal SET status='prepared',
                   data=json_set(data,'$.entry.status','prepared') WHERE id=?""", (item["id"],))
    cx.close()
    Path(item["source"]).write_text("other", encoding="utf-8")
    return item


def state(page):
    return page.evaluate("() => window.__TAURI_INTERNALS__.invoke('request',{req:{op:'state'}})")


def verify(root, chromium, item, reopened):
    proc, browser, p = open_test(root, chromium)
    errors = []
    p.on("pageerror", lambda e: errors.append(e.stack))
    button = lambda label: p.get_by_role("button", name=label, exact=True).first
    try:
        s = state(p)
        assert s["active"] and s["paused"] and not s["lab"]
        assert s["draft"]["step"] == 3 and s["draft"]["config"]["graceSecs"] == 300
        c = s["config"]
        assert c["graceSecs"] == 60 and c["reduceMotion"]
        assert not any(c[k] for k in ("readContent", "smartNames", "useHistory",
                                     "keepIndex", "autoIndex", "mediaTags"))
        assert len(s["entries"]) == 2
        src, dst = Path(item["source"]), Path(item["destination"])
        if reopened:
            assert sorted(e["status"] for e in s["entries"]) == ["moved", "undone"]
            assert src.read_text() == "paper" and (root / "保留副本.txt").read_text() == "other"
            assert not dst.exists()
            scan = p.evaluate("() => window.__TAURI_INTERNALS__.invoke('request',{req:{op:'scan',limit:0}})")
            held = next(i for i in scan["items"] if i["name"] == "留在下载.txt")
            assert held["state"] == "held"
            assert (src.parent / "留在下载.txt").read_text() == "stay"
        else:
            assert sorted(e["status"] for e in s["entries"]) == ["conflict", "moved"]
            expect(p.locator(".live-caption")).to_contain_text("待复核")
            button("核对记录").click()
            expect(p.locator(".history-grid.file-line")).to_have_count(1)
            button("查看记录详情").click()
            button("重新核对两端").click()
            expect(p.get_by_text("仍无法确认唯一位置，已保留两端文件", exact=True)).to_be_visible()
            assert src.read_text() == "other" and dst.read_text() == "paper"
            capture(p, "57-recovery")
            src.rename(root / "保留副本.txt")
            button("重新核对两端").click()
            expect(button("撤销此项")).to_be_visible()
            after_recheck = state(p)
            assert after_recheck["paused"] and after_recheck["autoSort"]["halt"]["kind"] == "paused"
            assert not any(a["id"]=="conflicts" for a in after_recheck["autoSort"]["focus"]["actions"])
            assert not src.exists() and dst.read_text() == "paper"
            button("撤销此项").click()
            button("确认撤销").click()
            expect(p.locator(".state.undone")).to_have_count(1)
            assert src.read_text() == "paper" and not dst.exists()
            assert state(p)["paused"]
        assert not errors, errors
    except Exception:
        capture(p, "upgrade-failure")
        raise
    finally:
        try:
            p.evaluate("() => { window.__TAURI_INTERNALS__.invoke('request',{req:{op:'exit'}}).catch(()=>{}); }")
            proc.wait(timeout=5)
        except Exception:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=6)
        browser.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="SiftUpgrade-", ignore_cleanup_errors=True) as tmp:
        lab = Path(tmp)
        record = seed(lab)
        with sync_playwright() as pw:
            verify(lab, pw.chromium, record, False)
            verify(lab, pw.chromium, record, True)
        print("PASS v0.1.1 upgrade, privacy defaults, hold, draft, conflict, recheck, undo and restart")
