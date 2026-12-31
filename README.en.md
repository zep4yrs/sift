<p align="center">
  <img src="src-tauri/icons/128x128.png" alt="" width="74" height="74">
</p>

<h1 align="center">Sift · 拾序</h1>

<p align="center"><strong>Download 004.pdf. File it as Annual Report.pdf.</strong><br>
Only remember the old name? Search for 004.</p>

<p align="center">
  <a href="https://github.com/zep4yrs/sift/releases/latest"><strong>Get Sift for Windows</strong></a> ·
  <a href="https://cnb.cool/feng-qiao/sift/-/releases">CNB mirror</a> ·
  <a href="https://work.feng-qiao.top/en/works/sift?watch=auto-sort">Watch the 34-second demo</a> ·
  <a href="https://work.feng-qiao.top/en/manual/sift">Guide</a> ·
  <a href="README.md">中文</a>
</p>

Sift organizes files on your Windows PC. Choose the folders it can watch and show it where a few examples belong. When a new download finishes, Sift reads its title locally, suggests a name and moves it if your settings allow. **Uncertain files stay put. You can undo a move.** The desktop interface is in Chinese.

<a href="https://work.feng-qiao.top/en/works/sift?watch=auto-sort">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/screens/56-orbit-inspect.png">
    <img src="docs/demos/auto-sort.webp" width="100%" alt="Play the desktop recording. Sift renames a downloaded exam paper, files it, then finds it by its old name and undoes the move.">
  </picture>
</a>

<p align="center">
  <a href="https://work.feng-qiao.top/en/works/sift?watch=auto-sort"><strong>▶ Auto filing and undo · 34 sec</strong></a> ·
  <a href="https://work.feng-qiao.top/en/works/sift?watch=group-review"><strong>▶ Review 20 mixed files · 27 sec</strong></a>
</p>

