"""Operate a debug Tauri process with its own disposable profile and local WebView2 session."""
from __future__ import annotations
import argparse, os, subprocess, tempfile, time, socket, json, sys, traceback, urllib.request
sys.stdout.reconfigure(encoding="utf-8",errors="replace")
from pathlib import Path
from playwright.sync_api import sync_playwright, expect
ROOT=Path(__file__).resolve().parent.parent
OUT=ROOT/".test-output"
OUT.mkdir(exist_ok=True)
def open_test(root, chrome):
    exe=ROOT/"src-tauri"/"target"/"debug"/"sift.exe"
    with socket.socket() as sock:
        sock.bind(("127.0.0.1",0)); port=sock.getsockname()[1]
    url=f"http://127.0.0.1:{port}"
    env=dict(os.environ,SIFT_TEST_HOME=str(root/"profile"), WEBVIEW2_USER_DATA_FOLDER=str(root/"webview"),
        WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=f"--remote-debugging-port={port} --remote-debugging-address=127.0.0.1 --no-first-run --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows")
    proc=subprocess.Popen([str(exe)],cwd=str(ROOT),env=env,creationflags=subprocess.CREATE_NO_WINDOW,stdout=subprocess.DEVNULL,stderr=(OUT/"desktop-stderr.log").open("wb"))
    try:
        for _ in range(160):
            if proc.poll() is not None: raise RuntimeError(f"Isolated desktop exited during startup (code {proc.returncode}). See .test-output/desktop-stderr.log.")
            try:
                with urllib.request.urlopen(url+"/json/list",timeout=.45) as response:
                    views=json.load(response)
                    if any("tauri.localhost" in t.get("url","") or t.get("url","").startswith("tauri://") for t in views):break
            except OSError:pass
            time.sleep(.125)
        else:raise TimeoutError("No Sift debug WebView2 target")
        browser=chrome.connect_over_cdp(url,timeout=10000)
        for _ in range(90):
            pages=[p for ctx in browser.contexts for p in ctx.pages if "tauri.localhost" in p.url or p.url.startswith("tauri://")]
            if pages: break
            browser.new_browser_cdp_session().send("Browser.getVersion")
            time.sleep(.08)
        if not pages:raise RuntimeError("No matching desktop page after connection")
        page=pages[0]
        page.on('pageerror',lambda e:print('PAGE ERROR',e,flush=True))
        page.on('console',lambda m:print(m.type,m.text[:400],flush=True) if m.type=='error' else None)
        page.set_default_timeout(13000)
        page.wait_for_load_state("networkidle")
        return proc,browser,page
    except Exception:
        proc.terminate()
        proc.wait(timeout=5)
        raise

def capture(p,name,delay=500):
    p.wait_for_timeout(delay)
    p.screenshot(path=str(OUT/(name+".png")),animations="allow",scale="css")
    print(name,p.locator("body").inner_text()[:190].replace("\n"," · "),flush=True)

def run(case):
    with tempfile.TemporaryDirectory(prefix="SiftUX-",ignore_cleanup_errors=True) as root, sync_playwright() as pw:
        if case in ('ai','full') and (ROOT/'.local/glm/assets/sift-vision.exe').is_file():
            os.environ["SIFT_TEST_VISION"]=str(ROOT/'.local/glm/assets')
        root=Path(root);proc,browser,p=open_test(root,pw.chromium)
        button=lambda name:p.get_by_role("button",name=name,exact=True)
        click=lambda name:button(name).first.click()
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
            exercise(p,root,click,button,case)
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

def exercise(p,root,click,button,case):
    if case=="misgroup":
        user,source,trips,packages,other=setup_mixed(p,root,click)
        p.locator(".toast").wait_for(state="hidden",timeout=9000)
        click("存量预览")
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
        expect(button("存量预览")).to_be_visible(timeout=20000)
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
        click("发现资料组")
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
        expect(button("存量预览")).to_be_visible(timeout=20000)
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
        click("存量预览")
        expect(p.get_by_text("建议成组")).to_be_visible()
        p.locator(".group-strip button").filter(has_text="北辰计划").first.click()
        expect(button("确认归档 3 项")).to_be_visible()
        capture(p,"26-bundle")
        click("确认归档 3 项")
        click("确认移动")
        expect(button("存量预览")).to_be_visible(timeout=12000)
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
    if case=="ai":
        click("存量预览")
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
        click("存量预览")
        p.locator(".progress-veil").wait_for(state="hidden",timeout=30000)
        expect(button("下一页")).to_be_visible(timeout=30000)
        capture(p,"stress")
        click("下一页")
        p.locator("input[type=search]").fill("第590期")
        expect(p.locator(".file-line")).to_have_count(1)
        p.locator(".file-line button").first.click()
        p.get_by_role("button",name="确认归档 1 项").click()
        click("确认移动")
        expect(button("存量预览")).to_be_visible(timeout=20000)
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
    expect(p.locator(".receipt").get_by_text("线性代数期末模拟试卷_D卷.pdf")).to_be_visible(timeout=27000)
    assert final.read_bytes()==(ROOT/"src-tauri"/"fixtures"/"linear.pdf").read_bytes()
    assert not (lab/"下载"/"004.pdf").exists()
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
    click("存量预览")
    expect(p.locator(".file-line").first).to_be_visible()
    capture(p,"14-review")
    click("识别下一批标题")
    p.locator(".progress-veil").wait_for(state="hidden",timeout=40000)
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
    parser.add_argument("--case",choices=["inspect","tour","full","setup","stress","ai","onboarding","compact","misgroup"],default="full")
    args=parser.parse_args();run(args.case)
