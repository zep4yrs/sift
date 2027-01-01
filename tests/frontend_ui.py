"""Render the production bundle with an isolated in-memory Tauri bridge. No user files."""

from __future__ import annotations

import mimetypes
from datetime import datetime, timedelta, timezone
from pathlib import Path
from urllib.parse import unquote, urlsplit

from playwright.sync_api import expect, sync_playwright

from home_layout import MEASURE, MEASURE_TIP, VIEWPORTS, MIN_GAP
from ui_report import write_review

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
OUT = ROOT / ".test-output" / "frontend-ui"
BRIDGE = Path(__file__).with_name("ui_fixture.js")
ORIGIN = "https://sift.invalid"


def serve(route, directory, problems):
    url = urlsplit(route.request.url)
    path = (directory / unquote(url.path).lstrip("/")).resolve()
    if path == directory:
        path = directory / "index.html"
    if (
        url.scheme != "https"
        or url.netloc != "sift.invalid"
        or not path.is_relative_to(directory)
        or not path.is_file()
    ):
        problems.append(f"Unexpected resource {url.netloc}{url.path}")
        route.abort()
        return
    kind = {".js": "text/javascript", ".woff2": "font/woff2"}.get(path.suffix) or mimetypes.guess_type(path)[
        0
    ]
    route.fulfill(path=path, content_type=kind or "application/octet-stream")


def open_scene(page, scene):
    page.goto(ORIGIN + "/?scene=" + scene, wait_until="load")
    page.locator("main.home").wait_for(state="visible")
    page.evaluate("document.fonts.ready")
    page.mouse.move(3, 3)
    page.wait_for_timeout(720)


def session(browser, view, directory, problems):
    width, height, scale = view
    page = browser.new_page(
        viewport={"width": width, "height": height},
        device_scale_factor=scale,
        locale="zh-CN",
        timezone_id="Asia/Shanghai",
        service_workers="block",
    )
    page.set_default_timeout(4500)
    page.route("**/*", lambda route: serve(route, directory, problems))
    page.add_init_script(path=BRIDGE)
    page.on("pageerror", lambda e: problems.append(str(e)))
    return page


CHECKS = "(" + Path(__file__).with_name("ui_checks.js").read_text(encoding="utf8") + ")"
HOME = ("welcome", "ready", "paused", "waiting", "reduced", "suggest", "interrupted")
RING_CLOCK = datetime(2026, 1, 12, tzinfo=timezone.utc)
RING_SCENES = ("ring", "ring-system", "ring-setting")
# Every name must produce a measurement and a screenshot. A missing scene cannot pass.
FLOWS = {
    "setup": ("sample-tip", "setup"),
    "sample": ("sample-download",),
    "prefs": ("watch-tip", "settings", "copy-version", "manual-copy"),
    "pending": ("waiting-list",),
    "interruption": ("interrupted-history",),
    "history": ("undo-failures", "retry-detail", "retry-confirm"),
    "locations": ("history-names", "restored-detail", "recheck-paths", "rechecked"),
    **{name: (name,) for name in RING_SCENES},
    "preview": ("existing", "plan", "content", "confirm"),
}
START = {
    "setup": "welcome",
    "sample": "welcome",
    "prefs": "ready",
    "pending": "waiting",
    "interruption": "interrupted",
    "history": "history",
    "locations": "locations",
    "preview": "files",
}


def require(value, message):
    if not value:
        raise AssertionError(message)


def button(page, name):
    return page.get_by_role("button", name=name, exact=True)


def calls(page, op):
    return page.evaluate("op => siftProbe.calls.filter(r=>r.op===op)", op)


def inspect_tip(page, target):
    layer = page.locator(".home-coach")
    require(layer.count() == 1 and layer.get_attribute("data-target") == target, f"引导未对准 {target}")
    problems = layer.evaluate(MEASURE_TIP)
    require(not problems, "、".join(problems))


