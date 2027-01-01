"""Build a local, script-free review sheet from this run's screenshots only."""

from __future__ import annotations

import json
from html import escape
from pathlib import Path
from struct import unpack

TITLES = {
    "welcome": "首次打开",
    "ready": "启用后 · 预览已有文件",
    "paused": "暂停整理",
    "waiting": "等待下载 · 长文件名",
    "reduced": "减少动态效果",
    "suggest": "只生成建议",
    "interrupted": "整理中断",
    "sample-tip": "引导 · 用样本体验",
    "setup": "关闭引导后开始设置",
    "sample-download": "体验区 · 模拟下载",
    "watch-tip": "引导 · 新下载",
    "settings": "设置 · 自动整理",
    "copy-version": "复制版本信息",
    "manual-copy": "剪贴板不可用",
    "waiting-list": "等待中的文件",
    "interrupted-history": "中断记录",
    "undo-failures": "撤销未完成",
    "retry-detail": "失败原因与处理建议",
    "retry-confirm": "只重试选中项",
    "history-names": "历史 · 原名和归档名",
    "restored-detail": "已放回原位置",
    "recheck-paths": "复核前保留两处路径",
    "rechecked": "复核后恢复定位",
    "ring": "分支停留 · 默认动效",
    "ring-system": "分支停留 · 系统减少动态效果",
    "ring-setting": "分支停留 · 应用减少动态效果",
    "existing": "已有文件清单",
    "plan": "整理方案 · 键盘焦点",
    "content": "只读预览",
    "confirm": "归档前确认",
}

STYLE = """
*{box-sizing:border-box}html{scroll-behavior:smooth}body{margin:0;color:#16181e;background:#f6f7fa;
font:15px/1.6 system-ui,"Microsoft YaHei",sans-serif}main{max-width:1536px;margin:auto;padding:32px 3vw}
header{display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:12px}
h1{margin:0;font-size:24px;letter-spacing:-.5px}h2{font-size:16px;margin:0 0 10px}b{color:#08724d}
a{color:#174bff;text-decoration:none}a:hover{text-decoration:underline}
section{margin:32px 0;scroll-margin-top:16px}article{display:grid;grid-template-columns:repeat(3,1fr);gap:16px}
figure{margin:0;min-width:0}figure a{display:block;background:white;border:1px solid #dfe3ed;
border-radius:10px;overflow:hidden}figure a:hover{border-color:#174bff}
img{display:block;width:100%;height:auto}figcaption{margin-top:8px;font:13px/1.55 system-ui;
color:#535b6b;font-variant-numeric:tabular-nums}nav{display:flex;gap:7px 16px;flex-wrap:wrap;font-size:13px;
padding:16px 0;border-bottom:1px solid #dce1eb}nav a{color:#495267}
.bad{color:#ac321b;overflow-wrap:anywhere}.bad a{border-color:#ce5f47}
li{margin:5px 0}footer{padding:12px 0 24px;text-align:right}
@media(max-width:860px){article{grid-template-columns:1fr}main{padding:20px}section{margin-top:24px}}
@media(prefers-reduced-motion:reduce){html{scroll-behavior:auto}}
"""


def check_png(path: Path, width: int, height: int):
    with path.open("rb") as stream:
        header = stream.read(24)
        stream.seek(-12, 2)
        end = stream.read()
    if (
        len(header) != 24
        or header[:8] != b"\x89PNG\r\n\x1a\n"
        or header[12:16] != b"IHDR"
        or unpack(">II", header[16:24]) != (width, height)
        or end[4:8] != b"IEND"
    ):
        raise ValueError(f"截图不完整或大小不符 · {path.name}")


def write_review(output, title, filename, report, scenes, views):
    errors = report["errors"]
    records = {(r["state"], r["width"], r["height"]): r for r in report["frames"]}
    if len(records) != len(report["frames"]):
        errors.append("重复的场景记录")
    sections, nav = [], []
    count = 0
    for number, scene in enumerate(scenes, 1):
        cards = []
        for width, height, scale in views:
            row = records.get((scene, width, height))
            caption = f"{width} × {height} · {scale:.0%}"
            try:
                if not row:
                    raise ValueError(f"缺少场景 · {scene}")
                if abs(row["dpr"] - scale) > 0.01:
                    raise ValueError(f"缩放不符 · {scene}")
                image = row["name"] + ".png"
                check_png(output / image, width, height)
                count += 1
            except (OSError, ValueError) as error:
                errors.append(f"{caption} · {error}")
                cards.append(f'<figure class="bad">{caption} · 缺少有效截图</figure>')
                continue
            if "ringGap" in row:
                caption += f"　环下 {row['ringGap']} px · 底栏 {row['footerGap']} px"
            issues = escape(" · ".join(row["issues"]))
            css = ' class="bad"' if issues else ""
            url = escape(image)
            cards.append(
                f'<figure{css}><a href="{url}"><img src="{url}" loading="lazy" '
                f'width="{width}" height="{height}" alt="{escape(TITLES[scene])} {width}"></a>'
                f"<figcaption>{caption}</figcaption>{issues}</figure>"
            )
        label = escape(TITLES[scene])
        nav.append(f'<a href="#s{number}">{label}</a>')
        sections.append(
            f'<section id="s{number}"><h2>{number:02}　{label}</h2><article>{"".join(cards)}</article></section>'
        )
    (output / filename).write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf8")
    status = '<b class="bad">未通过</b>' if errors else "<b>自动检查通过</b>"
    findings = "".join(f"<li>{escape(error)}</li>" for error in errors)
    links = "".join(
        f'<li><a href="{escape(name)}">{escape(name)}</a></li>' for name in report.get("diagnostics", [])
    )
    html = (
        f'<!doctype html><html lang="zh-CN"><meta charset="utf-8"><title>拾序 · {title}</title>'
        f'<meta name="viewport" content="width=device-width,initial-scale=1"><style>{STYLE}</style>'
        f'<main id="top"><header><h1>拾序 · {title}</h1><div>{status}　{count} 张整窗截图　'
        f'<a href="{filename}">测量记录 ↗</a></div></header>'
        f'<ul class="bad">{findings}{links}</ul><nav>{"".join(nav)}</nav>{"".join(sections)}'
        '<footer><a href="#top">返回目录 ↑</a></footer></main></html>'
    )
    (output / "index.html").write_text(html, encoding="utf8")
