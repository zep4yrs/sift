"""Record the native debug WebView with a disposable profile. No desktop capture."""
import base64, tempfile, time, subprocess, json, sys, os
from pathlib import Path
from desktop import ROOT, OUT, open_test, sync_playwright, expect, setup_mixed
def run():
    version=json.loads((ROOT/"src-tauri/tauri.conf.json").read_text("utf-8"))["version"]
    mixed="--groups" in sys.argv
    dest=ROOT/"release"/version/("拾序-分组校验与撤销.mp4" if mixed else "拾序-自动归档与撤销.mp4")
    dest.parent.mkdir(parents=True,exist_ok=True)
    location=os.environ.get("SIFT_RECORD_DIR")
    if location:
        location=Path(location).resolve(strict=True)
        if location.is_relative_to(ROOT) or any((p/".git").exists() for p in [location,*location.parents]):
            raise ValueError("SIFT_RECORD_DIR must be outside a source tree")
    with tempfile.TemporaryDirectory(prefix="SiftTour-",dir=location,ignore_cleanup_errors=True) as folder,sync_playwright() as pw:
        root=Path(folder)
        proc,browser,p=open_test(root,pw.chromium)
        buttons=lambda name:p.get_by_role("button",name=name,exact=True).first
        click=lambda name:buttons(name).click()
        cap=p.context.new_cdp_session(p)
        frames=[]
        def frame(e):
            frames.append((time.perf_counter(),base64.b64decode(e["data"])))
            cap.send("Page.screencastFrameAck",{"sessionId":e["sessionId"]})
        cap.on("Page.screencastFrame",frame)
        try:
            if mixed:
                user,source,trips,packages,other=setup_mixed(p,root,click)
                p.locator(".toast").wait_for(state="hidden",timeout=9000)
                p.mouse.move(80,70)
                cap.send("Page.startScreencast",{"format":"jpeg","quality":94,"maxWidth":1500,"maxHeight":980,"everyNthFrame":1})
                pause=p.wait_for_timeout
                def hit(label):
                    b=buttons(label)
                    b.hover();pause(220);b.click()
                def chip(label):
                    b=p.locator(".group-strip button").filter(has_text=label).first
                    b.hover();pause(290);b.click()
                    p.mouse.move(80,115)
                pause(1100)
                hit("预览已有文件")
                expect(p.locator(".file-line")).to_have_count(20)
                pause(1500)
                chip("可执行程序");pause(1600)
                hit("取消分组筛选");pause(500)
                chip("压缩包");pause(1500)
                hit("确认归档 4 项")
                expect(p.locator(".batch-summary")).to_contain_text("压缩包")
                pause(1700);hit("取消");pause(400)
                hit("取消分组筛选");pause(600)
                chip("行程出行")
                assert set(p.locator(".file-line .file-identity strong").all_text_contents())==set(trips)
                pause(1450);hit("确认归档 10 项")
                assert set(p.locator("dialog .summary-list strong").all_text_contents())==set(trips)
                pause(1200)
                p.locator(".summary-list").evaluate("(el)=>el.scrollTo({top:el.scrollHeight,behavior:'smooth'})")
                pause(1250);hit("确认移动")
                expect(buttons("预览已有文件")).to_be_visible(timeout=18000)
                assert {f.name for f in (user/"文档"/"行程出行").iterdir()}==set(trips)
                pause(1400);hit("整理历史")
                expect(p.locator(".file-line")).to_have_count(10)
                pause(1250);hit("选择全部可撤销记录");pause(500)
                hit("撤销所选");pause(1200);hit("确认撤销")
                expect(p.locator(".file-line .undone")).to_have_count(10)
                for name in packages+other+trips:
                    assert (source/name).read_bytes()==("isolated-"+name).encode()
                pause(1600);hit("返回圆环");pause(1100)
            else:
                # Materialize the isolated files once so the recording does not spend
                # its opening seconds creating the 31 demo records.
                click("用样本体验");expect(buttons("退出体验")).to_be_visible(timeout=30000)
                click("退出体验");expect(buttons("开始设置")).to_be_visible()
                p.locator(".toast").wait_for(state="hidden",timeout=9000)
                p.mouse.move(100,120)
                cap.send("Page.startScreencast",{"format":"jpeg","quality":94,"maxWidth":1500,"maxHeight":980,"everyNthFrame":1})
                p.wait_for_timeout(1600)
                if not frames:raise RuntimeError("WebView did not emit frames")
                buttons("用样本体验").hover();p.wait_for_timeout(400);click("用样本体验")
                expect(buttons("模拟下载 D 卷")).to_be_visible(timeout=15000)
                p.wait_for_timeout(2900)
                buttons("模拟下载 D 卷").hover();p.wait_for_timeout(420);click("模拟下载 D 卷")
                p.mouse.move(1100,145)
                expect(p.locator(".receipt").get_by_text("线性代数期末模拟试卷_D卷.pdf")).to_be_visible(timeout=29000)
                assert (root/"profile/体验区/文档/学习/线性代数/期末模拟试卷/线性代数期末模拟试卷_D卷.pdf").is_file()
                p.wait_for_timeout(1800)
                click("资料分组");p.wait_for_timeout(650)
                p.locator(".spoke.pos-0").hover()
                expect(p.locator(".orbit-preview")).to_be_visible()
                p.wait_for_timeout(2000)
                p.mouse.move(35,146)
                p.keyboard.press("Control+k");p.wait_for_timeout(1000)
                p.locator('input[type=search]').fill("今天的线性代数试卷，不要答案")
                expect(p.locator(".file-line")).to_have_count(4)
                p.wait_for_timeout(1800)
                p.locator('input[type=search]').fill("")
                p.locator('input[type=search]').press_sequentially("004.pdf",delay=115)
                expect(p.locator(".file-line")).to_have_count(1)
                p.wait_for_timeout(850)
                click("选择全部可撤销记录");p.wait_for_timeout(900)
                click("撤销所选");p.wait_for_timeout(1200);click("确认撤销")
                expect(p.locator(".file-line .state")).to_have_text("已撤销")
                assert (root/"profile/体验区/下载/004.pdf").read_bytes()==(ROOT/"src-tauri/fixtures/linear.pdf").read_bytes()
                p.wait_for_timeout(1300);click("返回圆环");p.wait_for_timeout(1600)
            cap.send("Page.stopScreencast")
            cap.remove_listener("Page.screencastFrame",frame)
            p.wait_for_timeout(250)
        finally:
            try:p.evaluate("() => { window.__TAURI_INTERNALS__.invoke('request', {req:{op:'exit'}}).catch(()=>{}); }");proc.wait(timeout=6)
            except Exception:
                if proc.poll() is None:proc.terminate();proc.wait(timeout=6)
            try:browser.close()
            except Exception:pass
    import bisect
    t=[a-frames[0][0] for a,_ in frames];fps=25
    print(len(frames),"native frames",round(t[-1],2),"seconds")
    if len(frames)<(60 if mixed else 120):raise RuntimeError("Insufficient native capture rate")
    with (OUT/'record-ffmpeg.log').open('wb') as log:
        enc=subprocess.Popen(["ffmpeg","-hide_banner","-y","-f","image2pipe","-framerate",str(fps),"-c:v","mjpeg","-i","-","-an","-filter:v","scale=1500:980:flags=lanczos,format=yuv420p","-c:v","libx264","-threads","4","-preset","fast","-crf","15","-movflags","+faststart",str(dest)],stdin=subprocess.PIPE,stdout=log,stderr=log)
        try:
            for i in range(round(t[-1]*fps)):
                enc.stdin.write(frames[bisect.bisect_right(t,i/fps)-1][1])
        finally:enc.stdin.close()
        assert enc.wait(timeout=120)==0
    print("OK",dest.name,dest.stat().st_size,"bytes")
if __name__=="__main__":run()
