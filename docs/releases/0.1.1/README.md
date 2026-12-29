## 拾序 · Sift 0.1.1

让下载的文件有个好名字，也有个找得到的位置。首次启用时先确认目录与样例，已有文件保持原位。支持在本机识别标题、自动归档、跨格式分组、按旧名称查找与撤销。

[GitHub 下载全部附件](https://github.com/zep4yrs/sift/releases/tag/v0.1.1) · [作品与交互演示](https://work.feng-qiao.top/zh/works/sift) · [使用手册](https://work.feng-qiao.top/zh/manual/sift) · [Source and build instructions](https://github.com/zep4yrs/sift/tree/v0.1.1)

### 选择下载

| 文件 | 用途 |
| --- | --- |
| Sift-0.1.1-Windows-x64-setup.exe | 推荐。为当前用户安装标准版，包含 PP-OCRv6 Tiny 和 BGE 中文模型 |
| Sift-0.1.1-Windows-x64-portable.zip | 标准版免安装包。完整解压后运行 Sift.exe |
| 带 Lite 的 setup.exe 或 portable.zip | 轻量版，使用 Windows OCR 和文件名匹配 |
| Sift-GLM-OCR-0.1.1-Q8-CPU.zip | 可选的本地视觉复核包。约 1.38 GB，解压后选择 Sift-GLM-OCR 文件夹 |
| auto-sort.mp4 与 group-review.mp4 | 自动归档、分类核对和撤销过程实录 |
| SHA256SUMS.txt | 发行附件的 SHA-256 摘要 |

### 本版改进

- 英文名称按完整单词判断，安装程序与压缩包不会因片段重合而被归进出行文档。
- 同一组必须来源与实际去向一致。选组后只显示该组，允许逐项取消。
- 遇到资料编号等页眉时继续查找标题。降低了轻量模型在 CPU 上的线程开销。

Windows x64，需要 WebView2。当前构建未签名。建议先点「用样本体验」。跨盘只预览，不覆盖同名项。升级前请在托盘退出早期版本。

The desktop UI is in Chinese. The app processes files locally. Standard and Lite editions share the same profile. The GLM-OCR add-on is optional. The source code is licensed under GPL-3.0-only. Third-party models retain their original licenses.
