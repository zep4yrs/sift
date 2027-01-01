"""Operate a debug Tauri process with its own disposable profile and local WebView2 session."""
from __future__ import annotations
import argparse, base64, os, re, struct, subprocess, tempfile, time, json, sys, traceback, sqlite3, hashlib, shutil
sys.stdout.reconfigure(encoding="utf-8",errors="replace")
from pathlib import Path
from playwright.sync_api import sync_playwright, expect
ROOT=Path(__file__).resolve().parent.parent
OUT=ROOT/".test-output"
OUT.mkdir(exist_ok=True)
def webview_endpoint(webview):
    """Use only the browser launched in this disposable WebView2 directory."""
    for marker in (webview / "EBWebView" / "DevToolsActivePort", webview / "DevToolsActivePort"):
        try:
            lines = marker.read_text(encoding="ascii").splitlines()
        except (FileNotFoundError, PermissionError):
            continue
        if len(lines) < 2:
            continue  # Browser is still writing its endpoint.
        port, path = lines[:2]
        if (not re.fullmatch(r"[0-9]{1,5}", port) or not 0 < int(port) < 65536 or
                not re.fullmatch(r"/devtools/browser/[0-9a-fA-F-]+", path)):
            raise RuntimeError("Invalid endpoint in the isolated WebView2 directory")
        return f"ws://127.0.0.1:{port}{path}"
    return None


def open_test(root, chrome):
    exe = ROOT / "src-tauri" / "target" / "debug" / "sift.exe"
    # Keep the Sift profile for restart tests, but never reuse an old browser endpoint.
    webview = Path(tempfile.mkdtemp(prefix="webview-", dir=root))
    env = dict(os.environ, SIFT_TEST_HOME=str(root / "profile"), WEBVIEW2_USER_DATA_FOLDER=str(webview),
               WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=(
                   "--remote-debugging-port=0 --remote-debugging-address=127.0.0.1 --no-first-run "
                   "--disable-background-timer-throttling --disable-renderer-backgrounding "
                   "--disable-backgrounding-occluded-windows"))
    with (OUT / "desktop-stderr.log").open("wb") as errors:
        proc = subprocess.Popen([str(exe)], cwd=str(ROOT), env=env, creationflags=subprocess.CREATE_NO_WINDOW,
                                stdout=subprocess.DEVNULL, stderr=errors)
    deadline = time.monotonic() + 45
    try:
        while True:
            if proc.poll() is not None:
                raise RuntimeError(f"Isolated desktop exited during startup (code {proc.returncode}).")
            endpoint = webview_endpoint(webview)
            if endpoint:
                break
            if time.monotonic() >= deadline:
                raise TimeoutError(f"WebView2 did not publish its test endpoint in 45 s "
                                   f"(Sift profile created={(root/'profile').exists()}, "
                                   f"WebView2 started={(webview/'EBWebView').exists()})")
            time.sleep(.1)
        browser = chrome.connect_over_cdp(endpoint, timeout=15000)
        # New pages may start at about:blank. Keep dispatching browser events during navigation.
        session = browser.new_browser_cdp_session()
        try:
            deadline = time.monotonic() + 20
            while True:
                pages = [p for ctx in browser.contexts for p in ctx.pages
                         if p.url.startswith(("http://tauri.localhost/", "https://tauri.localhost/", "tauri://localhost/"))]
                if pages:
                    break
                if time.monotonic() >= deadline:
                    raise TimeoutError("WebView2 started but the Sift page did not load in 20 s")
                session.send("Browser.getVersion")
                time.sleep(.08)
        finally:
            session.detach()
        page = pages[0]
        page.on('pageerror',lambda e:print('PAGE ERROR',e.stack,flush=True))
        page.on('console',lambda m:print(m.type,m.text[:400],flush=True) if m.type=='error' else None)
        page.set_default_timeout(13000)
        page.wait_for_load_state("networkidle")
        return proc, browser, page
    except Exception:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=5)
        if os.environ.get("GITHUB_ACTIONS") == "true":
            tail = (OUT / "desktop-stderr.log").read_text(errors="replace")[-1500:]
            print(re.sub(r"wss?://[^\s]+", "[test endpoint]", tail), flush=True)
        raise


def capture(p,name,delay=500):
    p.wait_for_timeout(delay)
    p.screenshot(path=str(OUT/(name+".png")),animations="allow",scale="css")
    print(name,p.locator("body").inner_text()[:190].replace("\n"," · "),flush=True)

def close_test(proc, browser, p):
    try:
        p.evaluate("() => { window.__TAURI_INTERNALS__.invoke('request', {req:{op:'exit'}}).catch(()=>{}); }")
        proc.wait(timeout=5)
    except Exception:
        if proc.poll() is None:
            proc.terminate(); proc.wait(timeout=6)
    try:
        browser.close()
    except Exception:
        pass
    time.sleep(0.6)


def app_state(p):
    return p.evaluate("() => window.__TAURI_INTERNALS__.invoke('request',{req:{op:'state'}})")


def finish_setup(p, click, button, doc_auto=False, grace="10"):
    click("开始设置")
    click("下一步")  # routes
    if doc_auto:
        sw=p.get_by_role("switch",name="文档按类型自动移动")
        if sw.get_attribute("aria-checked")!="true":
            sw.click()
    click("下一步")  # auto degree
    p.get_by_label("下载后等待时间").select_option(grace)
    click("下一步")  # recognition
    click("下一步")  # samples
    click("确认样例")
    click("开始只读试跑")
    p.get_by_text("已核对范围，同意按此设置处理新文件").click()
    click("完成设置并启用")


MEASURE_TIP = r"""
layer => {
  const errors = []
  const anchor = document.querySelector('[data-tip="' + layer.dataset.target + '"]')
  const bubble = layer.querySelector('.coach-bubble')
  const copy = bubble.querySelector('span')
  const box = e => e.getBoundingClientRect()
  const tip = box(bubble), outline = box(layer)
  if (!anchor || !anchor.checkVisibility({ opacityProperty: true })) return ['missing target']
  const rect = box(anchor)
  if (!['top','bottom','left','right'].every(k => Math.abs(rect[k]-outline[k]) < 1.5))
    errors.push('outline lost its target')
  const line = getComputedStyle(bubble, '::after')
  if (line.content !== 'none') {
    const transform = new DOMMatrixReadOnly(line.transform)
    const endY = tip.top + parseFloat(line.top) - parseFloat(line.width) * transform.b
    if (Math.abs(endY - (rect.top + rect.bottom) / 2) > 2)
      errors.push('leader points outside its target')
  }
  if (![anchor, bubble.querySelector('button')].every(el => {
    const r = box(el)
    return el.contains(document.elementFromPoint(r.left+r.width/2,r.top+r.height/2))
  })) errors.push('target or tip action blocked')
  if (tip.left < 0 || tip.right > innerWidth || tip.top < 0 || tip.bottom > innerHeight)
    errors.push('tip outside window')
  if (copy.scrollWidth > copy.clientWidth + 1 ||
      box(copy).height > 2 * parseFloat(getComputedStyle(copy).lineHeight) + 1)
    errors.push('tip must fit in two lines')
  for (const action of document.querySelectorAll('main.home button')) {
    if (layer.contains(action)) continue
    const r = box(action)
    if (Math.min(r.right, tip.right)-Math.max(r.left, tip.left)>1 &&
        Math.min(r.bottom, tip.bottom)-Math.max(r.top, tip.top)>1)
      errors.push('covered: '+action.innerText)
  }
  return errors
}
"""