def verify_detector(page):
    """A green run must also demonstrate that known-bad renderings fail."""
    open_scene(page, "waiting")
    require(not page.evaluate(CHECKS, {"surface": "home"}), "反例测试的原始窗口未通过验收")
    # Only mutate a disposable page, never the application bundle or its fixture.
    page.evaluate("""() => {
        const extra = document.createElement('div')
        extra.textContent = '第二条任务'
        document.querySelector('.activity-zone').append(extra)
        const duplicate = document.createElement('span')
        duplicate.textContent = '自动整理范围'
        document.querySelector('.home-foot').append(duplicate)
        const cover = document.createElement('div')
        cover.style.cssText = 'position:fixed;inset:0;z-index:99999'
        document.body.append(cover)
    }""")
    page.add_style_tag(
        content="""
        .receipt-status { width:1px !important; max-width:1px !important; overflow:hidden !important }
        :root { --blue:#ffee00 !important }
    """
    )
    findings = page.evaluate(CHECKS, {"surface": "home"})
    for label in [
        "控件被遮挡",
        "关键状态或标题被截断",
        "环下必须只有一条回执",
        "首页重复展示整理范围",
        "基础色偏离",
    ]:
        require(any(error.startswith(label) for error in findings), "检查器未拦住反例 · " + label)
    print("PASS · 遮挡、状态截断、多条回执、重复说明、错误基础色均被拦截", flush=True)


def inspect_home(page, state):
    waiting = state in ("waiting", "reduced")
    geometry = page.evaluate(MEASURE, {"gap": MIN_GAP, "waiting": waiting})
    if state in ("welcome", "ready"):
        inspect_tip(page, "setup" if state == "welcome" else "existing")
    else:
        require(page.locator(".home-coach").count() == 0, "任务、暂停或授权提示出现后引导应退出")
    if waiting:
        require(page.locator(".receipt-status").all_inner_texts() == ["仍在原位"], "等待时必须保留原件位置")
        require("299 秒" in page.locator(".receipt").inner_text(), "等待时间与快照不一致")
        require("已移入" not in page.locator(".activity-zone").inner_text(), "未移动却显示成功")
    if state == "suggest":
        require(page.locator(".live-caption").inner_text().strip() == "只生成建议", "未获授权却承诺自动整理")
        require(button(page, "调整自动程度").is_visible(), "缺少授权调整入口")
    if state == "paused":
        require(
            "已暂停" in page.locator(".live-caption").inner_text() and button(page, "恢复整理").is_visible(),
            "暂停状态和恢复入口不一致",
        )
    if state == "interrupted":
        require(
            button(page, "核对记录").is_visible() and not button(page, "恢复整理").count(),
            "中断未核对就给出恢复入口",
        )
    return geometry


def inspect_hover(page, code, take):
    # Advance the app's clock explicitly. A slow runner must not turn a fly-by
    # into a deliberate hover, or let a fixed timeout hide an early highlight.
    if code != "ring-setting":
        button(page, "文件类型").click()
    else:
        expect(button(page, "资料分组")).to_have_class("chosen")
    page.clock.pause_at(RING_CLOCK + timedelta(seconds=30))
    page.clock.run_for(32)
    quiet = code != "ring"
    require(page.locator(".application.reduce").count() == int(code == "ring-setting"), "应用动效开关未生效")
    page.evaluate(
        """quiet => {
        if (quiet) siftProbe.initialCanvas = document.querySelector('.ring-canvas').toDataURL()
        siftProbe.sample = () => {
          const hub = document.querySelector('.hub')
          const r = hub.getBoundingClientRect()
          const button = hub.querySelector('button.total')
          const b = button.getBoundingClientRect()
          return {
            hub: [hub.innerText, r.x, r.y, r.width, r.height],
            clickable: button.contains(document.elementFromPoint(b.x+b.width/2,b.y+b.height/2)),
            still: !quiet || document.querySelector('.ring-canvas').toDataURL() === siftProbe.initialCanvas,
            colors: [...document.querySelectorAll('.spoke')].map(el => getComputedStyle(el).color),
            preview: document.querySelectorAll('.orbit-preview').length
          }
        }
    }""",
        quiet,
    )
    baseline = page.evaluate("siftProbe.sample()")
    require(baseline["clickable"] and not baseline["preview"], "圆环初始状态异常")
    # Sweep the painted bands in both directions and cross the central action.
    frame = page.locator(".orbit").bounding_box()
    for x, y in ((0.5, 0.22), (0.81, 0.5), (0.5, 0.78), (0.19, 0.5), (0.5, 0.5), (0.81, 0.5)):
        page.mouse.move(frame["x"] + frame["width"] * x, frame["y"] + frame["height"] * y)
        page.clock.run_for(40)
        require(page.evaluate("siftProbe.sample()") == baseline, "扫过环心或扇区时改变了摘要、入口或静态刻度")
    points = page.locator(".spoke").evaluate_all("""els => els.map(el => {
      const r=el.getBoundingClientRect()
      return [r.x+r.width/2, r.y+r.height/2]
    })""")
    require(len(points) == 6, "缺少类别分支")
    for index in (0, 3, 1, 4, 2, 5, 0):
        page.mouse.move(*points[index])
        page.clock.run_for(60)
        sample = page.evaluate("siftProbe.sample()")
        require(sample["colors"] == baseline["colors"], "快速划过时类别文字提前变色")
        require(sample == baseline, "快速划过时摘要、环心或静态刻度发生变化")
    page.clock.run_for(185)
    require(page.evaluate("siftProbe.sample()") == baseline, "停留未满 260 毫秒就改变界面")
    page.clock.run_for(75)
    tip = page.locator(".spoke.pos-0 .orbit-preview")
    expect(tip).to_contain_text("会议纪要.txt")
    sample = page.evaluate("siftProbe.sample()")
    require(sample["hub"] == baseline["hub"] and sample["clickable"], "摘要改变了环心入口")
    require(sample["still"] and sample["preview"] == 1, "悬停重绘了静态刻度或同时展开多条摘要")
    take(code, keep_pointer=True)
    page.mouse.move(3, 3)
    page.clock.run_for(32)
    expect(tip).to_have_count(0)
    page.keyboard.press("Tab")
    page.locator(".spoke.pos-0").focus()
    page.clock.run_for(32)
    require(tip.count() == 1, "键盘聚焦时仍需等待悬停计时器")
    page.keyboard.press("Tab")
    page.clock.run_for(32)
    expect(tip).to_have_count(0)