The previews are excerpts from two silent desktop recordings. Click through for the full video with English chapter links, or save the MP4 files for [automatic filing](https://github.com/zep4yrs/sift/releases/download/v1.0.0/Sift-1.0.0-auto-sort.mp4) and [group review](https://github.com/zep4yrs/sift/releases/download/v1.0.0/Sift-1.0.0-group-review.mp4).

## Try it with a single PDF

Choose **用样本体验** to open an isolated sample workspace. Then choose **模拟下载 D 卷** to simulate a download. Sift uses real files in the sample workspace and leaves your personal folders alone.

| What you see | What happened |
| --- | --- |
| `004.pdf` appears in Downloads | Sift waits for the write to finish and checks the title against an approved example. |
| The ring count goes from 31 to 32 | Sift renames the exam paper to `线性代数期末模拟试卷_D卷.pdf` and files it in the linear algebra folder. |
| Press <kbd>Ctrl</kbd> + <kbd>K</kbd> and search for `004.pdf` | The record shows both names, the time of the move and the current location. |
| Confirm undo | Sift checks the file and the old path, then restores `004.pdf` to Downloads. |

Prefer to try it in a browser first? [Run the interactive examples](https://work.feng-qiao.top/en/works/sift#experience) for an annual report, a set of project files and an open-source folder.

## What about archives, installers and code?

The second video starts with 20 mixed files. Selecting the travel group puts just 10 documents on the confirmation list. Installers and archives stay in place, even a 7-Zip file whose name means “flight booking.” One batch undo restores all 10 travel documents.

<a href="https://work.feng-qiao.top/en/works/sift?watch=group-review">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/screens/29-travel.png">
    <img src="docs/demos/group-review.webp" width="100%" alt="Play the recorded group review, from inspecting installers and archives to filing and restoring 10 travel documents.">
  </picture>
</a>

- **A large backlog.** Hover over a ring segment to see file count, size, formats and the latest destination. Search and page through the list while title recognition runs in the background. Pause whenever you like.
- **Related material.** A brief, cover image and presentation can belong to the same project. Reports can be grouped by company and year while keeping summaries and revisions distinct.
- **A few clues.** Combine source, destination, format, size, date and subject in search. Chinese queries can exclude terms such as 「不要答案」 to leave answer keys out. With the local index enabled, search by title or cover color, too.

[160 collections](docs/screens/50-all-groups.png) · [Search](docs/screens/45-search.png) · [Duplicate check](docs/screens/48-twins.png) · [Learned preferences](docs/screens/54-habits.png)

## Choose an edition

**Start with Standard** for scans and Chinese documents. Both editions require Windows x64 and WebView2. For the portable edition, extract the whole ZIP and start `Sift.exe`. The builds are unsigned. [Verify your download against the SHA-256 checksums](docs/releases/1.0.0/SHA256SUMS.txt).

| 1.0.0 | Installer | Portable | Local recognition |
| --- | --- | --- | --- |
| **Standard** | [EXE](https://github.com/zep4yrs/sift/releases/download/v1.0.0/Sift-1.0.0-Windows-x64-setup.exe) | [ZIP](https://github.com/zep4yrs/sift/releases/download/v1.0.0/Sift-1.0.0-Windows-x64-portable.zip) | Compares PP-OCRv6 Tiny with Windows OCR. BGE suggests Chinese topics. |
| **Lite** | [EXE](https://github.com/zep4yrs/sift/releases/download/v1.0.0/Sift-1.0.0-Lite-Windows-x64-setup.exe) | [ZIP](https://github.com/zep4yrs/sift/releases/download/v1.0.0/Sift-1.0.0-Lite-Windows-x64-portable.zip) | Windows OCR and lightweight matching for files with descriptive names. |

Upgrading from 0.1.1? Quit the old app from the tray first. Both editions share a profile. Settings, drafts, holds and undo history carry over. New recognition and learning permissions start off. [Read the release notes](docs/releases/1.0.0/README.md).

### Get a second reading with GLM-OCR

Select **安装 GLM-OCR** in the details of an image or PDF, or open **设置 → 自动整理 → GLM-OCR 标题复核**. Select **下载并安装** to download, verify, unpack and activate the optional CPU model in either edition.

- Sift tries CNB first and falls back to GitHub. Pick a mirror manually, pause and resume, or import an official 1.0.0 or 0.1.1 ZIP. You can also select an existing `Sift-GLM-OCR` directory.
- Allow about 3 GB of space for the 1.38 GB download and installation. Sift checks the ZIP's SHA-256 and verifies 22 runtime files against an embedded BLAKE3 manifest.
- The model loads only when you select **GLM-OCR 复核**. It reads the top of an image or the first page of a PDF. You decide whether to use the title.

[Installer](docs/screens/58-model-installer.png) · [Second reading](docs/screens/22-vision-result.png) · [Upstream source](https://github.com/zai-org/GLM-OCR) · [Models and licenses](src-tauri/MODELS.md) · [Sift inference code](scripts/vision.cpp)

## When can Sift move a file?

For personal folders, complete the six setup steps and review the read-only dry run. Monitoring starts after you approve the settings.

| Situation | What Sift does |
| --- | --- |
| A stable new download matches an approved example | Can rename it and move it on the same drive, recording the old path. |
| Existing files, direct copies, uncertain titles or similarity alone | Waits for review. If you opt in, two consistent manual filings can suggest a destination. Undoing an example removes its influence. |
| Folders, code and extracted projects | Watches only the top level. Keeps unfamiliar folders intact. Ordinary folders need a separate inspection and approval. Code projects and related resources are protected. |
| Name collisions, different drives or duplicate candidates | Refuses to overwrite. Cross-drive operations are previews only. Duplicate checks are read-only. |
| Interrupted batches | Retains completed records. When file identities are ambiguous, pauses for you to check both paths. |

File contents, names, examples and history stay on your PC. Content reading is optional. You can clear the local title index independently. Requesting an add-on download contacts the selected release host and its download network. Source links open in your browser.

## Build and contribute

Before submitting a change, see the [contribution guide](CONTRIBUTING.md), [engineering and review criteria](docs/工程约束.md) and [visual acceptance examples](docs/视觉语言规范.md) in Chinese. Open the [interactive comparisons](docs/视觉语言规范.html#acceptance) locally in a browser.

The next release aims to learn from corrections and let you resolve repeated filing questions in one decision. See the [1.1 development and acceptance plan](docs/development-1.1.md) and the [roadmap to 2.0](docs/roadmap.md), both in Chinese.

Sift uses React, TypeScript, Tauri and Rust. Install Rust stable MSVC, Visual Studio C++ Build Tools, the Windows SDK, Node.js 24, WebView2 and PowerShell 7.

```powershell
npm ci
. .\scripts\windows.ps1
npm run desktop
```

Run `npm test` for frontend and core checks. Tests for 1.0.0 also moved and restored 5,000 temporary files on one drive. The OCR fixtures are a small controlled sample. [Test results and limits](docs/交付验收.md) · [Build and release guide](docs/开发与发布.md) · [User guide](https://work.feng-qiao.top/en/manual/sift)

[Report an issue](https://github.com/zep4yrs/sift/issues) with a sanitized filename, expected group and actual result. Leave out original documents, private paths and databases. For changes to moves or undo, include a disposable-folder test that checks both source and destination.

Sift's own code is [GPL-3.0-only](LICENSE), without warranty. Models, fonts and third-party code retain their respective licenses. See [NOTICE](NOTICE.txt) and [third-party notices](src-tauri/THIRD-PARTY.txt).