def run_guide():
    with tempfile.TemporaryDirectory(prefix="SiftGuide-",ignore_cleanup_errors=True) as tmp, sync_playwright() as pw:
        base=Path(tmp)
        errors=[]
        def open_at(root):
            for attempt in range(3):
                try:
                    proc,browser,p=open_test(root,pw.chromium)
                    break
                except RuntimeError:
                    if attempt==2: raise
                    time.sleep(1.0)
            p.on('pageerror',lambda e:errors.append(e.stack))
            p._sift_session=p.context.new_cdp_session(p)
            p._sift_session.send("Emulation.setDeviceMetricsOverride",{"width":900,"height":630,"deviceScaleFactor":1,"mobile":False})
            button=lambda name:p.get_by_role("button",name=name,exact=True)
            click=lambda name:button(name).first.click()
            return proc,browser,p,button,click
        def check_layout(p,tag,guide=True):
            rows=[]
            for w,h in ((900,630),(1200,784)):
                p._sift_session.send("Emulation.setDeviceMetricsOverride",{"width":w,"height":h,"deviceScaleFactor":1,"mobile":False})
                p.wait_for_timeout(260)
                ring=p.locator(".ring-canvas").bounding_box()
                act=p.locator(".activity-zone").bounding_box()
                foot=p.locator(".home-foot").bounding_box()
                assert ring and act and foot,(tag,w,h)
                assert act["x"]>=0 and act["x"]+act["width"]<=w+0.5,(tag,w,h,act)
                assert act["y"]>=ring["y"]+ring["height"]-0.5,(tag,w,h,"ring",ring,"act",act)
                assert act["y"]+act["height"]<=foot["y"]+1,(tag,w,h,"act",act,"foot",foot)
                owner=p.locator("main[data-guide-step]")
                if guide:
                    expect(owner).to_be_visible()
                else:
                    expect(owner).to_have_count(0)
                    expect(p.locator(".home-coach")).to_have_count(0)
                expect(p.locator(".activity-zone > *")).to_have_count(1)
                if p.locator(".home-coach").count():
                    # Compare to the live button after changing the width, never to a saved offset.
                    errors=p.locator(".home-coach").evaluate(MEASURE_TIP)
                    assert not errors,(tag,w,h,errors)
                receipts=p.locator(".receipt")
                expect(receipts).to_have_count(1)
                assert receipts.evaluate("el=>el.scrollWidth<=el.clientWidth+1 && el.scrollHeight<=el.clientHeight+1"),tag
                for i in range(receipts.count()):
                    r=receipts.nth(i).bounding_box()
                    if r:
                        assert r["y"]>=ring["y"]+ring["height"]-0.5,(tag,w,h,"receipt",r,"ring",ring)
                        assert r["y"]+r["height"]<=foot["y"]+1,(tag,w,h,"receipt",r,foot)
                rows.append((w,h,round(ring["y"]+ring["height"],1),round(act["y"],1),round(act["y"]+act["height"],1),round(foot["y"],1)))
            p._sift_session.send("Emulation.setDeviceMetricsOverride",{"width":900,"height":630,"deviceScaleFactor":1,"mobile":False})
            p.wait_for_timeout(160)
            print("layout",tag,rows,flush=True)
        def wait_file(path,timeout=30000):
            deadline=time.time()+timeout/1000
            while time.time()<deadline:
                if path.exists(): return
                p.wait_for_timeout(250)
            raise AssertionError(f"file not found: {path}")
        def hold_pending(p,click,name):
            p.locator(".receipt .auto-action").filter(has_text="查看待核对项").first.click()
            expect(p.locator(".files-title h1")).to_have_text("待核对")
            p.get_by_role("button",name="选择 "+name,exact=True).click()
            p.locator(".bottom-actions button.secondary").filter(has_text="保留原位").click()
            expect(p.locator(".toast")).to_contain_text("已保留原位",timeout=10000)
            p.locator(".brand").click()
            expect(p.locator(".home-foot")).to_be_visible()

        # ---- 3A path 1: lab sample download, find by old name, undo restores ----
        root=base/"lab"; root.mkdir()
        proc,browser,p,button,click=open_at(root)
        try:
            expect(button("开始设置")).to_have_accessible_description(re.compile("先预览"))
            expect(p.locator(".home-coach")).to_have_attribute("data-target","setup")
            expect(p.locator(".coach-bubble")).to_have_count(1)
            example=p.locator(".sample-example")
            first_example=example.inner_text()
            tip_started=time.monotonic()
            st=app_state(p)
            assert st["guide"]["status"]=="not_started" and not st["guide"]["dismissed"]
            check_layout(p,"welcome",True)
            capture(p,"80-guide-welcome")
            click("下一条提示")
            expect(p.locator(".home-coach")).to_have_attribute("data-target","sample")
            expect(button("用样本体验")).to_have_accessible_description(re.compile("不会动你的文件"))
            expect(button("开始设置")).not_to_have_attribute("aria-describedby",re.compile(".+"))
            check_layout(p,"sample_tip",True)
            capture(p,"80b-guide-sample")
            # Cover a full 6.2 s carousel interval while the two related tips are read.
            p.wait_for_timeout(max(0, 6500-(time.monotonic()-tip_started)*1000))
            assert example.inner_text()==first_example, "the example changed while reading the tip"
            click("收起提示")
            expect(p.locator(".home-coach")).to_have_count(0)
            assert app_state(p)["guide"]==st["guide"]
            click("用样本体验")
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","lab_download",timeout=30000)
            expect(button("模拟下载 D 卷")).to_have_count(1)
            lab=root/"profile"/"体验区"
            personal=root/"模拟用户"/"下载"
            assert list(personal.iterdir())==[]
            check_layout(p,"lab_download",True)
            capture(p,"81-guide-lab")
            click("模拟下载 D 卷")
            expect(p.locator("main[data-guide-step]")).to_have_count(0,timeout=8000)
            expect(p.locator(".receipt").get_by_text("004.pdf")).to_be_visible(timeout=8000)
            expect(p.locator(".receipt")).to_contain_text("还需等",timeout=12000)
            assert list(personal.iterdir())==[]
            check_layout(p,"lab_waiting",False)
            target=lab/"文档"/"学习"/"线性代数"/"期末模拟试卷"/"线性代数期末模拟试卷_D卷.pdf"
            wait_file(target,27000)
            assert target.read_bytes()==(ROOT/"src-tauri"/"fixtures"/"linear.pdf").read_bytes()
            assert not (lab/"下载"/"004.pdf").exists()
            assert list(personal.iterdir())==[]
            # Pending lab seed files keep the guide yielded to the auto status.
            expect(p.locator("main[data-guide-step]")).to_have_count(0)
            click("整理历史")
            p.locator("input[type=search]").fill("004.pdf")
            expect(p.locator(".file-line")).to_have_count(1)
            expect(p.locator(".file-line")).to_contain_text("线性代数期末模拟试卷_D卷.pdf")
            p.locator(".file-line .file-identity").first.click()
            expect(p.get_by_role("dialog")).to_contain_text("归档记录")
            click("撤销此项")
            expect(p.get_by_role("dialog")).to_contain_text("撤销 1 项")
            click("确认撤销")
            expect(p.locator(".file-line .state")).to_have_text("已撤销",timeout=12000)
            assert not target.exists()
            assert (lab/"下载"/"004.pdf").read_bytes()==(ROOT/"src-tauri"/"fixtures"/"linear.pdf").read_bytes()
            assert list(personal.iterdir())==[]
            p.locator(".brand").click()
            click("退出体验")
            expect(button("开始设置")).to_be_visible(timeout=20000)
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","welcome",timeout=8000)
            st=app_state(p)
            assert not st["active"] and not st["lab"]
            assert st["guide"]["status"]=="not_started" and not st["guide"]["completed"] and not st["guide"]["dismissed"]
            assert list(personal.iterdir())==[]
            click("跳过引导")
            expect(p.locator("main[data-guide-step]")).to_have_count(0,timeout=8000)
            expect(button("开始设置")).to_be_visible()
            expect(button("用样本体验")).to_be_visible()
            st=app_state(p)
            assert not st["active"] and st["guide"]["status"]=="skipped" and st["guide"]["skipped"] and st["guide"]["dismissed"]
            print("PASS guide 3A lab flow and independent personal guide",flush=True)
        finally:
            close_test(proc,browser,p)

        # ---- 3A path 2 + scenario A: empty dir, direct copy, waiting download ----
        root=base/"empty"; root.mkdir()
        proc,browser,p,button,click=open_at(root)
        try:
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","welcome",timeout=13000)
            finish_setup(p,click,button,doc_auto=True,grace="10")
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","empty_inbox",timeout=20000)
            expect(p.locator(".coach-bubble")).to_contain_text("没有旧文件需要预览")
            expect(p.locator(".home-coach")).to_have_attribute("data-target","existing")
            check_layout(p,"no_old_files",True)
            capture(p,"86a-guide-no-old-files")
            click("下一条提示")
            expect(p.locator(".home-coach")).to_have_attribute("data-target","watch")
            expect(p.locator(".coach-bubble")).to_contain_text("新下载会先等 10 秒")
            assert "document" in app_state(p)["autoSort"]["scope"]["autoKinds"]
            expect(button("用样本体验")).to_be_visible()
            personal=root/"模拟用户"/"下载"
            assert list(personal.iterdir())==[]
            st=app_state(p)
            assert st["autoSort"]["legacyFiles"]==0 and st["guide"]["step"]=="empty_inbox"
            check_layout(p,"empty_inbox",True)
            capture(p,"86-guide-empty")
            # Pause owns the status slot; the guide hides and returns after resume.
            p.locator(".live-caption").click()
            expect(p.locator(".live-caption")).to_contain_text("已暂停",timeout=5000)
            expect(p.locator("main[data-guide-step]")).to_have_count(0,timeout=5000)
            check_layout(p,"paused",False)
            capture(p,"87-guide-paused")
            p.locator(".live-caption").click()
            expect(p.locator(".live-caption")).to_contain_text("自动整理中",timeout=8000)
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","empty_inbox",timeout=8000)
            # The lab entry keeps personal progress separate and yields to auto status there.
            click("用样本体验")
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","lab_download",timeout=30000)
            expect(p.locator(".lab-sigil")).to_be_visible()
            assert list(personal.iterdir())==[]
            check_layout(p,"lab_entry",True)
            click("退出体验")
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","empty_inbox",timeout=20000)
            st=app_state(p)
            assert st["active"] and not st["lab"] and st["guide"]["step"]=="empty_inbox" and not st["guide"]["dismissed"]
            assert list(personal.iterdir())==[]
            # A: direct copy -> blocked pending; never called an old file, guide yields.
            (personal/"direct.pdf").write_bytes(b"direct-copy")
            expect(p.locator(".receipt")).to_contain_text("未检测到下载完成",timeout=15000)
            expect(p.locator("main[data-guide-step]")).to_have_count(0)
            st=app_state(p)
            assert st["autoSort"]["legacyFiles"]==0
            assert st["guide"]["step"]=="yield" and st["guide"]["actions"]==[]
            assert "旧文件" not in p.locator("body").inner_text()
            check_layout(p,"scenarioA_blocked",False)
            capture(p,"88-guide-direct-blocked")
            # A: segmented download waits; receipt shows countdown, guide yields.
            tmp_dl=personal/"complete.pdf.crdownload"
            with open(tmp_dl,"wb") as f:
                f.write(b"chunk-1"); f.flush(); p.wait_for_timeout(700)
                f.write(b"chunk-2"); f.flush()
            p.wait_for_timeout(500)
            assert not (root/"模拟用户"/"文档"/"来自下载"/"complete.pdf").exists()
            tmp_dl.rename(personal/"complete.pdf")
            expect(p.locator(".receipt")).to_contain_text("还需等",timeout=6000)
            expect(p.locator("main[data-guide-step]")).to_have_count(0)
            st=app_state(p)
            assert st["autoSort"]["legacyFiles"]==0
            assert st["guide"]["step"]=="yield"
            assert "旧文件" not in p.locator("body").inner_text()
            check_layout(p,"scenarioA_waiting",False)
            capture(p,"89-guide-waiting")
            final=root/"模拟用户"/"文档"/"来自下载"/"complete.pdf"
            wait_file(final,26000)
            assert final.read_bytes()==b"chunk-1chunk-2"
            assert not (personal/"complete.pdf").exists()
            assert (personal/"direct.pdf").read_bytes()==b"direct-copy"
            # Clearing the pending copy lets the success guide return with the real destination.
            hold_pending(p,click,"direct.pdf")
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","archived",timeout=13000)
            expect(p.locator("main[data-guide-step]")).to_contain_text("已移入「文档 / 来自下载」")
            expect(p.locator("main[data-guide-step]")).to_contain_text("complete.pdf")
            st=app_state(p)
            assert st["autoSort"]["legacyFiles"]==0 and st["guide"]["step"]=="archived"
            assert "旧文件" not in p.locator("body").inner_text()
            check_layout(p,"scenarioA_archived",True)
            capture(p,"90-guide-archived")
            gbtn=lambda name:p.locator("main[data-guide-step]").get_by_role("button",name=name,exact=True)
            gbtn("撤销").click()
            expect(p.get_by_role("dialog")).to_contain_text("撤销 1 项")
            click("确认撤销")
            expect(p.locator(".toast")).to_contain_text("已恢复 1 项",timeout=12000)
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","restored",timeout=10000)
            expect(p.locator("main[data-guide-step]")).to_contain_text("已恢复到「下载」")
            assert (personal/"complete.pdf").exists() and not final.exists()
            st=app_state(p)
            assert st["guide"]["step"]=="restored"
            check_layout(p,"restored",True)
            capture(p,"91-guide-restored")
            gbtn("完成引导").click()
            expect(p.locator("main[data-guide-step]")).to_have_count(0,timeout=8000)
            st=app_state(p)
            assert st["guide"]["status"]=="completed" and st["entries"][0]["status"]=="undone"
            click("设置")
            click("偏好")
            expect(p.locator(".guide-pref")).to_contain_text("已完成")
            before=app_state(p)
            click("重新打开引导")
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","restored",timeout=13000)
            after=app_state(p)
            assert after["guide"]["status"]=="not_started" and after["guide"]["dismissed"]==False
            assert after["config"]==before["config"] and after["entries"]==before["entries"]
            check_layout(p,"reopened",True)
            capture(p,"92-guide-reopened")
            print("PASS guide scenario A (empty -> direct copy -> waiting) and layout",flush=True)
        finally:
            close_test(proc,browser,p)
        # Source unavailable stop reason hides the guide behind the notice.
        with sqlite3.connect(root/"profile"/"sift.sqlite3") as cx:
            active_row=json.loads(cx.execute("SELECT data FROM kv WHERE k='active'").fetchone()[0])
            active_row["config"]["sources"].append(str(root/"模拟用户"/"不存在的来源"))
            cx.execute("UPDATE kv SET data=? WHERE k='active'",(json.dumps(active_row,ensure_ascii=False),))
            cx.commit()
        proc,browser,p,button,click=open_at(root)
        try:
            expect(p.locator(".receipt")).to_contain_text("目录授权需复核",timeout=13000)
            expect(button("检查来源")).to_be_visible()
            assert p.locator("main.home").inner_text().count("目录授权需复核")==1
            expect(p.locator("main[data-guide-step]")).to_have_count(0)
            st=app_state(p)
            assert st["paused"] and st["notices"] and st["guide"]["dismissed"]==False
            check_layout(p,"source_missing",False)
            capture(p,"93-guide-source-missing")
            print("PASS guide unavailable source hides guide behind stop notice",flush=True)
        finally:
            close_test(proc,browser,p)

        # ---- 3A path 3: personal profile with old files -> preview/archive/undo failures ----
        root=base/"old"; root.mkdir()
        user=root/"模拟用户"; source=user/"下载"
        source.mkdir(parents=True)
        for name,body in (("旧资料.txt","old archive sample"),("第二份.txt","second old sample"),("另一份.txt","keep in place sample")):
            (source/name).write_text(body,encoding="utf-8")
        proc,browser,p,button,click=open_at(root)
        try:
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","welcome",timeout=13000)
            finish_setup(p,click,button)
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","preview_old",timeout=20000)
            expect(p.locator(".preview-existing .legacy-count")).to_have_text("3")
            expect(p.locator("main[data-guide-step]")).to_contain_text("原名")
            expect(p.locator("main[data-guide-step]")).to_contain_text("保留原位")
            st=app_state(p)
            assert st["autoSort"]["legacyFiles"]==3 and st["guide"]["step"]=="preview_old"
            check_layout(p,"preview_old",True)
            capture(p,"94-guide-old")
            p.locator("main[data-guide-step]").get_by_role("button",name="预览已有文件",exact=True).click()
            expect(p.locator(".file-line")).to_have_count(3,timeout=15000)
            row=p.locator(".file-line").filter(has_text="旧资料.txt")
            expect(row.locator(".file-identity strong")).to_have_text("旧资料.txt")
            expect(row).to_contain_text("文档 / 来自下载")
            p.get_by_role("button",name="选择 另一份.txt",exact=True).click()
            keep=p.locator(".bottom-actions button.secondary").filter(has_text="保留原位")
            expect(keep).to_be_visible(); keep.click()
            expect(p.locator(".toast")).to_contain_text("已保留原位",timeout=10000)
            for name in ("旧资料.txt","第二份.txt"):
                p.get_by_role("button",name="选择 "+name,exact=True).click()
            click("确认归档 2 项")
            expect(p.get_by_role("dialog")).to_contain_text("旧资料.txt")
            click("确认移动")
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","archived",timeout=20000)
            dest=user/"文档"/"来自下载"/"旧资料.txt"
            assert dest.read_text(encoding="utf-8")=="old archive sample"
            assert (user/"文档"/"来自下载"/"第二份.txt").is_file()
            assert (source/"另一份.txt").read_text(encoding="utf-8")=="keep in place sample"
            expect(p.locator("main[data-guide-step]")).to_contain_text("已移入「文档 / 来自下载」")
            st=app_state(p)
            assert st["autoSort"]["legacyFiles"]==1
            check_layout(p,"archived",True)
            capture(p,"95-guide-archived")
            # Two undo failures stay traceable in history; guide shows the count and review entry.
            (source/"旧资料.txt").write_text("occupied",encoding="utf-8")
            (source/"第二份.txt").write_text("occupied",encoding="utf-8")
            click("撤销上次归档")
            expect(p.get_by_role("dialog")).to_contain_text("撤销 2 项")
            click("确认撤销")
            expect(p.locator("dialog")).to_contain_text("2 项需要复核",timeout=12000)
            expect(p.locator("dialog .issues li")).to_have_count(2)
            click("知道了")
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","conflict",timeout=8000)
            expect(p.locator("main[data-guide-step]")).to_contain_text("有 2 项撤销未完成")
            expect(p.locator(".receipt")).to_have_attribute("data-activity","recovery")
            expect(p.locator("main[data-guide-step]").get_by_role("button",name="去复核",exact=True)).to_be_visible()
            st=app_state(p)
            failed=[e for e in st["entries"] if e.get("undoError")]
            assert len(failed)==2,failed
            assert dest.read_text(encoding="utf-8")=="old archive sample"
            check_layout(p,"conflict",True)
            capture(p,"96-guide-conflict")
            p.locator("main[data-guide-step]").get_by_role("button",name="去复核",exact=True).click()
            expect(p.locator(".files-title h1")).to_have_text("整理历史")
            expect(p.locator(".state.moved.undo-failed")).to_have_count(2,timeout=10000)
            assert all(t=="已归档 · 撤销未完成" for t in p.locator(".state.moved.undo-failed").all_text_contents())
            assert p.locator(".undo-failed-reason").count()==2
            assert all("原名被占用" in t for t in p.locator(".undo-failed-reason").all_text_contents())
            capture(p,"97-guide-history-failed")
            # Skip -> restart quiet -> reopen from settings, history failures untouched.
            p.locator(".brand").click()
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","conflict",timeout=8000)
            before=app_state(p)
            p.locator("main[data-guide-step]").get_by_role("button",name="跳过引导",exact=True).click()
            expect(p.locator("main[data-guide-step]")).to_have_count(0,timeout=8000)
            expect(p.locator(".receipt")).to_have_attribute("data-activity","recovery")
            expect(button("去复核")).to_be_visible()
            st=app_state(p)
            assert st["guide"]["status"]=="skipped" and st["guide"]["dismissed"]
            assert len([e for e in st["entries"] if e.get("undoError")])==2
            assert st["config"]==before["config"]
            capture(p,"98-guide-skipped")
        finally:
            close_test(proc,browser,p)
        proc,browser,p,button,click=open_at(root)
        try:
            expect(button("预览已有文件")).to_be_visible(timeout=13000)
            expect(p.locator("main[data-guide-step]")).to_have_count(0)
            st=app_state(p)
            assert st["guide"]["status"]=="skipped" and st["guide"]["dismissed"]
            assert len([e for e in st["entries"] if e.get("undoError")])==2
            click("设置")
            click("偏好")
            expect(p.locator(".guide-pref")).to_contain_text("已跳过")
            before=app_state(p)
            click("重新打开引导")
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","conflict",timeout=13000)
            expect(p.locator("main[data-guide-step]")).to_contain_text("有 2 项撤销未完成")
            st=app_state(p)
            assert st["guide"]["status"]=="not_started" and st["guide"]["dismissed"]==False and st["guide"]["legacy"]==False
            assert st["config"]==before["config"] and st["entries"]==before["entries"]
            assert len([e for e in st["entries"] if e.get("undoError")])==2
            check_layout(p,"reopened_conflict",True)
            click("整理历史")
            expect(p.locator(".state.moved.undo-failed")).to_have_count(2,timeout=10000)
            assert all(t=="已归档 · 撤销未完成" for t in p.locator(".state.moved.undo-failed").all_text_contents())
            capture(p,"99-guide-reopened-history")
            print("PASS guide 3A old files, 2 undo failures and 3B skip/restart/reopen",flush=True)
        finally:
            close_test(proc,browser,p)

        # ---- Scenario B: one real old file + new downloads keep legacy count at 1 ----
        root=base/"mixed"; root.mkdir()
        user=root/"模拟用户"; source=user/"下载"
        source.mkdir(parents=True)
        (source/"old.pdf").write_bytes(b"real-old-file")
        proc,browser,p,button,click=open_at(root)
        try:
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","welcome",timeout=13000)
            finish_setup(p,click,button,doc_auto=True,grace="10")
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","preview_old",timeout=20000)
            expect(p.locator(".preview-existing .legacy-count")).to_have_text("1")
            expect(button("预览已有文件")).to_have_count(1)
            st=app_state(p)
            assert st["autoSort"]["legacyFiles"]==1 and st["guide"]["step"]=="preview_old"
            check_layout(p,"mixed_preview_old",True)
            capture(p,"100-guide-mixed-old")
            (source/"direct.pdf").write_bytes(b"direct-copy")
            expect(p.locator(".receipt")).to_contain_text("未检测到下载完成",timeout=15000)
            expect(p.locator("main[data-guide-step]")).to_have_count(0)
            st=app_state(p)
            assert st["autoSort"]["legacyFiles"]==1 and st["guide"]["step"]=="yield"
            expect(p.locator(".preview-existing .legacy-count")).to_have_text("1")
            check_layout(p,"mixed_blocked",False)
            capture(p,"101-guide-mixed-blocked")
            tmp_dl=source/"complete.pdf.crdownload"
            with open(tmp_dl,"wb") as f:
                f.write(b"chunk-1"); f.flush(); p.wait_for_timeout(700)
                f.write(b"chunk-2"); f.flush()
            p.wait_for_timeout(500)
            tmp_dl.rename(source/"complete.pdf")
            expect(p.locator(".receipt")).to_contain_text("还需等",timeout=6000)
            expect(p.locator("main[data-guide-step]")).to_have_count(0)
            st=app_state(p)
            assert st["autoSort"]["legacyFiles"]==1 and st["guide"]["step"]=="yield"
            expect(p.locator(".preview-existing .legacy-count")).to_have_text("1")
            check_layout(p,"mixed_waiting",False)
            capture(p,"102-guide-mixed-waiting")
            final=user/"文档"/"来自下载"/"complete.pdf"
            wait_file(final,26000)
            assert final.read_bytes()==b"chunk-1chunk-2"
            assert (source/"direct.pdf").exists()
            st=app_state(p)
            assert st["autoSort"]["legacyFiles"]==1
            hold_pending(p,click,"direct.pdf")
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","archived",timeout=13000)
            expect(p.locator("main[data-guide-step]")).to_contain_text("已移入「文档 / 来自下载」")
            st=app_state(p)
            assert st["autoSort"]["legacyFiles"]==1
            expect(p.locator(".preview-existing .legacy-count")).to_have_text("1")
            check_layout(p,"mixed_archived",True)
            capture(p,"103-guide-mixed-archived")
            p.locator("main[data-guide-step]").get_by_role("button",name="撤销",exact=True).click()
            expect(p.get_by_role("dialog")).to_contain_text("撤销 1 项")
            click("确认撤销")
            expect(p.locator(".toast")).to_contain_text("已恢复 1 项",timeout=12000)
            expect(p.locator("main[data-guide-step]")).to_have_attribute("data-guide-step","restored",timeout=10000)
            assert (source/"complete.pdf").exists() and not final.exists()
            st=app_state(p)
            assert st["autoSort"]["legacyFiles"]==1
            check_layout(p,"mixed_restored",True)
            capture(p,"104-guide-mixed-restored")
            print("PASS guide scenario B (1 real old file + new downloads)",flush=True)
        finally:
            close_test(proc,browser,p)
        assert not errors,errors
        print("PASS guide",flush=True)