def flow(page, code, take):
    if code in RING_SCENES:
        inspect_hover(page, code, take)
    elif code in ("setup", "sample"):
        button(page, "下一条提示").click()
        inspect_tip(page, "sample")
        if code == "sample":
            button(page, "用样本体验").click()
            page.locator('[data-tip="download"]').wait_for()
            page.locator(".toast").wait_for(state="hidden", timeout=7000)
            inspect_tip(page, "download")
            require(len(calls(page, "enter_lab")) == 1, "样本入口没有进入隔离体验区")
            take("sample-download")
        else:
            take("sample-tip")
            button(page, "收起提示").click()
            expect(page.locator(".home-coach")).to_have_count(0)
            button(page, "开始设置").click()
            expect(button(page, "下一步")).to_be_visible()
            take("setup")
    elif code == "prefs":
        button(page, "下一条提示").click()
        inspect_tip(page, "watch")
        require("5 分钟" in page.locator(".coach-bubble").inner_text(), "新下载提示未采用生效的等待时间")
        take("watch-tip")
        button(page, "设置").click()
        expect(page.locator(".settings-shell")).to_contain_text("文档 · 等待 5 分钟")
        take("settings")
        copy = button(page, "复制版本信息")
        expect(copy).to_have_text("v1.0.0 · 标准版")
        expected = "拾序 · Sift v1.0.0 · 标准版 · Windows x64 · 调试构建 · 源码基线 123456789abc"
        copy.click()
        expect(page.locator(".toast")).to_have_text("已复制版本信息")
        require(page.evaluate("siftProbe.copied") == [expected], "复制内容包含多余信息或缺失构建信息")
        take("copy-version")
        button(page, "偏好").click()
        page.evaluate("siftProbe.denyClipboard = true")
        copy.press("Enter")
        field = page.get_by_role("textbox", name="版本信息", exact=True)
        expect(field).to_be_focused()
        expect(field).to_have_value(expected)
        require(
            field.evaluate("el => el.selectionStart === 0 && el.selectionEnd === el.value.length"),
            "未选中版本文本",
        )
        require(page.evaluate("siftProbe.copied") == [expected], "剪贴板拒绝后仍显示写入")
        expect(page.locator(".toast")).to_be_hidden()
        take("manual-copy")
        page.keyboard.press("Escape")
        expect(field).to_have_count(0)
        expect(copy).to_be_focused()
    elif code == "pending":
        button(page, "查看进度").click()
        expect(page.locator("h1")).to_have_text("待核对")
        expect(page.locator(".file-identity")).to_contain_text("项目验收材料")
        expect(button(page, "确认归档")).to_be_disabled()
        take("waiting-list")
    elif code == "interruption":
        button(page, "核对记录").click()
        expect(page.locator(".file-identity")).to_have_count(1)
        expect(page.locator(".file-identity")).to_contain_text("记录1.txt")
        take("interrupted-history")
    elif code == "history":
        button(page, "整理历史").click()
        button(page, "需复核 2").click()
        expect(page.locator(".file-identity")).to_have_count(2)
        expect(page.locator(".undo-failed-reason")).to_have_count(2)
        take("undo-failures")
        page.locator(".file-identity").filter(has_text="记录2.txt").click()
        dialog = page.locator("dialog[open]")
        expect(dialog).to_contain_text("原名被占用")
        expect(dialog).to_contain_text("移开或改名占位文件")
        take("retry-detail")
        button(page, "重试撤销").click()
        expect(dialog.locator(".summary-list")).to_contain_text("记录2.txt")
        expect(dialog.locator(".summary-list")).not_to_contain_text("记录1.txt")
        expect(button(page, "确认撤销")).to_be_enabled()
        take("retry-confirm")
        button(page, "取消").click()
        expect(dialog).to_have_count(0)
    elif code == "locations":
        button(page, "整理历史").click()
        rows = page.locator(".file-line")
        expect(rows).to_have_count(6)
        expect(page.locator(".list-head")).to_contain_text("记录位置")
        expect(rows.first.locator(".state")).to_have_text("自动归档")
        restored = rows.filter(has_text="记录3.txt")
        expect(restored.locator("strong")).to_have_text("记录3.txt")
        expect(restored.locator("small").first).to_have_text("归档名 归档后新名.txt")
        expect(restored.locator(".line-path")).to_have_text("下载")
        expect(restored.locator(".state")).to_have_attribute("title", "已按原名放回原位置，无需再次撤销。")
        take("history-names")
        restored.locator(".state").focus()
        page.keyboard.press("Enter")
        dialog = page.locator("dialog[open]")
        expect(dialog.locator(".detail-title strong")).to_have_text("记录3.txt")
        expect(dialog).to_contain_text("已按原名放回原位置")
        expect(button(page, "撤销此项")).to_have_count(0)
        expect(button(page, "在资源管理器中定位")).to_be_enabled()
        take("restored-detail")
        page.keyboard.press("Escape")
        expect(dialog).to_have_count(0)
        expect(restored.locator(".state")).to_be_focused()
        button(page, "需复核 3").click()
        expect(rows).to_have_count(3)
        expect(button(page, "核对两处位置")).to_have_count(3)
        expect(button(page, "撤销所选")).to_be_disabled()
        rows.filter(has_text="核对2.txt").locator(".line-path").click()
        expect(dialog).to_contain_text("原件位置尚未确认")
        expect(dialog).to_contain_text(r"下载\核对2.txt")
        expect(dialog).to_contain_text(r"文档\来自下载\核对2.txt")
        expect(button(page, "在资源管理器中定位")).to_have_count(0)
        require(not calls(page, "locate") and not calls(page, "recheck"), "打开待复核详情就尝试定位或复核")
        take("recheck-paths")
        button(page, "重新核对两端").click()
        expect(dialog).to_contain_text("已按原名放回原位置")
        expect(button(page, "重新核对两端")).to_have_count(0)
        expect(button(page, "在资源管理器中定位")).to_be_visible()
        expect(rows).to_have_count(2)
        require([c["id"] for c in calls(page, "recheck")] == ["restoring"], "复核了错误的记录")
        page.locator(".toast").wait_for(state="hidden", timeout=7000)
        take("rechecked")
        page.keyboard.press("Escape")
        expect(dialog).to_have_count(0)
        expect(button(page, "需复核 2")).to_be_visible()
    elif code == "preview":
        inspect_tip(page, "existing")
        button(page, "预览已有文件").click()
        expect(page.locator(".file-identity")).to_have_count(1)
        take("existing")
        page.locator(".file-identity").click()
        plan = page.get_by_role("tab", name="整理方案", exact=True)
        content = page.get_by_role("tab", name="查看内容", exact=True)
        expect(plan).to_have_attribute("aria-selected", "true")
        plan.focus()
        plan.press("ArrowRight")
        expect(content).to_be_focused()
        require(not calls(page, "preview"), "键盘仅移动焦点就读取了原件")
        take("plan")
        content.press("Enter")
        expect(page.locator("pre.preview-text")).to_contain_text("合成样本正文")
        require(len(calls(page, "preview")) == 1, "查看一次触发了多次读取")
        require(not page.locator("dialog .actions .primary").count(), "查看内容时出现执行动作")
        take("content")
        plan.click()
        page.wait_for_function("siftProbe.calls.some(c=>c.op==='release_preview')")
        release = calls(page, "release_preview")
        require(
            len(release) == 1
            and release[0].get("lease")
            and release[0]["lease"] == calls(page, "preview")[0].get("lease"),
            "关闭了错误的预览",
        )
        page.keyboard.press("Escape")
        expect(page.locator("dialog[open]")).to_have_count(0)
        button(page, "选择全部可归档文件").click()
        button(page, "确认归档 1 项").click()
        expect(page.locator("dialog .summary-list")).to_contain_text("来自下载")
        expect(button(page, "确认移动")).to_be_enabled()
        take("confirm")
        button(page, "取消").click()
        expect(page.locator("dialog[open]")).to_have_count(0)


