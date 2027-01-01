"""Measure the painted home ring, receipt and footer in the isolated debug desktop."""
from __future__ import annotations

from contextlib import suppress
from pathlib import Path
from subprocess import TimeoutExpired
import tempfile

from playwright.sync_api import Error as PlaywrightError, expect, sync_playwright

from desktop import MEASURE_TIP, OUT, open_test
from ui_report import write_review


# Device scale here exercises WebView layout. Windows PDF rendering needs a native DPI run.
VIEWPORTS = ((900, 630, 1), (1200, 784, 1.5), (1600, 930, 1.25))
MIN_GAP = 8  # CSS px, see docs/视觉语言规范.md
MEASURE = r"""
async ({ gap, waiting }) => {
  await document.fonts.ready
  const home = document.querySelector('main.home')
  if (!home) throw Error('Home is not mounted')
  const ring = home.querySelector('canvas.ring-canvas')
  const zone = home.querySelector('.activity-zone')
  const footer = home.querySelector('.home-foot')
  const rect = el => el.getBoundingClientRect()
  const visible = el => el && el.checkVisibility({ opacityProperty: true, visibilityProperty: true }) &&
    rect(el).width > 0 && rect(el).height > 0
  if (![ring, zone, footer].every(visible)) throw Error('Home layout is incomplete')
  const issues = new Set()
  // The footer spans the whole screen but its middle is empty. Check occupied
  // rectangles only. A gap on either axis separates two UI elements.
  const gapBetween = (a, b) => Math.max(b.left - a.right, a.left - b.right,
    b.top - a.bottom, a.top - b.bottom)
  const distances = []
  // The square Canvas has transparent margins. Sample the painted arc below the
  // centre across the same horizontal span as the content, in backing pixels.
  for (let frame = 0; frame < 3; frame++) {
    await new Promise(resolve => requestAnimationFrame(resolve))
    // A new snapshot can replace the receipt between consecutive frames.
    const nodes = [...zone.querySelectorAll('.receipt, .guide-card')].filter(visible)
    const controls = [...footer.children].filter(visible)
    const spokes = [...home.querySelectorAll('.spoke')].filter(visible)
    if (!nodes.length || !controls.length) throw Error('Missing home content or footer controls')
    if (nodes.length !== 1 || zone.children.length !== 1 || !nodes[0].matches('.receipt'))
      issues.add('expected one shared receipt')
    if (spokes.length !== 6) issues.add('expected six category spokes')
    if (waiting) {
      const status = [...zone.querySelectorAll('.receipt-name > *')].find(
        el => el.textContent.trim() === '仍在原位' && visible(el))
      if (!status || status.scrollWidth > status.clientWidth + 1)
        issues.add('missing or clipped waiting status')
    }
    const box = rect(ring), w = ring.width, h = ring.height
    for (const [i, el] of nodes.entries()) {
      const a = rect(el)
      const x0 = Math.max(0, Math.floor((a.left - box.left) * w / box.width))
      const x1 = Math.min(w, Math.ceil((a.right - box.left) * w / box.width))
      if (x1 <= x0) throw Error('Activity is no longer under the ring')
      const y0 = Math.floor(h / 2)
      const pixels = ring.getContext('2d').getImageData(x0, y0, x1 - x0, h - y0).data
      let last = pixels.length - 1
      // Decorative idle particles peak at 0.65 alpha. Look for solid tick pixels.
      while (last >= 0 && pixels[last] < 178) last -= 4
      if (last < 0) throw Error('No visible ring ticks in the sampled region')
      const y = y0 + 1 + Math.floor(last / (4 * (x1 - x0)))
      const edge = box.top + y * box.height / h
      const footerGap = Math.min(...controls.map(c => gapBetween(a, rect(c))))
      distances.push([a.top - edge, footerGap])
      if (a.top - edge < gap) issues.add('ring / activity')
      if (footerGap < gap) issues.add('activity / footer')
      if (nodes.slice(i + 1).some(other => gapBetween(a, rect(other)) < gap))
        issues.add('receipt / guide')
    }
    const buttons = [...zone.querySelectorAll('button'), ...footer.querySelectorAll('button')]
    for (const el of [...spokes, ...nodes, ...controls, ...buttons].filter(visible)) {
      const r = rect(el)
      if (r.left < -0.5 || r.top < -0.5 || r.right > innerWidth + 0.5 || r.bottom > innerHeight + 0.5)
        issues.add('outside viewport: ' + el.className)
    }
    if (frame < 2) await new Promise(resolve => setTimeout(resolve, 85))
  }
  return {
    diameter: +rect(ring).width.toFixed(1),
    ringGap: +Math.min(...distances.map(x => x[0])).toFixed(1),
    footerGap: +Math.min(...distances.map(x => x[1])).toFixed(1),
    issues: [...issues],
    dpr: +devicePixelRatio.toFixed(3),
    width: innerWidth,
    height: innerHeight,
  }
}
"""


