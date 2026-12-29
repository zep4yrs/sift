# Sift · 拾序

Sift is a local file organizer for Windows x64. It can read a title from a scan, turn a name like `004.pdf` into a useful filename, and move it next to the rest of the project. The original name stays searchable in your history.

[Get Sift](https://github.com/zep4yrs/sift/releases/latest) · [CNB downloads](https://cnb.cool/feng-qiao/sift/-/releases) · [Try the walkthrough](https://work.feng-qiao.top/en/works/sift) · [中文](README.md)

![Sift showing the six file types and a renamed exam paper](docs/screens/10-auto.png)

## Try it safely

The desktop interface is in Chinese. Download the standard Windows installer or extract the portable ZIP. The app requires WebView2. The builds are unsigned. Compare your download against SHA256SUMS.txt in the release.

1. Choose **用样本体验** to open a separate workspace with real sample files.
2. Choose **模拟下载 D 卷** to simulate a download. Watch the paper acquire a name and move into its course folder.
3. Open **整理历史**, search for `004.pdf` and select **撤销此项** to restore its original name and location.

For personal folders, complete the six setup steps and review the read-only dry run. Only new downloads with a reliable completion signal and matching permissions are eligible for automatic moves. Existing files need confirmation. Sift watches only the top level and leaves unfamiliar folders alone. A folder can only move intact after a separate inspection and approval. Sift refuses to overwrite files. Cross-volume moves are preview-only.

## Local recognition

The standard build compares Windows OCR with PP-OCRv6 Tiny and uses a small BGE model for Chinese topic suggestions. Lite uses Windows OCR and lightweight matching. The optional GLM-OCR CPU pack is a separate download. Extract it and choose the Sift-GLM-OCR folder in settings, then request a second reading of a specific page. This never authorizes a move.

Content reading is optional. There is no cloud inference or automatic model download. Settings, filenames and history stay on your machine. Use synthetic examples when reporting a problem.

## Build and license

Install the Rust MSVC toolchain, Visual Studio C++ Build Tools, Windows SDK, Node.js 24, WebView2 and PowerShell 7. Run `npm ci`, then `. .\scripts\windows.ps1` and `npm run desktop`. Run `npm test` for the default and Lite checks. Create the Windows packages with `npm run package:windows` and `npm run package:lite`.

Sift's own code is [GPL-3.0-only](LICENSE), without warranty. Third-party components and model weights retain their respective licenses. See [NOTICE](NOTICE.txt), [model details](src-tauri/MODELS.md) and [third-party notices](src-tauri/THIRD-PARTY.txt).