def run(directory=DIST, output=OUT):
    directory = directory.resolve()
    require((directory / "index.html").is_file(), "缺少已构建的界面，请先运行 npm run build")
    require(
        MIN_GAP >= 8 and {(900, 630, 1), (1200, 784, 1.5), (1600, 930, 1.25)} <= set(VIEWPORTS),
        "首页的三个窗口和 8 px 间距是验收下限",
    )
    output.mkdir(parents=True, exist_ok=True)
    results, failures, diagnostics = [], [], []
    with sync_playwright() as pw:
        browser = pw.chromium.launch(headless=True)
        try:
            for view in VIEWPORTS:
                w, h, scale = view
                for code in (*HOME, *FLOWS):
                    problems = []
                    page = session(browser, view, directory, problems)
                    expected = list(FLOWS.get(code, (code,)))
                    visited = []

                    def take(label, *, keep_pointer=False):
                        if not keep_pointer:
                            page.mouse.move(3, 3)
                        page.wait_for_timeout(350)
                        home = page.locator("main.home").count() > 0
                        extra = page.evaluate(CHECKS, {"surface": "home" if home else "work"})
                        name = f"{w}x{h}-{label}"
                        page.screenshot(path=output / (name + ".png"), scale="css")
                        row = {
                            "name": name,
                            "state": label,
                            "width": w,
                            "height": h,
                            "dpr": scale,
                            "issues": extra,
                        }
                        results.append(row)
                        visited.append(label)
                        problems.extend(label + " · " + message for message in extra)
                        if code in HOME:
                            measured = inspect_home(page, code)
                            require(
                                (measured["width"], measured["height"]) == (w, h)
                                and abs(measured["dpr"] - scale) < 0.01,
                                "窗口尺寸或缩放不符合要求",
                            )
                            row.update({k: v for k, v in measured.items() if k != "issues"})
                            row["issues"].extend(measured["issues"])
                            problems.extend(measured["issues"])

                    try:
                        if code in RING_SCENES:
                            page.clock.install(time=RING_CLOCK)
                        if code in ("reduced", "ring-system"):
                            page.emulate_media(reduced_motion="reduce")
                        open_scene(page, START.get(code, code))
                        if code in HOME:
                            take(code)
                        else:
                            flow(page, code, take)
                        require(visited == expected, f"场景不全，期望 {expected}，实际 {visited}")
                        require(not page.evaluate("siftProbe.unexpected.length"), "触发了意外的本机操作")
                    except Exception as error:
                        problems.append(" ".join(str(error).split())[:400])
                        if not page.is_closed():
                            image = f"{w}x{h}-{code}-error.png"
                            page.screenshot(path=output / image, scale="css", timeout=3000)
                            diagnostics.append(image)
                    finally:
                        page.close()
                    if problems:
                        failures.append(f"{w}x{h} {code} · " + " | ".join(dict.fromkeys(problems)))
                        print("FAIL", failures[-1], flush=True)
                    else:
                        print("PASS", w, h, code, flush=True)
            if not failures:
                page = session(browser, VIEWPORTS[0], directory, failures)
                try:
                    verify_detector(page)
                except Exception as error:
                    failures.append("反例自检失败 · " + str(error)[:400])
                    print("FAIL", failures[-1], flush=True)
                finally:
                    page.close()
        finally:
            browser.close()
    total = (len(HOME) + sum(map(len, FLOWS.values()))) * len(VIEWPORTS)
    if total < 90 or len(results) != total or len({row["name"] for row in results}) != total:
        failures.append(f"实际记录 {len(results)}，预期 {total} 个不同场景")
    report = {"frames": results, "errors": failures, "diagnostics": diagnostics}
    scenes = (*HOME, *(label for flow in FLOWS.values() for label in flow))
    write_review(output, "前端验收", "report.json", report, scenes, VIEWPORTS)
    if failures:
        raise SystemExit(f"界面验收未通过，共 {len(failures)} 组问题。请检查 {output}，修复后重新提交。")
    print(f"PASS · 界面验收 {total} 张完整截图 · {output}")


if __name__ == "__main__":
    run()
