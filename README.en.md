# Sift · 拾序

Sift is a local file organizer for Windows x64. It can read a title from a scan, turn a name like `004.pdf` into a useful filename, and move it next to the rest of the project. The original name stays searchable in your history.

[Get Sift](https://github.com/zep4yrs/sift/releases/latest) · [CNB downloads](https://cnb.cool/feng-qiao/sift/-/releases) · [Try the walkthrough](https://work.feng-qiao.top/en/works/sift) · [中文](README.md)

![The ring previews a collection, its size, most recent file and location](docs/screens/56-orbit-inspect.png)

## What's new in 1.0

Hover over a colored section of the ring to see its file count, total size, formats and most recent destination. Open a collection or press Ctrl+K to search by old or new name, title, date, source, destination, size or indexed cover color. Chinese search phrases can combine filters and exclusions.

Recognize document headings in a pausable background queue. Group a company's reports by year, keeping summaries and corrections distinct. Sift can suggest a destination after two consistent manual filings from the same source, project and format. You can forget a suggestion or undo its examples. Media tags, automatic background recognition and a persistent title index have separate controls.

Review duplicate candidates without deleting anything. Pause a batch after its current file, inspect the completed subset and undo it. Sidecars, multi-volume archives and likely extraction bursts stay together. After an interruption, Sift checks file identities before updating history and pauses on ambiguous results.

To upgrade from 0.1.1, quit the previous app from the tray. Profiles retain their settings, draft, holds and undo history. New indexing, learning, automatic recognition and media permissions stay off until enabled.

[Search](docs/screens/45-search.png) · [160 collections](docs/screens/50-all-groups.png) · [Duplicate check](docs/screens/48-twins.png) · [Release notes and downloads](https://github.com/zep4yrs/sift/releases/tag/v1.0.0)

## Try it safely

The desktop interface is in Chinese. Download the standard Windows installer or extract the portable ZIP. The app requires WebView2. The builds are unsigned. Compare your download against SHA256SUMS.txt in the release.

1. Choose **用样本体验** to open a separate workspace with real sample files.
2. Choose **模拟下载 D 卷** to simulate a download. Watch the paper acquire a name and move into its course folder.
3. Open **整理历史**, search for `004.pdf` and select **撤销此项** to restore its original name and location.

For personal folders, complete the six setup steps and review the read-only dry run. Only new downloads with a reliable completion signal and matching permissions are eligible for automatic moves. Existing files need confirmation. Sift watches only the top level and leaves unfamiliar folders alone. A folder can only move intact after a separate inspection and approval. Sift refuses to overwrite files. Cross-volume moves are preview-only.

## Local recognition

The standard build compares Windows OCR with PP-OCRv6 Tiny and uses a small BGE model for Chinese topic suggestions. Lite uses Windows OCR and lightweight matching. For an optional second reading, open **设置 → 自动整理 → GLM-OCR 标题复核** or use **安装 GLM-OCR** in the details of an eligible image or PDF. Select **下载并安装** to fetch the 1.38 GB CPU pack. Allow about 3 GB of free space during installation. You can choose CNB or GitHub, pause and resume, import an official 1.0.0 or 0.1.1 ZIP, or select an existing Sift-GLM-OCR directory. Sift checks the archive's SHA-256 and verifies 22 runtime files against the embedded BLAKE3 manifest. The model loads on request. Its reading never authorizes a move. [See the installer and source links](docs/screens/58-model-installer.png).

Content reading is optional. There is no cloud inference or automatic model download. The installer contacts the selected release host and its download network only on request. Source links open in your browser. Settings, filenames and history stay on your machine. Use synthetic examples when reporting a problem.

## Build and license

Install the Rust MSVC toolchain, Visual Studio C++ Build Tools, Windows SDK, Node.js 24, WebView2 and PowerShell 7. Run `npm ci`, then `. .\scripts\windows.ps1` and `npm run desktop`. Run `npm test` for the default and Lite checks. Create the Windows packages with `npm run package:windows` and `npm run package:lite`.

Sift's own code is [GPL-3.0-only](LICENSE), without warranty. Third-party components and model weights retain their respective licenses. See [NOTICE](NOTICE.txt), [model details](src-tauri/MODELS.md) and [third-party notices](src-tauri/THIRD-PARTY.txt).