def run(case):
    if case=="guide":
        run_guide()
        return
    with tempfile.TemporaryDirectory(prefix="SiftUX-",ignore_cleanup_errors=True) as root, sync_playwright() as pw:
        if case in ('ai','full') and (ROOT/'.local/glm/assets/sift-vision.exe').is_file():
            os.environ["SIFT_TEST_VISION"]=str(ROOT/'.local/glm/assets')
        root=Path(root)
        if case=="preview":
            os.environ.setdefault("SIFT_TEST_PREVIEW_DELAY_MS","800")
            os.environ.setdefault("SIFT_TEST_PREVIEW_HANG_MS","8000")
            os.environ.setdefault("SIFT_TEST_PREVIEW_TIMEOUT_MS","4000")
            os.environ.setdefault("SIFT_TEST_PREVIEW_CANCEL_MS","5000")
            os.environ.setdefault("SIFT_TEST_PREVIEW_THROTTLE_MS","3000")
        if case in ("installer","installer_error","installer_live"):
            os.environ.pop("SIFT_TEST_VISION",None)
            source=Path(os.environ.get("SIFT_MODEL_ZIP",ROOT/".local"/"publish-1.0.0"/"Sift-GLM-OCR-1.0.0-Q8-CPU.zip"))
            if case=="installer_error":
                source=root/"bad.zip";source.write_bytes(b"untrusted ZIP")
                cache=root/"profile"/"models"/"Sift-GLM-OCR-1.0.0-Q8-CPU.zip.part"
                cache.parent.mkdir(parents=True);cache.write_bytes(b"paused")
            if case!="installer_live":
                assert source.is_file(),source
                os.environ["SIFT_TEST_MODEL_ZIP"]=str(source.resolve())
        if case=="autosort":os.environ["SIFT_TRACE_AUTO"]="1"
        proc,browser,p=open_test(root,pw.chromium)
        button=lambda name:p.get_by_role("button",name=name,exact=True)
        click=lambda name:button(name).first.click()
        def restart(before=None):
            nonlocal proc,browser,p
            try:
                p.evaluate("() => { window.__TAURI_INTERNALS__.invoke('request', {req:{op:'exit'}}).catch(()=>{}); }")
                proc.wait(timeout=4)
            except Exception:
                if proc.poll() is None:
                    proc.terminate();proc.wait(timeout=6)
            try:browser.close()
            except Exception:pass
            time.sleep(1.5)
            if before:before()
            proc,browser,p=open_test(root,pw.chromium)
            return p
        try:
            capture(p,"01-welcome",1200)
            print('screen',p.evaluate("({width:innerWidth,height:innerHeight,px:devicePixelRatio})"),flush=True)
            buttons=p.get_by_role('button').all_text_contents()
            print('buttons',buttons[:20],flush=True)
            if case=="inspect":return
            if case=="compact":
                session=p.context.new_cdp_session(p)
                for width,height in ((900,630),(1600,930)):
                    session.send("Emulation.setDeviceMetricsOverride",{"width":width,"height":height,"deviceScaleFactor":1,"mobile":False})
                    p.wait_for_timeout(300)
                    capture(p,"screen-"+str(width))
                    b=p.locator(".spoke").evaluate_all("(els) => els.map(e=>e.getBoundingClientRect().toJSON())")
                    assert len(b)==6 and all(r['x']>=0 and r['x']+r['width']<=width and r['y']>=0 and r['y']+r['height']<=height for r in b),b
                    assert all((r['x']+r['width']<=width*.36 if i<3 else r['x']>=width*.64) for i,r in enumerate(b)),b
                session.send("Emulation.setDeviceMetricsOverride",{"width":900,"height":630,"deviceScaleFactor":1,"mobile":False})
                click("开始设置")
                for step in range(1,7):
                    target="下一步" if step<5 else ("确认样例" if step==5 else "开始只读试跑")
                    b=button(target).first.bounding_box()
                    assert b and b["y"]+b["height"]<=630 and b["x"]+b["width"]<=900,(step,b)
                    if step==4:capture(p,"compact-ocr")
                    if step<6:click(target)
                print("PASS compact",flush=True)
                return
            errors=[]
            p.on('pageerror',lambda e:errors.append(e.stack))
            exercise(p,root,click,button,case,restart)
            assert not errors,errors
        except Exception:
            capture(p,"failure")
            print(p.locator("body").inner_text()[:1450])
            raise
        finally:
            try:
                p.evaluate("() => { window.__TAURI_INTERNALS__.invoke('request', {req:{op:'exit'}}).catch(()=>{}); }")
                proc.wait(timeout=4)
            except Exception:
                if proc.poll() is None:proc.terminate();proc.wait(timeout=6)
            try:browser.close()
            except Exception:pass

def setup_mixed(p,root,click):
    user=root/"模拟用户"
    source=user/"下载"
    trips=["铁路电子客票_上海.pdf","杭州航班信息.pdf","出差行程单.pdf",
           "Flight_Itinerary.pdf","12306电子车票.pdf","登机凭证_去程.pdf",
           "北京旅行计划.pdf","机票订单_10001.pdf","家庭旅游攻略.pdf","酒店预订_重庆.pdf"]
    packages=["BetterGI.OnlineInst.r223.exe","carryover(1).zip","carryover(2).zip","carryover.zip","机票订单.7z"]
    other=["carryover.pdf","BetterGI.OnlineInst.r223.docx","flight-simulator.pdf","2025-final.pdf","invoice-generator.exe"]
    for name in trips+packages+other:(source/name).write_bytes(("isolated-"+name).encode())
    click("开始设置")
    for _ in range(4):click("下一步")
    click("确认样例")
    click("开始只读试跑")
    p.get_by_text("已核对范围，同意按此设置处理新文件").click()
    click("完成设置并启用")
    return user,source,trips,packages,other