def run():
    errors, results, diagnostics = [], [], []
    output = OUT / "home-layout"
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="SiftLayout-", ignore_cleanup_errors=True) as tmp, sync_playwright() as pw:
        root = Path(tmp)
        proc, browser, page = open_test(root, pw.chromium)
        try:
            page.on("pageerror", lambda e: errors.append(str(e)))
            session = page.context.new_cdp_session(page)

            def click(name):
                page.get_by_role("button", name=name, exact=True).first.click()

            def inspect(state):
                page.locator(".toast").wait_for(state="hidden", timeout=10000)
                page.locator(".home .ring-canvas").wait_for(state="visible")
                page.mouse.move(3, 3)
                for width, height, scale in VIEWPORTS:
                    session.send("Emulation.setDeviceMetricsOverride", {
                        "width": width, "height": height, "deviceScaleFactor": scale, "mobile": False,
                    })
                    page.wait_for_timeout(700)
                    result = page.evaluate(MEASURE, {
                        "gap": MIN_GAP, "waiting": state in ("waiting", "reduced"),
                    })
                    if (result["width"], result["height"]) != (width, height) or abs(result["dpr"] - scale) > 0.01:
                        raise RuntimeError(f"WebView did not apply requested metrics: {result}")
                    if state in ("welcome", "ready"):
                        tip = page.locator(".home-coach")
                        expect(tip).to_have_count(1)
                        result["issues"].extend(tip.evaluate(MEASURE_TIP))
                    elif page.locator(".home-coach").count():
                        result["issues"].append("guidance did not yield to an active task")
                    name = f"{state}-{width}x{height}"
                    page.screenshot(path=str(output / f"{name}.png"), scale="css")
                    original = next((item for item in results if item["width"] == width), None)
                    if original and abs(result["diameter"] - original["diameter"]) > 1:
                        result["issues"].append("ring changed size between tasks")
                    results.append({"name": name, "state": state, **result})
                    print(name, result, flush=True)
                    if result["issues"]:
                        errors.append(f"{name}: {result['issues']}")

            expect(page.locator(".home.welcome")).to_be_visible()
            page.wait_for_timeout(1200)
            inspect("welcome")
            click("开始设置")
            for _ in range(4):
                click("下一步")
            click("确认样例")
            click("开始只读试跑")
            page.get_by_text("已核对范围，同意按此设置处理新文件").click()
            click("完成设置并启用")
            expect(page.locator(".home.live")).to_be_visible(timeout=20000)
            page.wait_for_timeout(1300)
            inspect("ready")
            page.locator(".live-caption").click()
            expect(page.locator(".live-caption")).to_contain_text("已暂停")
            inspect("paused")
            page.locator(".live-caption").click()
            expect(page.locator(".live-caption")).not_to_contain_text("已暂停")
            page.locator(".toast").wait_for(state="hidden", timeout=10000)
            source = root / "模拟用户" / "下载"
            if not source.is_dir() or root.resolve() not in source.resolve().parents:
                raise RuntimeError("Missing isolated test download folder")
            name = "项目验收材料与会议纪要_内部修订版_请复核原件和最终归档去向_2026年12月.pdf"
            partial = source / (name + ".crdownload")
            partial.write_bytes(b"layout fixture")
            page.wait_for_timeout(800)
            partial.rename(source / name)
            expect(page.locator(".activity-zone")).to_contain_text(name, timeout=12000)
            receipt = page.locator(".activity-zone .receipt").element_handle()
            inspect("waiting")
            if not receipt.evaluate("node => node.isConnected"):
                errors.append("countdown remounted the receipt")
            page.emulate_media(reduced_motion="reduce")
            if not page.evaluate("matchMedia('(prefers-reduced-motion: reduce)').matches"):
                raise RuntimeError("WebView did not enable reduced motion")
            inspect("reduced")
            if not (source / name).is_file():
                errors.append("The waiting fixture unexpectedly moved")
        except Exception as exc:
            errors.append(str(exc))
            with suppress(PlaywrightError):
                page.screenshot(path=str(output / "failure.png"), scale="css", timeout=3000)
                diagnostics.append("failure.png")
            raise
        finally:
            try:
                write_review(
                    output, "WebView2 首页", "measurements.json",
                    {"minGap": MIN_GAP, "frames": results, "errors": errors, "diagnostics": diagnostics},
                    ("welcome", "ready", "paused", "waiting", "reduced"), VIEWPORTS,
                )
            finally:
                with suppress(PlaywrightError):
                    page.evaluate("() => { window.__TAURI_INTERNALS__.invoke('request', {req:{op:'exit'}}).catch(()=>{}); }")
                try:
                    proc.wait(timeout=5)
                except TimeoutExpired:
                    proc.terminate()
                    proc.wait(timeout=6)
                finally:
                    browser.close()
    if errors:
        raise SystemExit("Home layout failed\n" + "\n".join(errors))
    print(f"PASS home layout · {len(results)} screenshots · {output}")


if __name__ == "__main__":
    run()
