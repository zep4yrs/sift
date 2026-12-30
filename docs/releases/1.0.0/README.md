## 拾序 · Sift 1.0.0

在圆环上预览项目和文件去向，后台读完几百份资料的标题，按自己的归档习惯核对建议。随时按 Ctrl+K，从一句“上周从桌面归档到文档的 PDF”找回文件。

[GitHub 下载全部附件](https://github.com/zep4yrs/sift/releases/tag/v1.0.0) · [作品与交互演示](https://work.feng-qiao.top/zh/works/sift) · [使用手册](https://work.feng-qiao.top/zh/manual/sift) · [Source and build instructions](https://github.com/zep4yrs/sift/tree/v1.0.0)

### 选择下载

| 文件 | 用途 |
| --- | --- |
| Sift-1.0.0-Windows-x64-setup.exe | 推荐。为当前用户安装标准版，包含 PP-OCRv6 Tiny 和 BGE 中文模型 |
| Sift-1.0.0-Windows-x64-portable.zip | 标准版免安装包。完整解压后运行 Sift.exe |
| 带 Lite 的 setup.exe 或 portable.zip | 轻量版，使用 Windows OCR 和文件名匹配 |
| Sift-GLM-OCR-1.0.0-Q8-CPU.zip | 可选，约 1.38 GB。可在拾序里直接安装，也支持导入此 ZIP |
| auto-sort.mp4 与 group-review.mp4 | 自动归档、分类核对和撤销过程实录 |
| SHA256SUMS.txt | 发行附件的 SHA-256 摘要 |

### 这次可以做什么

- 在「设置 → 自动整理 → GLM-OCR 标题复核」或图片、PDF 详情中直接安装增强包。支持 CNB 和 GitHub、断点续传、校验和离线导入。已有 0.1.1 增强包 ZIP 可以复用。模型只在手动复核时加载。
- 从一组不同年份的报告里识别公司、年份、摘要和修订稿。授权后，按你之前确认过的去向建议下一份放在哪里，随时可以忘记。
- 让本机在后台逐份识别标题，随时暂停或继续。可选的标题和封面颜色索引可以单独清除。音乐标签、照片拍摄时间需单独授权。
- 在可搜索、可翻页的清单中核对资料组、已有文件夹和同内容副本。批量移动和撤销都可以在当前文件完成后停止。
- 保留工程、同名字幕、照片附件和分卷压缩包。中断后存在冲突时先暂停，在历史中重新核对原位置和归档位置。
- 使用 Ctrl+K 按时间、来源、去向、类型、大小、标题或主色检索。相关版本只给线索。核对重复只读候选文件，保留所有副本。

### 安装与升级

Windows x64，需要 WebView2。本版未签名。首次建议点“用样本体验”。从 0.1.1 升级前请在托盘退出旧版。原设置、历史、草稿与保留项继续生效，新增的历史学习、自动识别、媒体标签和标题索引保持关闭。已有文件仍需确认，同盘移动，跨盘只预览，不覆盖同名项。

Sift 1.0 adds background title recognition, project and edition grouping, personal filing suggestions, local search, read-only duplicate checks, interruptible batches and conflict recovery. Existing 0.1.1 profiles keep their permissions. Windows x64 with WebView2 is required. The UI is in Chinese and the packages are unsigned. Standard and Lite share a profile. The optional GLM-OCR CPU pack installs directly from Settings or an eligible file's details. Downloads support resume, integrity checks and offline ZIP import. Sift is GPL-3.0-only. Third-party models retain their own licenses.