def exercise(p,root,click,button,case,restart=None):
    if case=="version":
        info=app_state(p)["build"]
        assert info["version"]==json.loads((ROOT/"package.json").read_text(encoding="utf8"))["version"]
        assert info["debug"] and info["arch"]=="x86_64"
        assert info["edition"] in ("standard","lite")
        if info["revision"] is not None:
            assert len(info["revision"])==12 and all(c in "0123456789abcdef" for c in info["revision"])
        edition="标准版" if info["edition"]=="standard" else "Lite"
        base="源码基线 "+info["revision"] if info["revision"] else "无提交信息"
        label=f'v{info["version"]} · {edition}'
        expected=f"拾序 · Sift {label} · Windows x64 · 调试构建 · {base}"
        # Exercise the real WebView and native metadata without touching the user's clipboard.
        p.evaluate("""() => {
          window.copiedForTest = []
          Object.defineProperty(navigator, 'clipboard', {value:{writeText: async text => {
            if (window.copiedForTest.length) throw Error('clipboard busy')
            window.copiedForTest.push(text)
          }}})
        }""")
        finish_setup(p,click,button)
        click("设置")
        copy=button("复制版本信息")
        expect(copy).to_have_text(label)
        copy.click()
        expect(p.locator(".toast")).to_have_text("已复制版本信息")
        assert p.evaluate("window.copiedForTest")==[expected]
        capture(p,"67-build-info")
        click("偏好")
        copy.press("Enter")
        version=p.get_by_role("textbox",name="版本信息",exact=True)
        expect(version).to_have_value(expected)
        expect(version).to_be_focused()
        assert version.evaluate("e => e.selectionStart===0 && e.selectionEnd===e.value.length")
        capture(p,"68-copy-manually")
        p.keyboard.press("Escape")
        expect(version).to_have_count(0)
        expect(copy).to_be_focused()
        print("PASS version", expected,flush=True)
        return
    if case=="preview":
        import pymupdf, psutil
        user=root/"模拟用户"; source=user/"下载"
        fixtures=ROOT/"src-tauri"/"fixtures"
        renamed=[]
        def put(name,data):
            (source/name).write_bytes(data)
            if name not in renamed: renamed.append(name)
        def copy_fixture(name, fixture):
            shutil.copyfile(fixtures/fixture, source/name)
            if name not in renamed: renamed.append(name)
        utf8_text="UTF-8 预览正文：拾序只读查看\n第二行"
        utf16_text="UTF-16 预览正文\n第二行"
        gbk_text="GBK 编码预览正文：中文正常显示"
        put("预览_UTF8.txt", utf8_text.encode("utf-8"))
        put("预览_UTF16.txt", utf16_text.encode("utf-16"))
        put("预览_GBK.txt", gbk_text.encode("gbk"))
        put("预览_超长.txt", ("长文本开头标记\n"+"长"*40000).encode("utf-8"))
        put("预览_慢速.txt", "SIFT-SLOW-PREVIEW 慢速文件甲".encode("utf-8"))
        put("预览_快速.txt", "快速文件乙".encode("utf-8"))
        put("取消等待.txt", "SIFT-CANCEL-PREVIEW 取消测试等待".encode("utf-8"))
        put("取消甲.txt", "SIFT-CANCEL-PREVIEW 取消甲内容".encode("utf-8"))
        put("取消乙.txt", "SIFT-CANCEL-PREVIEW 取消乙内容".encode("utf-8"))
        put("取消快速.txt", "取消后快速文件丙".encode("utf-8"))
        copy_fixture("配套预加.jpg","preview-photo.jpg")
        put("配套延迟.jpg", (fixtures/"preview-photo.jpg").read_bytes()+b"\nSIFT-THROTTLE-PREVIEW\n")
        copy_fixture("预览_照片.jpg","preview-photo.jpg")
        copy_fixture("预览_宽图.png","preview-wide.png")
        copy_fixture("预览_两页.pdf","preview-two-pages.pdf")
        copy_fixture("受保护_照片.jpg","preview-photo.jpg")
        put("受保护_照片.xmp", b"<xmp>protected companion</xmp>")
        copy_fixture("加密.pdf","preview-encrypted.pdf")
        put("损坏.pdf", b"%PDF-1.4\nthis is a damaged preview fixture\n")
        with open(source/"超限.pdf","wb") as f: f.truncate(24*1024*1024+1)
        copy_fixture("超像素.png","preview-huge.png")
        copy_fixture("替换.pdf","linear.pdf")
        put("卡住.pdf", (fixtures/"linear.pdf").read_bytes()+b"\n% SIFT-HANG-PREVIEW\n")
        put("不支持.docx", b"PK\x03\x04 not a preview format")
        put("不支持_图片.webp", b"RIFF\x24\x00\x00\x00WEBPVP8 ")
        for i in range(65):
            (source/f"批量_样本_{i:03d}.txt").write_text(f"批量样本 {i}",encoding="utf-8")
        baseline={name:(hashlib.sha256((source/name).read_bytes()).hexdigest(), (source/name).stat().st_mtime_ns) for name in renamed if name!="替换.pdf"}
        baseline_digest=hashlib.sha256(json.dumps(sorted((k,v[0],v[1]) for k,v in baseline.items())).encode()).hexdigest()
        initial_names={f.name for f in source.iterdir()}
        env_info=p.evaluate("({dpr:devicePixelRatio,width:innerWidth,height:innerHeight})")
        measured={}
        print("preview-display",env_info,"baseline_files",len(baseline),"baseline_sha256",baseline_digest[:16],flush=True)
        click("开始设置")
        for _ in range(3): click("下一步")
        p.get_by_role("switch",name="本机内容识别").click()
        click("下一步"); click("确认样例"); click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("完成设置并启用")
        expect(button("预览已有文件")).to_be_visible(timeout=20000)
        def preview_state():
            return p.evaluate("() => window.__TAURI_INTERNALS__.invoke('request', {req:{op:'state'}})")
        def reads():
            return preview_state().get("previewReads") or 0
        def preview_workers():
            pids=[]
            profile=str(root/"profile")
            for pr in psutil.process_iter(["name","cmdline"]):
                try:
                    if (pr.info.get("name") or "").lower()!="sift.exe": continue
                    cmd=pr.info.get("cmdline") or []
                    if "--local-preview" not in cmd: continue
                    if pr.environ().get("SIFT_TEST_HOME")==profile: pids.append(pr.pid)
                except (psutil.NoSuchProcess,psutil.AccessDenied,PermissionError): pass
            return pids
        assert reads()==0
        def detail_dialog():
            d=p.get_by_role("dialog",name="文件详情")
            expect(d).to_be_visible()
            return d
        def wait_loaded(d):
            # 后端生产预览超时为 20s，这里必须明显大于它，避免冷启动时等待超时与后端超时撞车
            p.wait_for_function("() => { const imgs=[...document.querySelectorAll('dialog[open] .preview-image')]; const im=imgs[imgs.length-1]; return im && im.complete && im.naturalWidth>0 }",timeout=35000)
            im=d.locator(".preview-image")
            src=im.get_attribute("src") or ""
            assert src.startswith("data:image/png;base64,"),src[:40]
            raw=base64.b64decode(src.split(",",1)[1])
            assert raw[:8]==b"\x89PNG\r\n\x1a\n" and raw[12:16]==b"IHDR"
            iw,ih=struct.unpack(">II",raw[16:24])
            nw,nh=im.evaluate("(el)=>[el.naturalWidth,el.naturalHeight]")
            assert (iw,ih)==(nw,nh),("PNG IHDR != rendered image",iw,ih,nw,nh)
            assert max(iw,ih)<=1280,("longest side over 1280",iw,ih)
            meta=d.locator(".preview-meta").inner_text()
            assert f"{iw} × {ih}" in meta,(iw,ih,meta)
            return (iw,ih)
        def check(d,key):
            if key=="jpg":
                actual=wait_loaded(d); assert actual==(1280,960),actual; measured["jpg"]=actual
                expect(d.locator(".preview-meta")).to_contain_text("图片缩略图")
                expect(d.locator(".preview-meta")).to_contain_text("1280 × 960")
            elif key=="png":
                actual=wait_loaded(d); assert actual==(1280,720),actual; measured["png"]=actual
                expect(d.locator(".preview-meta")).to_contain_text("图片缩略图")
                expect(d.locator(".preview-meta")).to_contain_text("1280 × 720")
            elif key=="pdf":
                actual=wait_loaded(d); measured["pdf"]=actual
                assert abs(actual[0]/actual[1]-400/533)<0.02,("PDF aspect changed",actual)
                expect(d.locator(".preview-meta")).to_contain_text("PDF 首页")
                expect(d.locator(".preview-meta")).to_contain_text("共 2 页")
            elif key in ("utf8","utf16","gbk"):
                expected={"utf8":utf8_text,"utf16":utf16_text,"gbk":gbk_text}[key]
                expect(d.locator(".preview-text")).to_be_visible()
                assert d.locator(".preview-text").text_content()==expected,repr(d.locator(".preview-text").text_content())
                label={"utf8":"UTF-8","utf16":"UTF-16LE","gbk":"GBK"}[key]
                expect(d.locator(".preview-meta")).to_contain_text(f"文本 · {label} · 已显示全文")
                assert d.locator(".preview-image").count()==0
            elif key=="long":
                expect(d.locator(".preview-text")).to_be_visible()
                body=d.locator(".preview-text").text_content() or ""
                assert body.startswith("长文本开头标记"),body[:40]
                assert len(body)<12000,len(body)
                expect(d.locator(".preview-meta")).to_contain_text("只显示开头 32 KiB")
                assert d.inner_text().count("只显示开头 32 KiB")==1
            else: raise AssertionError(key)
        def open_in_review(name):
            box=p.locator('.files-title input[type=search]')
            box.fill(name)
            expect(p.locator(".file-line")).to_have_count(1,timeout=12000)
            click("核对 "+name)
            return detail_dialog()
        def check_in_review(name,key):
            r0=reads()
            d=open_in_review(name)
            assert d.get_by_role("tab",name="整理方案").get_attribute("aria-selected")=="true"
            assert d.locator(".preview-image").count()==0 and d.locator(".preview-text").count()==0 and d.locator(".preview-error").count()==0
            assert d.get_by_role("button",name="定位原件").count()==1
            assert reads()==r0,("opening the detail must not read content",name)
            d.get_by_role("tab",name="查看内容").click()
            check(d,key)
            assert reads()==r0+1,(name,reads(),r0)
            d.get_by_role("button",name="关闭对话框").click()
            expect(d).to_be_hidden()
        # 7A: 存量预览, page 2 holds the preview fixtures after 65 sorted dummy files.
        click("预览已有文件")
        p.locator(".progress-veil").wait_for(state="hidden",timeout=30000)
        expect(p.locator(".file-line").first).to_be_visible(timeout=15000)
        expect(p.locator(".bottom-actions .pager span")).to_have_text("1 / 2")
        click("下一页")
        expect(p.locator(".bottom-actions .pager span")).to_have_text("2 / 2")
        wide_row=p.locator(".file-line").filter(has_text="预览_宽图.png")
        wide_row.get_by_role("button",name="选择 预览_宽图.png").click()
        expect(p.locator(".file-line.ticked")).to_have_count(1)
        click("核对 预览_宽图.png")
        d=detail_dialog()
        assert d.get_by_role("tab",name="整理方案").get_attribute("aria-selected")=="true"
        assert d.locator(".preview-image").count()==0 and d.locator(".preview-text").count()==0
        r0=reads()
        plan_tab=d.get_by_role("tab",name="整理方案")
        content_tab=d.get_by_role("tab",name="查看内容")
        plan_tab.focus()
        p.keyboard.press("ArrowRight")
        expect(content_tab).to_be_focused()
        assert plan_tab.get_attribute("aria-selected")=="true" and reads()==r0
        capture(p,"69-detail-plan")
        p.keyboard.press("Enter")
        check(d,"png")
        expect(d.get_by_role("tabpanel",name="查看内容")).to_be_visible()
        expect(d.locator(".actions")).to_have_count(0)
        assert d.inner_text().count("查看内容")==1
        assert reads()==r0+1
        capture(p,"69b-detail-image")
        d.get_by_role("button",name="关闭对话框").click()
        expect(d).to_be_hidden()
        expect(p.locator(".bottom-actions .pager span")).to_have_text("2 / 2")
        expect(p.locator(".file-line.ticked")).to_have_count(1)
        expect(wide_row).to_be_visible()
        # Whole-list rescan refreshes all plan ids/versions while keeping
        # the page and selection.
        r0=reads()
        click("重新扫描")
        p.locator(".progress-veil").wait_for(state="hidden",timeout=30000)
        expect(p.locator(".file-line").first).to_be_visible(timeout=15000)
        expect(p.locator(".bottom-actions .pager span")).to_have_text("2 / 2")
        expect(p.locator(".file-line.ticked")).to_have_count(1)
        expect(wide_row).to_be_visible()
        assert reads()==r0,("rescan must not read content",reads(),r0)
        for name,key in [("预览_照片.jpg","jpg"),("预览_UTF8.txt","utf8"),("预览_UTF16.txt","utf16"),("预览_GBK.txt","gbk"),("预览_超长.txt","long"),("预览_两页.pdf","pdf")]:
            check_in_review(name,key)
        # Editing only A's plan updates A's version; B keeps its old version.
        r0=reads()
        d=open_in_review("预览_宽图.png")
        d.get_by_role("tab",name="查看内容").click()
        check(d,"png")
        assert reads()==r0+1
        d.get_by_role("tab",name="整理方案").click()
        expect(d.locator(".preview-image")).to_have_count(0)
        d.locator("label.field input").first.fill("预览_宽图_改名.png")
        d.get_by_role("button",name="检查新去向").click()
        expect(d.get_by_role("button",name="仅本次采用")).to_be_visible(timeout=10000)
        d.get_by_role("tab",name="查看内容").click()
        check(d,"png")
        expect(d.locator(".preview-error")).to_have_count(0)
        assert reads()==r0+2,("updated A preview must use the new version",reads(),r0)
        d.get_by_role("button",name="关闭对话框").click()
        expect(d).to_be_hidden()
        r0=reads()
        d=open_in_review("预览_照片.jpg")
        d.get_by_role("tab",name="查看内容").click()
        check(d,"jpg")
        expect(d.locator(".preview-error")).to_have_count(0)
        assert reads()==r0+1,("B must still preview with its unchanged version",reads(),r0)
        d.get_by_role("button",name="关闭对话框").click()
        expect(d).to_be_hidden()
        # Fast switch: close slow preview while loading, open the fast one.
        box=p.locator('.files-title input[type=search]')
        box.fill("预览_宽图.png")  # keep filter non-empty; reopen via search below
        box.fill("预览_慢速.txt")
        expect(p.locator(".file-line")).to_have_count(1,timeout=12000)
        r0=reads()
        click("核对 预览_慢速.txt")
        slow=detail_dialog()
        slow.get_by_role("tab",name="查看内容").click()
        expect(slow.locator(".preview-loading")).to_be_visible()
        slow.get_by_role("button",name="关闭对话框").click()
        expect(slow).to_be_hidden()
        box.fill("预览_快速.txt")
        expect(p.locator(".file-line")).to_have_count(1,timeout=12000)
        click("核对 预览_快速.txt")
        fast=detail_dialog()
        fast.get_by_role("tab",name="查看内容").click()
        expect(fast.locator(".preview-text")).to_have_text("快速文件乙",timeout=20000)
        assert reads()==r0+2
        p.wait_for_timeout(1500)
        expect(fast).to_be_visible()
        assert fast.locator(".preview-text").text_content()=="快速文件乙"
        assert "慢速" not in (fast.locator(".preview-text").text_content() or "")
        capture(p,"70-preview-text")
        fast.get_by_role("button",name="关闭对话框").click()
        expect(fast).to_be_hidden()
        # Closing or switching cancels the actual reader process.
        box.fill("取消等待.txt"); expect(p.locator(".file-line")).to_have_count(1,timeout=12000)
        r0=reads()
        click("核对 取消等待.txt"); d=detail_dialog()
        d.get_by_role("tab",name="查看内容").click()
        expect(d.locator(".preview-loading")).to_be_visible()
        deadline=time.time()+5
        while time.time()<deadline and not preview_workers(): p.wait_for_timeout(25)
        assert preview_workers(),"delayed preview worker should be running"
        t0=time.time()
        d.get_by_role("button",name="关闭对话框").click(); expect(d).to_be_hidden()
        while time.time()-t0<1.5 and preview_workers(): p.wait_for_timeout(20)
        elapsed=time.time()-t0
        assert not preview_workers(),("preview worker survived close",round(elapsed,3),preview_workers())
        print("preview-cancel-close secs",round(elapsed,3),flush=True)
        for name in ["取消甲.txt","取消乙.txt"]:
            box.fill(name); expect(p.locator(".file-line")).to_have_count(1,timeout=12000)
            click("核对 "+name); d=detail_dialog()
            d.get_by_role("tab",name="查看内容").click()
            expect(d.locator(".preview-loading")).to_be_visible()
            deadline=time.time()+2
            while time.time()<deadline and not preview_workers(): p.wait_for_timeout(20)
            d.get_by_role("button",name="关闭对话框").click(); expect(d).to_be_hidden()
        box.fill("取消快速.txt"); expect(p.locator(".file-line")).to_have_count(1,timeout=12000)
        click("核对 取消快速.txt"); d=detail_dialog()
        d.get_by_role("tab",name="查看内容").click()
        expect(d.locator(".preview-text")).to_have_text("取消后快速文件丙",timeout=15000)
        assert "取消甲" not in (d.locator(".preview-text").text_content() or "")
        deliver=time.time()
        while time.time()-deliver<1.5 and preview_workers(): p.wait_for_timeout(25)
        assert not preview_workers(),("residual preview workers after switching",preview_workers())
        print("preview-cancel-switch residual_workers",preview_workers(),flush=True)
        assert reads()==r0+4,("cancel fixtures each begin one read",reads(),r0)
        d.get_by_role("button",name="关闭对话框").click(); expect(d).to_be_hidden()
        # 7A: 归档前确认清单 (BatchList commit dialog) shares the same detail entry.
        box.fill("预览_")
        expect(p.locator(".file-line").first).to_be_visible()
        p.locator(".list-head.review-grid button").first.click()
        expect(p.locator(".bottom-actions .primary")).to_be_enabled()
        p.locator(".bottom-actions .primary").click()
        commit=p.get_by_role("dialog",name=re.compile("^归档所选的"))
        expect(commit).to_be_visible()
        rows_before=commit.locator(".summary-list > div").count()
        assert rows_before>=7,rows_before
        for name,key in [("预览_照片.jpg","jpg"),("预览_宽图.png","png"),("预览_UTF8.txt","utf8"),("预览_UTF16.txt","utf16"),("预览_GBK.txt","gbk"),("预览_超长.txt","long"),("预览_两页.pdf","pdf")]:
            row=commit.locator(".summary-list > div").filter(has_text=name)
            expect(row).to_have_count(1)
            r0=reads()
            row.get_by_role("button",name="查看 "+name+" 的详情").click()
            d=detail_dialog()
            assert d.get_by_role("tab",name="整理方案").get_attribute("aria-selected")=="true"
            assert d.locator(".preview-image").count()==0 and d.locator(".preview-text").count()==0
            assert d.get_by_role("button",name="定位原件").count()==1
            assert reads()==r0,("opening the commit detail must not read content",name)
            d.get_by_role("tab",name="查看内容").click()
            check(d,key)
            assert reads()==r0+1,(name,reads(),r0)
            if key=="png": capture(p,"71-batch-preview")
            d.get_by_role("button",name="关闭对话框").click()
            expect(d).to_be_hidden()
            expect(commit).to_be_visible()
            assert commit.locator(".summary-list > div").count()==rows_before
        q=commit.locator('.batch-tools input[type=search]')
        if q.count():
            q.fill("预览")
            row=commit.locator(".summary-list > div").filter(has_text="预览_宽图.png")
            expect(row).to_have_count(1)
            row.get_by_role("button",name="查看 预览_宽图.png 的详情").click()
            d=detail_dialog(); d.get_by_role("tab",name="查看内容").click(); check(d,"png")
            d.get_by_role("button",name="关闭对话框").click(); expect(d).to_be_hidden()
            expect(q).to_have_value("预览")
            q.fill("")
        commit.get_by_role("button",name="取消").click()
        expect(commit).to_be_hidden()
        # 7B: closing read permission makes normal files unreadable with zero reads.
        click("设置")
        p.locator("button.setting-row").filter(has_text="本机识别与标题命名").click()
        sw=p.get_by_role("switch",name="本机内容识别")
        expect(sw).to_have_attribute("aria-checked","true")
        sw.click()
        click("下一步"); click("确认样例"); click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("应用新设置")
        expect(button("预览已有文件")).to_be_visible(timeout=20000)
        click("预览已有文件")
        p.locator(".progress-veil").wait_for(state="hidden",timeout=30000)
        expect(p.locator(".file-line").first).to_be_visible(timeout=15000)
        r0=reads()
        d=open_in_review("预览_UTF8.txt")
        d.get_by_role("tab",name="查看内容").click()
        expect(d.locator(".preview-error")).to_contain_text("本机内容读取已关闭")
        assert d.locator(".preview-image").count()==0 and d.locator(".preview-text").count()==0
        assert reads()==r0
        d.get_by_role("button",name="关闭对话框").click(); expect(d).to_be_hidden()
        # Re-authorise content reading and re-scan.
        click("设置")
        p.locator("button.setting-row").filter(has_text="本机识别与标题命名").click()
        sw=p.get_by_role("switch",name="本机内容识别")
        expect(sw).to_have_attribute("aria-checked","false")
        sw.click()
        click("下一步"); click("确认样例"); click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("应用新设置")
        expect(button("预览已有文件")).to_be_visible(timeout=20000)
        click("预览已有文件")
        p.locator(".progress-veil").wait_for(state="hidden",timeout=30000)
        expect(p.locator(".file-line").first).to_be_visible(timeout=15000)
        before_state=preview_state()
        assert before_state["entries"]==[]
        assert before_state["indexing"]["phase"]=="idle" and before_state["indexing"]["saved"]==0
        assert before_state["vision"] is False
        def expect_reject(name,needle,delta,timeout=16000):
            r0=reads()
            d=open_in_review(name)
            assert d.get_by_role("button",name="定位原件").count()==1
            d.get_by_role("tab",name="查看内容").click()
            expect(d.locator(".preview-error")).to_contain_text(needle,timeout=timeout)
            assert d.locator(".preview-image").count()==0 and d.locator(".preview-text").count()==0
            assert d.get_by_role("button",name="定位原件").count()==1
            assert reads()==r0+delta,(name,reads(),r0,delta)
            d.get_by_role("button",name="关闭对话框").click()
            expect(d).to_be_hidden()
            assert p.locator(".preview-image, .preview-text").count()==0
        expect_reject("受保护_照片.jpg","受保护对象不读取内容",0)
        expect_reject("不支持.docx","暂不支持预览此格式",0)
        expect_reject("不支持_图片.webp","暂不支持预览此格式",0)
        expect_reject("超限.pdf","超过 24 MiB 预览上限",1)
        expect_reject("超像素.png","像素预算",1)
        expect_reject("加密.pdf","PDF 已加密",1)
        expect_reject("损坏.pdf","损坏",1)
        expect_reject("卡住.pdf","预览读取超时",1,timeout=12000)
        # Identity change after the plan was built: replace content without rescanning.
        r0=reads()
        d=open_in_review("替换.pdf")
        (source/"替换.pdf").write_bytes((fixtures/"advanced.pdf").read_bytes())
        d.get_by_role("tab",name="查看内容").click()
        expect(d.locator(".preview-error")).to_contain_text("身份已变化",timeout=8000)
        assert d.locator(".preview-image").count()==0
        assert reads()==r0
        d.get_by_role("button",name="关闭对话框").click(); expect(d).to_be_hidden()
        # Companion added after the scan: refused before reading with zero reads.
        r0=reads()
        (source/"配套预加.xmp").write_text("<xmp>late companion</xmp>",encoding="utf-8")
        d=open_in_review("配套预加.jpg")
        assert d.get_by_role("button",name="定位原件").count()==1
        d.get_by_role("tab",name="查看内容").click()
        expect(d.locator(".preview-error")).to_contain_text("整套保留原位",timeout=8000)
        expect(d.locator(".preview-error")).to_contain_text("同名字幕")
        assert d.locator(".preview-image").count()==0 and d.locator(".preview-text").count()==0
        assert reads()==r0,("pre-existing companion must be refused before reading",reads(),r0)
        d.get_by_role("button",name="关闭对话框").click(); expect(d).to_be_hidden()
        # Companion appears while the reader is working: result discarded, one read attempt.
        r0=reads()
        d=open_in_review("配套延迟.jpg")
        d.get_by_role("tab",name="查看内容").click()
        expect(d.locator(".preview-loading")).to_be_visible()
        (source/"配套延迟.xmp").write_text("<xmp>during read</xmp>",encoding="utf-8")
        expect(d.locator(".preview-error")).to_contain_text("整套保留原位",timeout=25000)
        expect(d.locator(".preview-error")).to_contain_text("预览结果已丢弃")
        assert d.locator(".preview-image").count()==0 and d.locator(".preview-text").count()==0
        assert reads()==r0+1,("companion during read still counts one read attempt",reads(),r0)
        d.get_by_role("button",name="关闭对话框").click(); expect(d).to_be_hidden()
        # Reopening after the companion exists is refused with zero reads.
        r0=reads()
        d=open_in_review("配套延迟.jpg")
        d.get_by_role("tab",name="查看内容").click()
        expect(d.locator(".preview-error")).to_contain_text("整套保留原位",timeout=8000)
        assert d.locator(".preview-image").count()==0
        assert reads()==r0
        d.get_by_role("button",name="关闭对话框").click(); expect(d).to_be_hidden()
        # No moves, indexing, OCR/enhanced model use or preview files on disk.
        after_state=preview_state()
        assert after_state["entries"]==[]
        assert after_state["indexing"]["phase"]=="idle" and after_state["indexing"]["saved"]==0
        assert after_state["vision"] is False
        assert after_state["ocr"]==before_state["ocr"] and after_state["paddle"]==before_state["paddle"]
        assert not (root/"profile"/"models").exists()
        assert not [f for f in (root/"profile").rglob("*") if f.is_file() and f.suffix.lower() in (".png",".jpg",".jpeg",".pdf",".webp",".bmp")]
        assert not [pr.info.get("name") for pr in psutil.process_iter(["name"]) if (pr.info.get("name") or "").lower()=="sift-vision.exe"]
        assert not preview_workers()
        assert {f.name for f in source.iterdir()}==initial_names|{"配套预加.xmp","配套延迟.xmp"}
        for name,(digest,mtime) in baseline.items():
            st=(source/name).stat()
            assert hashlib.sha256((source/name).read_bytes()).hexdigest()==digest,name
            assert st.st_mtime_ns==mtime,name
        assert reads()>=9
        assert measured["jpg"]==(1280,960) and measured["png"]==(1280,720),measured
        assert max(measured["pdf"])<=1280 and abs(measured["pdf"][0]/measured["pdf"][1]-400/533)<0.02,measured
        print("PASS preview: 7A/7B verified in review list and commit confirmation;",
              "display",env_info,"outputs",{k:list(v) for k,v in measured.items()},
              "png_ihdr_matches_meta",True,
              "originals_sha256_mtime",len(baseline),"baseline",baseline_digest[:16],
              "paddle",before_state["paddle"],"ocr0 vision0 index0 moves0 copies0 reads",reads(),flush=True)
        return
    if case=="selection":
        import psutil
        user=root/"模拟用户"; source=user/"下载"
        def sized(text,n):
            b=text.encode("utf-8")
            assert len(b)<=n,(len(b),n)
            return b+b"."*(n-len(b))
        unchanged=source/"unchanged.txt"; edited=source/"edited.txt"; replaced=source/"replaced.txt"
        unchanged.write_bytes(sized("unchanged content stays",33))
        edited.write_bytes(sized("edited-original",19))
        replaced.write_bytes(sized("replaced-original",21))
        unchanged_hash=hashlib.sha256(unchanged.read_bytes()).hexdigest()
        unchanged_mtime=unchanged.stat().st_mtime_ns
        ino_before={p.name:os.stat(p).st_ino for p in [unchanged,edited,replaced]}
        size_before={p.name:p.stat().st_size for p in [unchanged,edited,replaced]}
        assert size_before["edited.txt"]==19 and size_before["replaced.txt"]==21,size_before
        click("开始设置")
        for _ in range(4): click("下一步")
        click("确认样例"); click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("完成设置并启用")
        expect(button("预览已有文件")).to_be_visible(timeout=20000)
        click("预览已有文件")
        p.locator(".progress-veil").wait_for(state="hidden",timeout=30000)
        expect(p.locator(".file-line")).to_have_count(3,timeout=15000)
        p.locator(".list-head.review-grid button").first.click()
        expect(p.locator(".file-line.ticked")).to_have_count(3)
        expect(p.locator(".bottom-actions .primary")).to_contain_text("确认归档 3 项")
        # In-place edit (same file id, 19 B -> 35 B) and same-path replacement
        # (new file id, 21 B -> 41 B); unchanged.txt stays untouched.
        edited.write_bytes(sized("edited-in-place-longer-content",35))
        moved=root/"移出原件"; moved.mkdir()
        shutil.move(str(replaced), str(moved/"replaced.txt"))
        replaced.write_bytes(sized("replaced-new-file-after-move",41))
        ino_after={p.name:os.stat(p).st_ino for p in [unchanged,edited,replaced]}
        size_after={p.name:p.stat().st_size for p in [unchanged,edited,replaced]}
        assert ino_after["edited.txt"]==ino_before["edited.txt"],(ino_before,ino_after)
        assert ino_after["replaced.txt"]!=ino_before["replaced.txt"],(ino_before,ino_after)
        assert size_after=={"unchanged.txt":33,"edited.txt":35,"replaced.txt":41},size_after
        print("selection-identities",{"edited_same_id":ino_after["edited.txt"]==ino_before["edited.txt"],"replaced_new_id":ino_after["replaced.txt"]!=ino_before["replaced.txt"],"sizes_before":size_before,"sizes_after":size_after},flush=True)
        p.wait_for_timeout(8800)
        click("重新扫描")
        p.locator(".progress-veil").wait_for(state="hidden",timeout=30000)
        expect(p.locator(".file-line")).to_have_count(3,timeout=15000)
        expect(p.locator(".file-line.ticked")).to_have_count(1)
        ticked=p.locator(".file-line.ticked")
        expect(ticked).to_contain_text("unchanged.txt")
        expect(ticked).not_to_contain_text("edited.txt")
        expect(ticked).not_to_contain_text("replaced.txt")
        expect(p.locator(".bottom-actions .primary")).to_contain_text("确认归档 1 项")
        p.locator(".bottom-actions .primary").click()
        commit=p.get_by_role("dialog",name=re.compile("^归档所选的"))
        expect(commit).to_be_visible()
        expect(commit.locator(".summary-list > div")).to_have_count(1)
        expect(commit.locator(".summary-list")).to_contain_text("unchanged.txt")
        commit.get_by_role("button",name="取消").click()
        expect(commit).to_be_hidden()
        assert hashlib.sha256(unchanged.read_bytes()).hexdigest()==unchanged_hash
        assert unchanged.stat().st_mtime_ns==unchanged_mtime
        assert {f.name for f in source.iterdir()}=={"unchanged.txt","edited.txt","replaced.txt"}
        assert (moved/"replaced.txt").read_bytes()==sized("replaced-original",21)
        state=p.evaluate("() => window.__TAURI_INTERNALS__.invoke('request', {req:{op:'state'}})")
        assert state.get("entries")==[]
        print("PASS selection: only unchanged.txt inherited the selection after rescan; edited/replaced were not selected",flush=True)
        return
    if case=="undo_failed":
        import sqlite3
        session=p.context.new_cdp_session(p)
        session.send("Emulation.setDeviceMetricsOverride",{"width":900,"height":630,"deviceScaleFactor":1,"mobile":False})
        user=root/"模拟用户"
        source=user/"下载"
        archived=user/"文档"/"来自下载"
        files={
            "keepA.txt":b"original keepA",
            "keepB.txt":b"original keepB",
            "okC.txt":b"original okC",
            "editMe.txt":b"original editMe",
            "legacyOk.txt":b"original legacyOk",
        }
        for name,body in files.items():(source/name).write_bytes(body)
        click("开始设置")
        for _ in range(4):click("下一步")
        click("确认样例");click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("完成设置并启用")
        expect(button("预览已有文件")).to_be_visible(timeout=20000)
        click("预览已有文件")
        expect(p.locator(".file-line")).to_have_count(5,timeout=15000)
        for name in ("keepA.txt","keepB.txt","okC.txt"):
            p.get_by_role("button",name="选择 "+name,exact=True).click()
        click("确认归档 3 项");click("确认移动")
        expect(button("预览已有文件")).to_be_visible(timeout=20000)
        assert all((archived/name).read_bytes()==files[name] for name in ("keepA.txt","keepB.txt","okC.txt"))
        assert all((source/name).read_bytes()==files[name] for name in ("editMe.txt","legacyOk.txt"))
        (source/"keepA.txt").write_bytes(b"placeholder keepA")
        (source/"keepB.txt").write_bytes(b"placeholder keepB")
        click("整理历史")
        expect(p.locator(".file-line")).to_have_count(3)
        click("选择全部可撤销记录");click("撤销所选");click("确认撤销")
        expect(p.locator("dialog")).to_contain_text("已恢复 1 项",timeout=15000)
        expect(p.locator("dialog")).to_contain_text("2 项需要复核")
        expect(p.locator("dialog")).to_contain_text("原名被占用")
        expect(p.locator("dialog .issues li")).to_have_count(2)
        issues=p.locator("dialog .issues li").all_text_contents()
        assert any("keepA.txt" in t for t in issues) and any("keepB.txt" in t for t in issues),issues
        assert all("原名被占用" in t for t in issues),issues
        capture(p,"64-undo-failed-report")
        for name,placeholder in (("keepA.txt",b"placeholder keepA"),("keepB.txt",b"placeholder keepB")):
            assert (source/name).read_bytes()==placeholder
            assert (archived/name).read_bytes()==files[name]
        assert (source/"okC.txt").read_bytes()==files["okC.txt"]
        assert not (archived/"okC.txt").exists()
        click("知道了")
        expect(p.locator(".state.moved.undo-failed")).to_have_count(2,timeout=10000)
        click("需复核 2")
        expect(p.locator(".file-line")).to_have_count(2)
        expect(p.locator(".file-line").filter(has_text="okC.txt")).to_have_count(0)
        click("全部")
        expect(p.locator(".file-line")).to_have_count(3)
        expect(p.locator(".state.moved.undo-failed").first).to_have_text("已归档 · 撤销未完成")
        expect(p.locator(".undo-failed-reason")).to_have_count(2)
        assert all("原名被占用" in t for t in p.locator(".undo-failed-reason").all_text_contents())
        assert "原名被占用" in (p.locator(".state.moved.undo-failed").first.get_attribute("title") or "")
        restored=p.locator(".file-line").filter(has_text="okC.txt")
        expect(restored.locator(".state.undone")).to_have_attribute("title","已按原名放回原位置，无需再次撤销。")
        restored.locator(".state.undone").press("Enter")
        expect(p.locator("dialog")).to_contain_text("已按原名放回原位置")
        expect(p.locator("dialog")).to_contain_text(str(source/"okC.txt"))
        expect(button("撤销此项")).to_have_count(0)
        expect(button("在资源管理器中定位")).to_be_enabled()
        click("关闭对话框")
        click("已归档")
        expect(p.locator(".file-line")).to_have_count(2)
        click("全部")
        expect(p.locator(".file-line")).to_have_count(3)
        box=p.locator("input[type=search]")
        box.fill("需复核")
        expect(p.locator(".file-line")).to_have_count(2)
        expect(p.locator(".file-line").filter(has_text="okC.txt")).to_have_count(0)
        box.fill("撤销未完成")
        expect(p.locator(".file-line")).to_have_count(2)
        box.fill("")
        expect(p.locator(".file-line")).to_have_count(3)
        p=restart()
        click=lambda name:p.get_by_role("button",name=name,exact=True).first.click()
        button=lambda name:p.get_by_role("button",name=name,exact=True)
        expect(button("整理历史")).to_be_visible(timeout=20000)
        click("整理历史")
        expect(p.locator(".file-line")).to_have_count(3)
        expect(p.locator(".state.moved.undo-failed")).to_have_count(2)
        expect(p.locator(".state.moved.undo-failed").first).to_have_text("已归档 · 撤销未完成")
        capture(p,"65-undo-failed-history")
        row=lambda name:p.locator(".file-line").filter(has_text=name).first
        row("keepA.txt").locator(".file-identity").click()
        expect(p.locator("dialog")).to_contain_text("撤销未完成")
        expect(p.locator("dialog")).to_contain_text("原名被占用")
        expect(p.locator("dialog")).to_contain_text("失败时间")
        expect(p.locator("dialog")).to_contain_text("处理建议")
        expect(p.locator("dialog")).to_contain_text("占位文件")
        expect(button("重试撤销")).to_be_visible()
        capture(p,"66-undo-failed-detail")
        click("关闭对话框")
        placeholders=root/"placeholders";placeholders.mkdir()
        (source/"keepA.txt").rename(placeholders/"keepA.txt")
        (source/"keepB.txt").rename(placeholders/"keepB.txt")
        for name in ("keepA.txt","keepB.txt"):
            row(name).locator(".file-identity").click()
            expect(button("重试撤销")).to_be_visible()
            click("重试撤销")
            expect(p.locator("dialog")).to_contain_text("撤销 1 项归档？")
            click("确认撤销")
            expect(row(name).locator(".state.undone")).to_be_visible(timeout=12000)
            assert (source/name).read_bytes()==files[name]
            assert not (archived/name).exists()
        expect(p.locator(".state.moved.undo-failed")).to_have_count(0)
        expect(p.locator(".file-line .undone")).to_have_count(3)
        box=p.locator("input[type=search]")
        box.fill("撤销未完成")
        expect(p.locator(".file-line")).to_have_count(0)
        box.fill("")
        expect(p.locator(".file-line")).to_have_count(3)
        click("返回圆环")
        click("预览已有文件")
        expect(p.locator(".file-line")).to_have_count(5,timeout=15000)
        click("选择全部可归档文件")
        expect(button("确认归档 2 项")).to_be_enabled()
        click("确认归档 2 项");click("确认移动")
        expect(button("预览已有文件")).to_be_visible(timeout=20000)
        assert (archived/"editMe.txt").read_bytes()==files["editMe.txt"]
        assert (archived/"legacyOk.txt").read_bytes()==files["legacyOk.txt"]
        click("整理历史")
        expect(p.locator(".file-line")).to_have_count(5)
        box=p.locator("input[type=search]")
        box.fill("editMe.txt")
        expect(p.locator(".file-line")).to_have_count(1)
        (archived/"editMe.txt").write_bytes(b"edited after archive")
        row("editMe.txt").locator(".file-identity").click()
        expect(button("撤销此项")).to_be_visible()
        expect(button("重试撤销")).to_have_count(0)
        click("撤销此项");click("确认撤销")
        expect(p.locator("dialog")).to_contain_text("已恢复 0 项",timeout=15000)
        expect(p.locator("dialog")).to_contain_text("已被编辑")
        expect(p.locator("dialog .issues li")).to_have_count(1)
        capture(p,"67-undo-modified-report")
        click("知道了")
        expect(p.locator(".state.moved.undo-failed")).to_have_count(1,timeout=10000)
        expect(p.locator(".state.moved.undo-failed")).to_have_text("已归档 · 撤销未完成")
        expect(p.locator(".undo-failed-reason")).to_contain_text("已被编辑")
        row("editMe.txt").locator(".file-identity").click()
        expect(p.locator("dialog")).to_contain_text("已被编辑")
        expect(p.locator("dialog")).to_contain_text("失败时间")
        expect(p.locator("dialog")).to_contain_text("核对")
        expect(button("重试撤销")).to_be_visible()
        click("关闭对话框")
        box.fill("")
        expect(p.locator(".file-line")).to_have_count(5)
        def legacy_db():
            db=root/"profile"/"sift.sqlite3"
            cx=sqlite3.connect(db,timeout=10)
            found=0
            for rid,data in list(cx.execute("SELECT id,data FROM journal")):
                obj=json.loads(data)
                if obj["entry"]["source"].replace("\\","/").endswith("/legacyOk.txt"):
                    entry=obj["entry"]
                    assert entry["status"]=="moved",entry
                    assert "undoError" not in entry and "undoFailedAt" not in entry,entry
                    obj["entry"].pop("undoError",None);obj["entry"].pop("undoFailedAt",None)
                    cx.execute("UPDATE journal SET data=? WHERE id=?",(json.dumps(obj,ensure_ascii=False),rid))
                    cx.commit()
                    found+=1
            cx.close()
            assert found==1,found
        p=restart(legacy_db)
        click=lambda name:p.get_by_role("button",name=name,exact=True).first.click()
        button=lambda name:p.get_by_role("button",name=name,exact=True)
        expect(button("整理历史")).to_be_visible(timeout=20000)
        click("整理历史")
        box=p.locator("input[type=search]")
        box.fill("editMe.txt")
        expect(p.locator(".state.moved.undo-failed")).to_have_count(1)
        row("editMe.txt").locator(".file-identity").click()
        expect(p.locator("dialog")).to_contain_text("已被编辑")
        expect(button("重试撤销")).to_be_visible()
        click("关闭对话框")
        box.fill("已归档")
        expect(p.locator(".file-line")).to_have_count(2)
        box.fill("legacyOk.txt")
        expect(p.locator(".file-line")).to_have_count(1)
        expect(p.locator(".file-line .state.moved")).to_have_count(1)
        expect(p.locator(".state.moved.undo-failed")).to_have_count(0)
        expect(p.locator(".file-line .state")).to_have_text("已归档")
        row("legacyOk.txt").locator(".file-identity").click()
        expect(button("撤销此项")).to_be_visible()
        expect(button("重试撤销")).to_have_count(0)
        expect(p.locator("dialog")).not_to_contain_text("撤销未完成")
        click("撤销此项");click("确认撤销")
        expect(row("legacyOk.txt").locator(".state.undone")).to_be_visible(timeout=12000)
        assert (source/"legacyOk.txt").read_bytes()==files["legacyOk.txt"]
        assert not (archived/"legacyOk.txt").exists()
        box.fill("editMe.txt")
        expect(p.locator(".state.moved.undo-failed")).to_have_count(1)
        expect(p.locator(".undo-failed-reason")).to_contain_text("已被编辑")
        capture(p,"68-undo-failed-legacy")
        print("PASS undo_failed",flush=True)
        return
    if case=="media":
        from PIL import Image
        user=root/"模拟用户";source=user/"下载"
        def mp3(title):
            body=b""
            for tag,name in [(b"TIT2",title),(b"TPE1","青木乐团"),(b"TALB","北岸来信")]:
                text=b"\x03"+name.encode()
                body+=tag+len(text).to_bytes(4,"big")+bytes(2)+text
            assert len(body)<128
            return b"ID3\x03"+bytes(5)+bytes([len(body)])+body
        music=[("001.mp3","海上日落"),("002.mp3","雨后散步")]
        for name,title in music:(source/name).write_bytes(mp3(title))
        cover=Image.new("RGB",(120,100),"#527acd")
        exif=Image.Exif();exif[0x8769]={0x9003:"2025:10:08 09:33:11"}
        cover.save(source/"IMG_2491.jpg",exif=exif)
        protected=["春季纪录片.mp4","春季纪录片.zh-CN.srt","分卷.7z.003","分卷.7z.004","旅行相册.jpg","旅行相册.xmp"]
        for name in protected:(source/name).write_bytes(b"preserved")
        click("开始设置")
        for _ in range(3):click("下一步")
        p.get_by_role("switch",name="本机内容识别").click()
        p.get_by_role("switch",name="按标题建议命名").click()
        p.get_by_role("switch",name="识别音乐标签与拍摄时间").click()
        click("下一步");click("确认样例");click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("完成设置并启用")
        click("预览已有文件");click("识别下一批标题")
        expect(p.locator(".file-line").filter(has_text="IMG_2491")).to_contain_text("2025-10-08_09-33-11.jpg", timeout=25000)
        expect(p.locator(".file-line .state.protected")).to_have_count(6)
        click("选择全部可归档文件")
        expect(button("确认归档 3 项")).to_be_enabled()
        capture(p,"55-media")
        click("确认归档 3 项");click("确认移动")
        expect(button("预览已有文件")).to_be_visible(timeout=15000)
        for name,title in music:
            assert (user/"音乐"/"专辑"/"青木乐团"/"北岸来信"/f"青木乐团 - {title}.mp3").read_bytes()==mp3(title)
        assert (user/"图片"/"拍摄照片"/"2025"/"10"/"2025-10-08_09-33-11.jpg").is_file()
        click("撤销上次归档");click("确认撤销")
        expect(p.locator(".toast")).to_contain_text("已恢复 3 项",timeout=15000)
        assert all((source/name).read_bytes()==b"preserved" for name in protected)
        print("PASS media",flush=True)
        return
    if case=="habits":
        user=root/"模拟用户";source=user/"下载"
        for k in range(32):
            (source/f"{k:04}.md").write_text(f"# 北辰计划_交付说明第{k:02}版",encoding="utf-8")
        click("开始设置")
        for _ in range(3):click("下一步")
        p.get_by_role("switch",name="本机内容识别").click()
        p.get_by_role("switch",name="按标题建议命名").click()
        p.get_by_role("switch",name="打开预览时自动识别").click()
        click("下一步");click("确认样例");click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("完成设置并启用")
        click("预览已有文件")
        expect(button("更新预览")).to_be_visible(timeout=30000)
        click("更新预览")
        p.locator(".group-strip button").filter(has_text="北辰计划").first.click()
        click("确认归档 32 项");click("确认移动")
        expect(button("预览已有文件")).to_be_visible(timeout=30000)
        click("设置");click("查看习惯")
        expect(p.locator("dialog")).to_contain_text("北辰计划")
        expect(p.locator("dialog")).to_contain_text("32 份")
        capture(p,"54-habits")
        click("忘记这条");click("确认忘记")
        expect(p.locator("dialog")).to_contain_text("还没有可参考的习惯")
        click("关闭对话框")
        click("整理历史");expect(p.locator(".file-line")).to_have_count(32)
        p.locator(".brand").click()
        click("撤销上次归档");click("确认撤销")
        expect(p.locator(".toast")).to_contain_text("已恢复 32 项",timeout=30000)
        assert len(list(source.glob("*.md")))==32
        print("PASS habits",flush=True)
        return
    if case=="many":
        session=p.context.new_cdp_session(p)
        session.send("Emulation.setDeviceMetricsOverride",{"width":900,"height":630,"deviceScaleFactor":1,"mobile":False})
        user=root/"模拟用户"
        source=user/"下载"
        count=160
        names=[f"春风{i:03}计划_{suffix}.txt" for i in range(count) for suffix in ["预算","总结","草稿"]]
        for name in names: (source/name).write_text(name,encoding="utf-8")
        (source/"编程"/".git").mkdir(parents=True)
        (source/"编程"/"keep.txt").write_text("keep",encoding="utf-8")
        click("开始设置")
        for _ in range(4):click("下一步")
        expect(p.locator(".discovered-set").first).to_be_visible(timeout=20000)
        p.get_by_placeholder("搜组名或样本名").fill("春风143")
        expect(p.locator(".discovered-set")).to_have_count(1)
        click("确认样例");click("开始只读试跑")
        p.get_by_placeholder("搜索试跑清单").fill("春风128")
        expect(p.locator(".trial-row")).to_have_count(3)
        p.get_by_placeholder("搜索试跑清单").fill("")
        click("下一页试跑")
        expect(p.get_by_text("2 / 21",exact=True)).to_be_visible()
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("完成设置并启用")
        click("预览已有文件")
        click("查看全部 160 组")
        expect(p.locator(".dossier-browser button.dossier")).to_have_count(24)
        capture(p,"50-all-groups")
        p.locator("dialog input").fill("春风133")
        expect(p.locator(".dossier-browser button.dossier")).to_have_count(1)
        p.locator(".dossier-browser button.dossier").first.click()
        expect(p.locator(".file-line.ticked")).to_have_count(3)
        click("确认归档 3 项")
        assert all("春风133" in t for t in p.locator(".summary-list strong").all_text_contents())
        click("取消")
        click("取消分组筛选")
        click("选择全部可归档文件")
        click("确认归档 480 项")
        expect(p.locator(".summary-list>div")).to_have_count(30)
        capture(p,"51-confirm-scale")
        p.locator("dialog input[type=search]").fill("春风093")
        expect(p.locator(".summary-list>div")).to_have_count(3)
        expect(button("确认移动")).to_be_disabled()
        p.locator("dialog input[type=search]").fill("")
        click("确认移动")
        expect(p.locator(".batch-progress")).to_be_visible()
        capture(p,"52-live-batch",220)
        click("处理完当前文件后停止")
        expect(p.locator("dialog")).to_contain_text("尚未处理",timeout=40000)
        capture(p,"53-stop-batch")
        click("知道了")
        moved=[f for f in (user/"文档").rglob("*.txt")]
        assert 0<len(moved)<len(names),len(moved)
        assert len(moved)+len(list(source.glob("*.txt")))==len(names)
        click("返回圆环")
        click("撤销上次归档")
        click("确认撤销")
        expect(p.locator(".toast")).to_contain_text(f"已恢复 {len(moved)} 项",timeout=30000)
        assert all((source/name).read_text(encoding="utf-8")==name for name in names)
        assert (source/"编程"/"keep.txt").read_text(encoding="utf-8")=="keep"
        print("PASS many",len(moved),"safely stopped and restored",flush=True)
        return
    if case=="twins":
        user=root/"模拟用户"
        source=user/"下载"
        target=user/"文档"/"北辰计划"
        target.mkdir()
        documents=["北辰计划_清单.pdf","预算_北辰计划.docx","北辰计划_现场.png"]
        same=["carryover.zip","carryover(1).zip"]
        other=["carryover(2).zip","BetterGI.OnlineInst.r223.exe"]
        for i,name in enumerate(documents):(source/name).write_bytes(("dossier:"+name).encode())
        for name in same:(source/name).write_bytes(b"exact-match")
        (source/other[0]).write_bytes(b"not-a-match")
        (source/other[1]).write_bytes(b"exact-match")
        click("开始设置")
        for _ in range(3):click("下一步")
        p.get_by_role("switch",name="本机内容识别").click()
        click("下一步");click("确认样例");click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("完成设置并启用")
        click("预览已有文件")
        click("核对重复文件")
        click("开始只读比对")
        expect(p.locator("dialog .duplicate-block")).to_have_count(1)
        assert set(p.locator("dialog .duplicate-file strong").all_text_contents())==set(same)
        capture(p,"48-twins")
        click("关闭对话框")
        assert set(f.name for f in source.iterdir())==set(documents+same+other)
        click("核对已有目录")
        expect(p.locator("dialog")).to_contain_text("北辰计划")
        capture(p,"49-existing")
        click("检查这 3 份的去向")
        expect(p.locator("dialog .summary-list strong")).to_have_count(3)
        assert not list(target.iterdir())
        click("确认移动")
        expect(p.locator(".toast")).to_contain_text("已归档 3 项",timeout=20000)
        assert set(f.name for f in target.iterdir())==set(documents)
        click("撤销上次归档");click("确认撤销")
        expect(p.locator(".toast")).to_contain_text("已恢复 3 项",timeout=20000)
        assert target.is_dir() and not list(target.iterdir())
        assert set(f.name for f in source.iterdir())==set(documents+same+other)
        print("PASS twins",flush=True)
        return
    if case=="background":
        user=root/"模拟用户"
        source=user/"下载"
        for n in range(140):
            (source/f"{n:03}.txt").write_text(f"北辰计划_项目周报第{n:03}期",encoding="utf-8")
        for name in ("BetterGI.OnlineInst.r223.exe","carryover.zip"):
            (source/name).write_bytes(name.encode())
        (source/"工程"/".git").mkdir(parents=True)
        (source/"工程"/"原始.txt").write_text("工程目录原件",encoding="utf-8")
        click("开始设置")
        for _ in range(3):click("下一步")
        p.get_by_role("switch",name="本机内容识别").click()
        p.get_by_role("switch",name="按标题建议命名").click()
        p.get_by_role("switch",name="保留本机标题索引").click()
        capture(p,"40-local-memory")
        assert p.locator(".brand").bounding_box()["x"]>=0
        click("下一步")
        click("确认样例");click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("完成设置并启用")
        click("预览已有文件")
        click("后台识别全部标题")
        expect(button("暂停识别")).to_be_visible()
        click("暂停识别");expect(button("继续识别")).to_be_visible()
        capture(p,"41-index-paused")
        click("继续识别")
        click("返回圆环")
        expect(p.locator(".index-status")).to_be_visible()
        capture(p,"42-index-ring")
        expect(p.locator(".index-status")).to_contain_text("识别完成",timeout=90000)
        p.locator(".index-status").click()
        chip=p.locator(".group-strip button").filter(has_text="北辰计划").first
        expect(chip).to_contain_text("140",timeout=18000)
        chip.click()
        expect(button("确认归档 140 项")).to_be_visible()
        capture(p,"43-dossier")
        click("确认归档 140 项");expect(p.locator("dialog .batch-summary")).to_contain_text("北辰计划")
        click("确认移动")
        expect(button("预览已有文件")).to_be_visible(timeout=60000)
        capture(p,"44-archive-ring")
        assert len(list((user/"文档"/"项目资料"/"北辰计划").glob("*.txt")))==140
        assert (source/"工程"/"原始.txt").read_text(encoding="utf-8")=="工程目录原件"
        assert (source/"carryover.zip").exists() and (source/"BetterGI.OnlineInst.r223.exe").exists()
        click("撤销上次归档")
        click("确认撤销")
        expect(button("预览已有文件")).to_be_visible(timeout=60000)
        expect(p.locator(".toast")).to_contain_text("已恢复 140 项",timeout=60000)
        assert all((source/f"{n:03}.txt").read_text(encoding="utf-8")==f"北辰计划_项目周报第{n:03}期" for n in range(140))
        print("PASS background",flush=True)
        return
    if case=="misgroup":
        user,source,trips,packages,other=setup_mixed(p,root,click)
        p.locator(".toast").wait_for(state="hidden",timeout=9000)
        click("预览已有文件")
        expect(p.locator(".file-line")).to_have_count(len(trips+packages+other))
        chip=lambda label:p.locator(".group-strip button").filter(has_text=label).first
        expect(chip("行程出行")).to_have_text("行程出行10")
        expect(chip("压缩包")).to_have_text("压缩包4")
        expect(chip("可执行程序")).to_have_text("可执行程序2")
        capture(p,"27-separated")
        chip("压缩包").click()
        expect(p.locator(".file-line")).to_have_count(4)
        assert set(p.locator(".file-line .file-identity strong").all_text_contents())==set(packages[1:])
        click("确认归档 4 项")
        expect(p.locator("dialog .batch-summary")).to_contain_text("安装包与压缩包")
        assert set(p.locator("dialog .summary-list strong").all_text_contents())==set(packages[1:])
        capture(p,"28-archives")
        click("取消")
        click("查看全部")
        expect(button("确认归档")).to_be_disabled()
        chip("行程出行").click()
        expect(p.locator(".file-line")).to_have_count(10)
        assert set(p.locator(".file-line .file-identity strong").all_text_contents())==set(trips)
        expect(p.locator(".file-line.ticked")).to_have_count(10)
        capture(p,"29-travel")
        click("确认归档 10 项")
        expect(p.locator("dialog .batch-summary")).to_contain_text("文档 / 行程出行")
        assert set(p.locator("dialog .summary-list strong").all_text_contents())==set(trips)
        assert all("行程出行" in t for t in p.locator("dialog .summary-list small").all_text_contents())
        capture(p,"30-travel-confirm")
        click("确认移动")
        expect(button("预览已有文件")).to_be_visible(timeout=20000)
        assert {f.name for f in (user/"文档"/"行程出行").iterdir()}==set(trips)
        assert not (source/"安装包与压缩包").exists()
        for name in packages+other:assert (source/name).read_bytes()==("isolated-"+name).encode()
        click("整理历史")
        expect(p.locator(".file-line")).to_have_count(10)
        click("选择全部可撤销记录")
        click("撤销所选")
        click("确认撤销")
        expect(p.locator(".file-line .undone")).to_have_count(10)
        for name in packages+other+trips:assert (source/name).read_bytes()==("isolated-"+name).encode()
        print("PASS misgroup: screened 20 files, picked exactly 10 travel documents, restored 10; other 10 unchanged",flush=True)
        return
    if case=="autosort":
        # #5 / 5A + 5B: old file before enable, direct copy, completed download,
        # pause/resume, target directory replaced during grace, auto authorization off,
        # then a separate sample-driven (topics) automatic archive with negative cases.
        os.environ["SIFT_TRACE_AUTO"]="1"
        user=root/"模拟用户"; source=user/"下载"
        target=user/"文档"/"来自下载"/"new.pdf"
        (source/"old.pdf").write_bytes(b"old-before-enable")
        click("开始设置")
        click("下一步")  # routes
        switch=lambda name:p.get_by_role("switch",name=name)
        if switch("文档按类型自动移动").get_attribute("aria-checked")!="true":
            switch("文档按类型自动移动").click()
        click("下一步")  # auto degree
        p.get_by_label("下载后等待时间").select_option("10")
        click("下一步")  # recognition
        click("下一步")  # samples
        click("确认样例");click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("完成设置并启用")
        expect(button("预览已有文件")).to_be_visible(timeout=20000)
        p.locator(".toast").wait_for(state="hidden",timeout=9000)
        # Case 1: pre-existing files are reported separately and stay in place.
        expect(p.locator(".preview-existing .legacy-count")).to_have_text("1",timeout=8000)
        expect(p.locator(".coach-bubble")).to_contain_text("保留原位")
        assert (source/"old.pdf").read_bytes()==b"old-before-enable"
        capture(p,"70-old-files")
        # Reuse the settings rows. Keep technical scopes off the home screen.
        expect(p.locator(".home")).not_to_contain_text("自动整理范围")
        click("设置")
        expect(p.locator(".effective-scope")).to_contain_text("文档")
        expect(p.locator(".effective-scope")).to_contain_text("等待 10 秒")
        capture(p,"71-scope")
        click("位置与去向")
        expect(p.locator(".source-state").first).to_have_text("正在监听")
        capture(p,"71b-sources")
        click("返回圆环")
        # Case 4: a direct copy only explains the missing completion signal and opens pending.
        (source/"copy.pdf").write_bytes(b"copied-after-enable")
        expect(p.locator(".receipt")).to_contain_text("未检测到下载完成",timeout=15000)
        expect(p.locator(".receipt")).to_contain_text("查看待核对项")
        expect(p.locator(".receipt")).not_to_contain_text("调整授权")
        assert (source/"copy.pdf").read_bytes()==b"copied-after-enable"
        expect(p.locator(".home-foot .legacy-count")).to_have_text("1")
        capture(p,"72-copy-unverified")
        # Case 3: segmented .crdownload renamed to .pdf waits out grace and moves once.
        tmp=source/"new.pdf.crdownload"
        with open(tmp,"wb") as f:
            f.write(b"chunk-1");f.flush();p.wait_for_timeout(700)
            f.write(b"chunk-2");f.flush()
        p.wait_for_timeout(500)
        assert not target.exists() and tmp.exists()
        tmp.rename(source/"new.pdf")
        expect(p.locator(".receipt")).to_contain_text("还需等",timeout=6000)
        assert not target.exists()
        capture(p,"73-waiting")
        for _ in range(80):
            if target.exists():break
            p.wait_for_timeout(300)
        assert target.read_bytes()==b"chunk-1chunk-2"
        assert not (source/"new.pdf").exists()
        assert (source/"old.pdf").exists() and (source/"copy.pdf").exists()
        # Blocked copy outranks the last success receipt: home explains the new file.
        expect(p.locator(".receipt")).to_contain_text("copy.pdf",timeout=12000)
        expect(p.locator(".receipt")).to_contain_text("未检测到下载完成，已保留原位")
        expect(p.locator(".receipt")).not_to_contain_text("已移入")
        expect(p.locator(".receipt")).not_to_contain_text("调整授权")
        expect(p.locator(".attention")).to_contain_text("1 待核对")
        capture(p,"74-blocked-over-last")
        # The success record is still one entry in history.
        click("整理历史")
        expect(p.locator(".file-line")).to_have_count(1)
        expect(p.locator(".file-line")).to_contain_text("new.pdf")
        capture(p,"75-history-one")
        click("返回圆环")
        # Clear the blocked copy from pending so the retained success receipt is shown.
        expect(p.locator(".receipt")).to_contain_text("查看待核对项",timeout=8000)
        p.locator(".receipt .auto-action").filter(has_text="查看待核对项").click()
        expect(p.locator(".file-line")).to_have_count(1)
        p.locator('button[aria-label="选择 copy.pdf"]').click()
        p.locator(".bottom-actions button").filter(has_text="保留原位").click()
        expect(p.locator(".file-line")).to_have_count(0,timeout=8000)
        click("返回圆环")
        expect(p.locator(".receipt")).to_contain_text("已移入「文档 / 来自下载」",timeout=8000)
        expect(p.locator(".receipt")).to_contain_text("new.pdf")
        expect(p.locator(".receipt .auto-action").filter(has_text="定位")).to_be_visible()
        capture(p,"76-auto-done")
        # Case 6 action: undo from home restores the original name and position.
        p.locator(".receipt .auto-action").filter(has_text="撤销").click()
        expect(p.get_by_role("dialog")).to_contain_text("撤销 1 项")
        click("确认撤销")
        expect(p.locator(".toast")).to_contain_text("已恢复 1 项",timeout=12000)
        assert (source/"new.pdf").is_file() and not target.exists()
        p.wait_for_timeout(12000)
        assert (source/"new.pdf").is_file() and not target.exists()
        # Case 5: pause keeps pending files, shows the stop reason and a restore entry.
        p.locator(".live-caption").click()
        expect(p.locator(".live-caption")).to_contain_text("已暂停",timeout=5000)
        expect(p.locator(".receipt")).to_contain_text("恢复整理")
        assert p.locator("main").inner_text().count("已暂停")==1
        capture(p,"77-paused")
        # Restore failure must not claim success, through either home entry.
        paused_source=source.rename(user/"下载-临时")
        try:
            # Entry 1: live-caption toggle.
            p.locator(".live-caption").click()
            expect(p.locator(".toast")).to_contain_text("目录授权需复核",timeout=5000)
            expect(p.locator(".toast")).not_to_contain_text("已恢复自动整理")
            expect(p.locator(".live-caption")).to_contain_text("来源不可用")
            expect(p.locator(".live-caption")).not_to_contain_text("自动整理中")
            expect(p.locator(".receipt")).to_contain_text("目录授权需复核")
            capture(p,"77-restore-failed-caption")
            p.locator(".toast").wait_for(state="hidden",timeout=6000)
            # Entry 2: receipt action "恢复整理".
            p.locator(".receipt .auto-action").filter(has_text="恢复整理").click()
            expect(p.locator(".toast")).to_contain_text("目录授权需复核",timeout=5000)
            expect(p.locator(".toast")).not_to_contain_text("已恢复自动整理")
            expect(p.locator(".live-caption")).to_contain_text("来源不可用")
            expect(p.locator(".receipt")).to_contain_text("目录授权需复核")
            capture(p,"77-restore-failed-action")
        finally:
            paused_source.rename(source)
        # Source is back: restoring via the receipt action succeeds honestly.
        p.locator(".receipt .auto-action").filter(has_text="恢复整理").click()
        expect(p.locator(".live-caption")).to_contain_text("自动整理中",timeout=8000)
        expect(p.locator(".toast")).to_contain_text("已恢复自动整理")
        # Live-caption pause/resume still reports success when it really recovers.
        p.locator(".live-caption").click()
        expect(p.locator(".live-caption")).to_contain_text("已暂停",timeout=5000)
        p.locator(".toast").wait_for(state="hidden",timeout=6000)
        p.locator(".live-caption").click()
        expect(p.locator(".live-caption")).to_contain_text("自动整理中",timeout=8000)
        expect(p.locator(".toast")).to_contain_text("已恢复自动整理")
        assert (source/"old.pdf").exists() and (source/"copy.pdf").exists()
        # 5B: replace the target directory while a completed download waits out grace.
        wtmp=source/"wait.pdf.crdownload";wtmp.write_bytes(b"target-changed")
        p.wait_for_timeout(600)
        wtmp.rename(source/"wait.pdf")
        expect(p.locator(".receipt")).to_contain_text("还需等",timeout=6000)
        docs=user/"文档";old_docs=user/"文档-旧"
        docs.rename(old_docs);docs.mkdir()
        try:
            expect(p.locator(".receipt")).to_contain_text("目录身份已改变",timeout=22000)
            assert (source/"wait.pdf").exists()
            capture(p,"78-target-replaced")
        finally:
            docs.rmdir();old_docs.rename(docs)
        # 5B: turning off every automatic route leaves only suggestions.
        click("设置");click("调整整理方式")
        click("下一步")
        for name in ("文档按类型自动移动","图片按类型自动移动","视频按类型自动移动","音乐按类型自动移动"):
            if switch(name).get_attribute("aria-checked")=="true":switch(name).click()
        click("下一步");click("下一步");click("下一步")
        click("确认样例");click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("应用新设置")
        expect(p.locator(".receipt")).to_contain_text("调整自动程度",timeout=15000)
        expect(p.locator(".live-caption")).to_contain_text("当前只生成建议")
        click("调整自动程度")
        expect(p.locator(".effective-scope")).to_have_text("当前只生成建议")
        click("返回圆环")
        capture(p,"79-suggest-only")
        (source/"off.pdf.crdownload").write_bytes(b"no-auto-grant")
        p.wait_for_timeout(600)
        (source/"off.pdf.crdownload").rename(source/"off.pdf")
        expect(p.locator(".live-caption")).to_contain_text("当前只生成建议",timeout=5000)
        expect(p.locator(".receipt")).to_contain_text("调整自动程度",timeout=5000)
        expect(p.locator(".attention")).to_contain_text("2 待核对",timeout=18000)
        expect(p.locator(".live-caption")).to_contain_text("当前只生成建议")
        expect(p.locator(".receipt")).to_contain_text("调整自动程度")
        assert (source/"off.pdf").exists()
        for name in ("old.pdf","copy.pdf","new.pdf","wait.pdf","off.pdf"):
            assert (source/name).is_file(),name
        assert not list((user/"文档").rglob("off.pdf"))
        p.locator(".attention").click()
        off_row=p.locator(".file-line").filter(has_text="off.pdf")
        expect(off_row).to_contain_text("文件类型未开启自动移动",timeout=12000)
        capture(p,"80-no-grant-file")
        # Hold both pending items so the next phase starts clean.
        for name in ("off.pdf","wait.pdf"):
            p.locator(f'button[aria-label="选择 {name}"]').click()
        p.locator(".bottom-actions button").filter(has_text="保留原位").click()
        expect(p.locator(".file-line")).to_have_count(0,timeout=8000)
        click("返回圆环")

        # Second 5A group: document auto route stays off; only a confirmed topic grants auto.
        sample_name="星辰计划_报名通知.pdf"
        sample_target=user/"文档"/"星辰计划"/sample_name
        click("设置");click("调整整理方式")
        click("下一步")
        for name in ("文档按类型自动移动","图片按类型自动移动","视频按类型自动移动","音乐按类型自动移动"):
            assert switch(name).get_attribute("aria-checked")!="true"
        click("下一步");click("下一步");click("下一步")  # degree, recognition, samples
        click("添加一个归组样例")
        form=p.get_by_role("dialog")
        expect(form).to_contain_text("新增归组样例")
        form.locator("label").filter(has_text="文件名或标题必须包含").locator("input").fill("星辰计划")
        form.locator("label").filter(has_text="允许的扩展名").locator("input").fill("pdf")
        form.locator("label").filter(has_text="遇到这些词时跳过").locator("input").fill("答案、草稿")
        form.locator("label").filter(has_text="子目录，可留空").locator("input").fill("星辰计划")
        click("保存到设置")
        expect(p.locator(".sample-line")).to_contain_text("星辰计划")
        capture(p,"81-topic-setup")
        click("确认样例");click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("应用新设置")
        expect(button("预览已有文件")).to_be_visible(timeout=15000)
        click("设置")
        expect(p.locator(".effective-scope")).to_contain_text("1 条归组样例")
        expect(p.locator(".topic-overview").first).to_contain_text("星辰计划")
        capture(p,"82-topic-scope")
        click("返回圆环")
        t2=source/(sample_name+".crdownload")
        with open(t2,"wb") as f:
            f.write(b"topic-notice");f.flush();p.wait_for_timeout(600)
        t2.rename(source/sample_name)
        expect(p.locator(".receipt")).to_contain_text("还需等",timeout=6000)
        assert not sample_target.exists()
        expect(p.locator(".receipt")).to_contain_text("已移入「文档 / 星辰计划」",timeout=22000)
        expect(p.locator(".receipt")).to_contain_text(sample_name)
        assert sample_target.read_bytes()==b"topic-notice"
        assert not (source/sample_name).exists()
        assert (user/"文档"/"来自下载"/"new.pdf").exists() is False
        capture(p,"83-topic-moved")
        click("整理历史")
        p.locator("input[type=search]").fill("星辰计划_报名通知")
        expect(p.locator(".file-line")).to_have_count(1)
        expect(p.locator(".file-line")).to_contain_text(sample_name)
        capture(p,"84-topic-history")
        p.locator("input[type=search]").fill("")
        click("返回圆环")
        # Undo the sample-driven archive from the retained success receipt.
        p.locator(".receipt .auto-action").filter(has_text="撤销").click()
        expect(p.get_by_role("dialog")).to_contain_text("撤销 1 项")
        click("确认撤销")
        expect(p.locator(".toast")).to_contain_text("已恢复 1 项",timeout=12000)
        assert (source/sample_name).is_file() and not sample_target.exists()
        # Negative cases: non-matching name and excluded word never move automatically.
        nm=source/"普通资料.pdf"
        (source/"普通资料.pdf.crdownload").write_bytes(b"no-sample-match")
        p.wait_for_timeout(600)
        (source/"普通资料.pdf.crdownload").rename(nm)
        expect(p.locator(".attention")).to_contain_text("1 待核对",timeout=18000)
        assert nm.is_file() and not list((user/"文档").rglob("普通资料.pdf"))
        ex=source/"星辰计划_答案.pdf"
        (source/"星辰计划_答案.pdf.crdownload").write_bytes(b"excluded-sample")
        p.wait_for_timeout(600)
        (source/"星辰计划_答案.pdf.crdownload").rename(ex)
        expect(p.locator(".attention")).to_contain_text("2 待核对",timeout=18000)
        assert ex.is_file() and not list((user/"文档").rglob("星辰计划_答案.pdf"))
        capture(p,"85-topic-negatives")
        p.locator(".attention").click()
        excluded_row=p.locator(".file-line").filter(has_text="星辰计划_答案.pdf")
        expect(excluded_row).to_contain_text("冲突或命中排除条件",timeout=12000)
        # Hold the two negative-case items, then test explicit software authorization.
        for name in ("普通资料.pdf","星辰计划_答案.pdf"):
            p.locator(f'button[aria-label="选择 {name}"]').click()
        p.locator(".bottom-actions button").filter(has_text="保留原位").click()
        expect(p.locator(".file-line")).to_have_count(0,timeout=8000)
        click("返回圆环")
        click("设置");click("调整整理方式")
        click("下一步")
        for name in ("文档按类型自动移动","图片按类型自动移动","视频按类型自动移动","音乐按类型自动移动"):
            assert switch(name).get_attribute("aria-checked")!="true"
        if switch("软件按类型自动移动").get_attribute("aria-checked")!="true":
            switch("软件按类型自动移动").click()
        click("下一步");click("下一步");click("下一步")
        if switch("启用星辰计划").get_attribute("aria-checked")=="true":
            switch("启用星辰计划").click()
        click("确认样例");click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("应用新设置")
        expect(p.locator(".live-caption")).to_contain_text("自动整理中",timeout=15000)
        click("设置")
        expect(p.locator(".effective-scope")).to_contain_text("软件")
        expect(p.locator(".effective-scope")).not_to_contain_text("1 条归组样例")
        rules=" ".join(app_state(p)["autoSort"]["scope"]["conditions"])
        assert "已开启「软件」自动移动" in rules
        assert "压缩包与安装包及其配套文件保持原位" not in rules
        assert "压缩包与安装包未开启自动移动" not in rules
        capture(p,"86-software-scope")
        click("返回圆环")
        # A ZIP with a split-volume companion is protected even when software is auto.
        software_dir=source/"安装包与压缩包"
        (source/"bundle.zip.crdownload").write_bytes(b"bundle")
        p.wait_for_timeout(600)
        (source/"bundle.z01").write_bytes(b"volume")
        (source/"bundle.zip.crdownload").rename(source/"bundle.zip")
        p.wait_for_timeout(12000)
        assert (source/"bundle.zip").is_file() and (source/"bundle.z01").is_file()
        assert not (software_dir/"bundle.zip").exists()
        click("预览已有文件")
        bundle_row=p.locator(".file-line").filter(has_text="bundle.zip")
        expect(bundle_row).to_contain_text("整套保留原位",timeout=15000)
        capture(p,"87-software-companion")
        click("返回圆环")
        # An ordinary segmented ZIP moves under the explicit software grant.
        sz=source/"sample.zip.crdownload"
        with open(sz,"wb") as f:
            f.write(b"zip-1");f.flush();p.wait_for_timeout(600)
            f.write(b"zip-2");f.flush()
        sz.rename(source/"sample.zip")
        expect(p.locator(".receipt")).to_contain_text("还需等",timeout=6000)
        expect(p.locator(".receipt")).to_contain_text("已移入「下载 / 安装包与压缩包」",timeout=22000)
        expect(p.locator(".receipt")).to_contain_text("sample.zip")
        assert (software_dir/"sample.zip").read_bytes()==b"zip-1zip-2"
        assert not (source/"sample.zip").exists()
        capture(p,"88-software-moved")
        click("整理历史")
        p.locator("input[type=search]").fill("sample.zip")
        expect(p.locator(".file-line")).to_have_count(1)
        expect(p.locator(".file-line")).to_contain_text("自动归档")
        capture(p,"89-software-history")
        print("PASS autosort",flush=True)
        return
    if case=="onboarding":
        user=root/"模拟用户"
        source=user/"下载"
        files=["北辰计划_产品需求.docx","北辰计划-详情页.png","北辰计划_路演.mp4","城际列车乘车信息表.txt","旧照片.png"]
        for name in files:(source/name).write_bytes(("优先保留 "+name).encode())
        (source/"开源项目"/"src").mkdir(parents=True)
        (source/"开源项目"/"Cargo.toml").write_text("[package]")
        click("开始设置")
        click("下一步")
        click("下一步")
        p.get_by_label("下载后等待时间").select_option("10")
        click("下一步")
        p.get_by_role("switch",name="本机内容识别").click()
        click("下一步")
        expect(p.locator(".discovered-set").first).to_contain_text("北辰计划")
        capture(p,"23-discovery")
        p.locator(".discovered-set").first.click()
        expect(p.locator('dialog input').first).to_have_value("北辰计划")
        capture(p,"24-example")
        click("保存到设置")
        click("确认样例")
        click("开始只读试跑")
        p.get_by_text("已核对范围，同意按此设置处理新文件").click()
        click("完成设置并启用")
        expect(button("预览已有文件")).to_be_visible(timeout=20000)
        assert all((source/name).exists() for name in files)
        assert not (user/"文档"/"项目资料").exists()
        stem="北辰计划_新一轮展示.mp4"
        tmp=source/(stem+".crdownload")
        tmp.write_bytes(b"demo-video")
        p.wait_for_timeout(1000)
        tmp.rename(source/stem)
        final=user/"文档"/"项目资料"/"北辰计划"/stem
        for _ in range(100):
            if final.exists():break
            p.wait_for_timeout(300)
        assert final.read_bytes()==b"demo-video"
        assert not (source/stem).exists()
        assert all((source/name).exists() for name in files)
        assert (source/"开源项目"/"Cargo.toml").is_file()
        capture(p,"25-taught",1400)
        click("预览已有文件")
        expect(p.get_by_text("建议成组")).to_be_visible()
        p.locator(".group-strip button").filter(has_text="北辰计划").first.click()
        expect(button("确认归档 3 项")).to_be_visible()
        capture(p,"26-bundle")
        click("确认归档 3 项")
        click("确认移动")
        expect(button("预览已有文件")).to_be_visible(timeout=12000)
        for name in files[:3]:assert (final.parent/name).is_file()
        assert (source/"旧照片.png").is_file()
        print("PASS onboarding",flush=True)
        return
    if case in ("full","setup"):
        click("开始设置")
        capture(p,"02-source")
        click("下一步")
        capture(p,"03-routes")
        click("下一步")
        capture(p,"04-auto")
        click("下一步")
        p.get_by_role("switch",name="本机内容识别").click()
        p.get_by_role("switch",name="按标题建议命名").click()
        capture(p,"05-recognition")
        click("下一步")
        capture(p,"06-teach")
        click("确认样例")
        capture(p,"07-trial-before")
        click("保存并返回")
        expect(button("继续设置")).to_be_visible()
        if case=="setup": return
    click("用样本体验")
    expect(button("模拟下载 D 卷")).to_be_visible(timeout=30000)
    p.locator(".toast").wait_for(state="hidden",timeout=8000)
    capture(p,"08-tour",700)
    lab=root/"profile"/"体验区"
    assert (lab/"下载"/"开源工具示例"/"Cargo.toml").is_file()
    assert int(p.locator(".big-number").inner_text().replace(",",""))>=25
    if case=="recall":
        click("资料分组")
        first=p.locator(".spoke.pos-0")
        group=first.locator("span").first.inner_text()
        total=int(first.locator("b").inner_text())
        # A quick pass should leave the task in the centre undisturbed.
        p.mouse.move(10,130)
        first.hover()
        assert p.locator(".orbit-preview").count()==0,"passing pointer replaced the hub"
        expect(first.locator(".orbit-preview")).to_be_visible()
        expect(first.locator(".orbit-preview > span").first).to_contain_text(" · ")
        assert group not in first.locator(".orbit-preview > span").first.inner_text()
        assert p.locator(".hub").evaluate("""el => {
            const button = el.querySelector('button.total')
            const r = button.getBoundingClientRect()
            return el.checkVisibility({opacityProperty:true}) &&
              button.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2))
        }"""),"the total must remain visible and clickable while inspecting"
        capture(p,"56-orbit-inspect")
        frame=p.locator(".orbit").bounding_box()
        x=frame["x"]+frame["width"]*.5
        y=frame["y"]+frame["height"]*(.5-215/820)
        p.mouse.move(x,y)
        expect(first.locator(".orbit-preview")).to_be_visible()
        assert first.locator("span").first.inner_text()==group
        p.mouse.click(x,y)
        expect(p.locator(".file-line")).to_have_count(total)
        click("返回圆环")
        p.mouse.move(20,130)
        p.keyboard.press("Control+k")
        box=p.locator('input[type=search]')
        box.fill("帮我找一下今天归档的线性代数试卷，不要答案")
        expect(p.locator(".file-line")).to_have_count(3,timeout=5000)
        assert all("线性代数" in name and "答案" not in name for name in p.locator(".file-identity strong").all_text_contents())
        capture(p,"45-search")
        box.fill("上个月归档的线性代数")
        expect(p.locator(".file-line")).to_have_count(0)
        box.fill("今天的压缩包")
        expect(p.locator(".file-line")).to_have_count(3)
        box.fill("线性代数 B卷")
        expect(p.locator(".file-line")).to_have_count(1)
        box.fill("今天的 005.pdf")
        click("查找未归档文件")
        expect(p.get_by_placeholder("按名称、标题或分组查找")).to_have_value("今天的 005.pdf")
        expect(p.locator(".search-cues")).to_contain_text("已忽略")
        expect(button("核对 005.pdf")).to_be_visible(timeout=16000)
        # The list behind the busy overlay can already exist while shortcuts are disabled.
        p.locator(".progress-veil").wait_for(state="hidden",timeout=16000)
        p.keyboard.press("Escape")
        expect(p.locator(".view-toggle .chosen")).to_have_text("资料分组")
        capture(p,"46-project-ring")
        p.locator(".spoke").filter(has_text="更多分组").first.click()
        expect(p.locator(".all-groups button").first).to_be_visible()
        capture(p,"47-projects")
        print("PASS recall",flush=True)
        return
    if case in ("installer","installer_error","installer_live"):
        click("设置")
        entry=p.locator("button.setting-row").filter(has_text="GLM-OCR 标题复核")
        entry.click()
        panel=p.get_by_role("dialog",name="GLM-OCR 标题复核")
        expect(panel).to_be_visible()
        assert panel.locator(".model-source button").count()==5
        click("GitHub")
        expect(panel).to_contain_text("只从 GitHub")
        click("CNB")
        expect(panel).to_contain_text("只从 CNB")
        click("自动选择")
        if case=="installer_error":
            expect(button("继续下载并安装")).to_be_visible()
            click("清除下载缓存")
            expect(button("下载并安装")).to_be_enabled()
            click("导入本地 ZIP")
            expect(panel.get_by_role("alert")).to_contain_text("请选择完整的拾序")
            assert (root/"bad.zip").read_bytes()==b"untrusted ZIP"
            assert list((root/"profile"/"models").iterdir())==[]
            capture(p,"62-install-error")
            print("PASS installer_error",flush=True)
            return
        expect(button("下载并安装")).to_be_enabled()
        capture(p,"58-model-installer")
        assert not (root/"profile"/"models").exists()
        click("关闭对话框")
        click("返回圆环")
        click("预览已有文件")
        expect(button("核对 005.pdf")).to_be_visible(timeout=12000)
        click("核对 005.pdf")
        click("安装 GLM-OCR")
        expect(panel).to_be_visible()
        if case=="installer_live":
            click("下载并安装")
            expect(button("暂停下载")).to_be_visible(timeout=90000)
            capture(p,"63-download")
            click("暂停下载")
            expect(button("继续下载并安装")).to_be_visible(timeout=45000)
            click("继续下载并安装")
        else:
            click("导入本地 ZIP")
            expect(panel).to_contain_text("正在校验压缩包",timeout=15000)
            click("停止安装")
            expect(panel).to_contain_text("安装已暂停",timeout=12000)
            assert list((root/"profile"/"models").iterdir())==[]
            click("导入本地 ZIP")
            expect(panel).to_contain_text("正在校验压缩包",timeout=15000)
        capture(p,"59-model-progress",1200)
        panel.get_by_role("button",name="关闭对话框").click()
        expect(button("安装 GLM-OCR")).to_be_visible()
        click("安装 GLM-OCR")
        expect(panel.get_by_text("本机增强包已就绪")).to_be_visible(timeout=2400000 if case=="installer_live" else 320000)
        model=root/"profile"/"models"/"GLM-OCR-Q8-0aa273e9"
        assert len(list(model.iterdir()))==28 and (model/"sift-vision.exe").is_file()
        assert len(list(model.parent.iterdir()))==1
        capture(p,"60-model-installed")
        click("检查完整性")
        expect(panel).to_contain_text("已确认模型权重与推理程序完整",timeout=45000)
        click("完成")
        expect(button("GLM-OCR 复核")).to_be_visible()
        click("GLM-OCR 复核")
        expect(p.locator("dialog").get_by_text("GLM-OCR · 首页上部",exact=False)).to_be_visible(timeout=95000)
        expect(p.locator('dialog .field input')).to_have_value("高等代数期末模拟试卷_E卷.pdf")
        assert (lab/"下载"/"005.pdf").read_bytes()==(ROOT/"src-tauri/fixtures/advanced.pdf").read_bytes()
        capture(p,"61-installed-review")
        print("PASS",case,flush=True)
        return
    if case=="ai":
        click("预览已有文件")
        expect(button("核对 005.pdf")).to_be_visible(timeout=12000)
        click("核对 005.pdf")
        capture(p,"21-vision-ready")
        click("GLM-OCR 复核")
        expect(p.get_by_text("GLM-OCR 正在本机识别标题")).to_be_visible(timeout=6000)
        click("取消")
        p.locator(".progress-veil").wait_for(state="hidden",timeout=20000)
        assert (lab/"下载"/"005.pdf").is_file()
        click("核对 005.pdf")
        click("GLM-OCR 复核")
        expect(p.locator("dialog").get_by_text("GLM-OCR · 首页上部",exact=False)).to_be_visible(timeout=95000)
        expect(p.locator('dialog .field input')).to_have_value("高等代数期末模拟试卷_E卷.pdf")
        capture(p,"22-vision-result")
        assert (lab/"下载"/"005.pdf").read_bytes()==(ROOT/"src-tauri/fixtures/advanced.pdf").read_bytes()
        click("关闭对话框")
        print("PASS ai",flush=True)
        return
    if case=="stress":
        for i in range(632):
            (lab/"下载"/f"资料文档-第{i:03}期-课程附录.txt").write_text(f"课程附录 {i}",encoding="utf-8")
        # These are new files, so they must finish observation before a manual batch is allowed.
        p.wait_for_function("() => document.querySelector('.attention')?.innerText.includes('635')",timeout=38000)
        click("预览已有文件")
        p.locator(".progress-veil").wait_for(state="hidden",timeout=30000)
        expect(button("下一页")).to_be_visible(timeout=30000)
        capture(p,"stress")
        click("下一页")
        p.locator("input[type=search]").fill("第590期")
        expect(p.locator(".file-line")).to_have_count(1)
        p.locator(".file-line button").first.click()
        p.get_by_role("button",name="确认归档 1 项").click()
        click("确认移动")
        expect(button("预览已有文件")).to_be_visible(timeout=20000)
        assert not (lab/"下载"/"资料文档-第590期-课程附录.txt").exists()
        assert len(list((lab/"下载").glob("资料文档-第*期-课程附录.txt")))==631
        assert (lab/"文档"/"课程学习"/"资料文档-第590期-课程附录.txt").is_file()
        print("PASS stress",flush=True)
        return
    click("模拟下载 D 卷")
    expect(p.locator(".receipt").get_by_text("004.pdf")).to_be_visible(timeout=8000)
    capture(p,"09-waiting",500)
    final=lab/"文档"/"学习"/"线性代数"/"期末模拟试卷"/"线性代数期末模拟试卷_D卷.pdf"
    assert not final.exists()
    for _ in range(90):
        if final.exists():break
        p.wait_for_timeout(300)
    assert final.read_bytes()==(ROOT/"src-tauri"/"fixtures"/"linear.pdf").read_bytes()
    assert not (lab/"下载"/"004.pdf").exists()
    # Blocked pending items outrank the success receipt on home.
    expect(p.locator(".receipt")).to_contain_text("未检测到下载完成",timeout=8000)
    capture(p,"10-auto",1200)
    click("资料分组");capture(p,"11-groups")
    click_group=p.locator(".spoke").filter(has_text="线性代数").first
    amount=int(click_group.locator("b").inner_text())
    click_group.click()
    expect(p.locator(".file-line")).to_have_count(amount)
    click("返回圆环")
    click("资料分组")
    p.locator(".spoke").filter(has_text="更多分组").first.click()
    expect(p.locator(".all-groups button").first).to_be_visible()
    p.locator("dialog input").fill("线性代数")
    expect(p.locator(".all-groups button").first).to_be_visible()
    click("关闭对话框")
    click("整理历史")
    expect(p.locator(".file-line").first).to_be_visible()
    capture(p,"12-history")
    p.locator("input[type=search]").fill("004.pdf")
    expect(p.locator(".file-line")).to_have_count(1)
    p.locator(".file-line .file-identity").first.click()
    capture(p,"13-detail")
    click("撤销此项");click("确认撤销")
    expect(p.locator(".file-line .state")).to_have_text("已撤销",timeout=10000)
    assert not final.exists() and (lab/"下载"/"004.pdf").is_file()
    p.locator(".files-title button").first.click()
    click("预览已有文件")
    expect(p.locator(".file-line").first).to_be_visible()
    capture(p,"14-review")
    if button("识别下一批标题").is_visible():
        click("识别下一批标题")
        p.locator(".progress-veil").wait_for(state="hidden",timeout=40000)
    else:
        expect(p.locator(".file-line").filter(has_text="005.pdf")).to_contain_text("高等代数期末模拟试卷_E卷.pdf")
    capture(p,"15-ocr")
    click("核对 005.pdf")
    capture(p,"16-custom")
    click("关闭对话框")
    p.locator(".files-title button").first.click()
    click("设置")
    capture(p,"17-prefs")
    click("偏好")
    click("开源组件与模型许可")
    expect(p.locator("dialog .legal-copy")).to_contain_text("GNU GENERAL PUBLIC LICENSE")
    expect(p.locator("dialog .legal-copy")).to_contain_text("GPL-3.0-only")
    expect(p.locator("dialog .legal-copy")).to_contain_text("Third-party notices")
    click("关闭对话框")
    p.get_by_role("switch",name="减少动态效果").click()
    expect(p.get_by_role("switch",name="减少动态效果")).to_have_attribute("aria-checked","true")
    click("调整整理方式")
    for _ in range(4):click("下一步")
    click("确认样例");click("开始只读试跑")
    p.get_by_text("已核对范围，同意按此设置处理新文件").click()
    capture(p,"18-trial-live")
    click("应用新设置");expect(button("退出体验")).to_be_visible()
    assert (lab/"下载"/"004.pdf").exists()
    click("退出体验")
    expect(button("继续设置" if case=="full" else "开始设置")).to_be_visible()
    print("PASS",case,flush=True)

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--case",choices=["inspect","tour","full","setup","stress","ai","autosort","onboarding","guide","compact","misgroup","background","recall","twins","many","habits","media","installer","installer_error","installer_live","undo_failed","preview","selection","version"],default="full")
    args=parser.parse_args();run(args.case)
