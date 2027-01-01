<p align="center">
  <img src="src-tauri/icons/128x128.png" alt="" width="74" height="74">
</p>

<h1 align="center">拾序 · Sift</h1>

<p align="center"><strong>下载时叫 004.pdf，归档后叫「年度报告.pdf」。</strong><br>
忘了新名字，搜 004 也能找回来。</p>

<p align="center">
  <a href="https://github.com/zep4yrs/sift/releases/latest"><strong>下载 Windows 版</strong></a>　·　
  <a href="https://cnb.cool/feng-qiao/sift/-/releases">CNB 国内下载</a>　·　
  <a href="https://work.feng-qiao.top/zh/works/sift?watch=auto-sort">看 34 秒实录</a>　·　
  <a href="docs/使用说明.md">使用手册</a>　·　
  <a href="README.en.md">English</a>
</p>

拾序在 Windows 上整理文件。你选好要观察的文件夹，告诉它哪类资料该放在哪儿。下一份下载完成时，它在本机读标题、建议名称，把符合授权样例的文件移到你指定的目录。**拿不准的留在原位，已经归档的可以撤销。**

<a href="https://work.feng-qiao.top/zh/works/sift?watch=auto-sort">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/screens/56-orbit-inspect.png">
    <img src="docs/demos/auto-sort.webp" width="100%" alt="播放自动归档实录。圆环记录一份试卷从下载、改名到按旧名找回并撤销的过程">
  </picture>
</a>

<p align="center">
  <a href="https://work.feng-qiao.top/zh/works/sift?watch=auto-sort"><strong>▶ 自动归档与撤销 · 34 秒</strong></a>　·　
  <a href="https://work.feng-qiao.top/zh/works/sift?watch=group-review"><strong>▶ 20 份文件的分组核对 · 27 秒</strong></a>
</p>

两段都是拾序桌面实录，点击预览可看完整视频，也能直接跳到某一步。[保存自动归档 MP4](https://github.com/zep4yrs/sift/releases/download/v1.0.0/Sift-1.0.0-auto-sort.mp4) · [保存分组核对 MP4](https://github.com/zep4yrs/sift/releases/download/v1.0.0/Sift-1.0.0-group-review.mp4)

## 先用一份试卷试试

第一次打开，点 **「用样本体验」→「模拟下载 D 卷」**。体验区自带文件，和你的个人目录分开。

| 你看到的变化 | 拾序做了什么 |
| --- | --- |
| 下载里出现 `004.pdf` | 等待文件写完，读取首页标题，核对已授权的命名样例 |
| 圆环上的 31 变成 32 | 把文件改名为 `线性代数期末模拟试卷_D卷.pdf`，移入「文档 / 学习 / 线性代数 / 期末模拟试卷」 |
| 按 <kbd>Ctrl</kbd> + <kbd>K</kbd> 搜 `004.pdf` | 找回原名、新名、归档时间和现在的位置 |
| 确认撤销 | 重新检查文件和原路径，恢复到下载目录，文件名也变回 `004.pdf` |

想先在浏览器里试试？[模拟归档一份年报、一组项目资料或一个开源工程](https://work.feng-qiao.top/zh/works/sift#experience)。网页演示只操作样本。

## 下载目录里还有安装包、压缩包和整份工程

下面的录屏里，20 份文件混在一起。点「行程出行」，确认清单里只有 10 份行程资料。安装程序和压缩包都留在原处，连名字带「机票订单」的 `机票订单.7z` 也没混进去。最后整批撤销，10 份资料回到原处。

<a href="https://work.feng-qiao.top/zh/works/sift?watch=group-review">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/screens/29-travel.png">
    <img src="docs/demos/group-review.webp" width="100%" alt="播放分组实录。先分别核对程序和压缩包，再选中十份出行资料，确认去向后整批撤销">
  </picture>
</a>

- **文件很多时**，在圆环上悬停就能看一组资料的数量、大小、格式和最近去向。点进去可以搜索、翻页、按组核对。识别在后台逐份进行，随时能暂停。
- **文件有关联时**，同一项目的需求文档、封面和演示视频可以归成一组。年报按公司、年份和版本区分，摘要与修订稿各自保留。
- **只记得一点线索时**，试试搜「上周从桌面归档到文档的 PDF」或「今天的线性代数试卷，不要答案」。开启本机索引后，还可以按标题和封面主色查找。

[看 160 组资料的清单](docs/screens/50-all-groups.png) · [看组合搜索](docs/screens/45-search.png) · [看同内容副本核对](docs/screens/48-twins.png) · [看个人归档习惯](docs/screens/54-habits.png)

## 选一个版本

**一般选标准版。** 两版都支持 Windows x64，需要 WebView2。安装包适合日常使用，免安装包完整解压后打开 `Sift.exe`。当前版本未签名，下载后可[核对 SHA-256](docs/releases/1.0.0/SHA256SUMS.txt)。

| 1.0.0 | 安装包 | 免安装包 | 本机识别 |
| --- | --- | --- | --- |
| **标准版** | [下载 EXE](https://github.com/zep4yrs/sift/releases/download/v1.0.0/Sift-1.0.0-Windows-x64-setup.exe) | [下载 ZIP](https://github.com/zep4yrs/sift/releases/download/v1.0.0/Sift-1.0.0-Windows-x64-portable.zip) | PP-OCRv6 Tiny 与 Windows OCR 交叉核对，BGE 辅助判断中文主题 |
| **Lite** | [下载 EXE](https://github.com/zep4yrs/sift/releases/download/v1.0.0/Sift-1.0.0-Lite-Windows-x64-setup.exe) | [下载 ZIP](https://github.com/zep4yrs/sift/releases/download/v1.0.0/Sift-1.0.0-Lite-Windows-x64-portable.zip) | 系统 OCR 和轻量规则，适合文件名已经写清用途的资料 |

从 0.1.1 升级，请先从托盘退出旧版。两个版本共用设置和历史。已有草稿、保留项和撤销记录继续有效，新增的识别与学习选项默认关闭。[查看更新记录](CHANGELOG.md)

### 扫描件看不清时，再让 GLM-OCR 读一遍

在图片或 PDF 详情里点 **「安装 GLM-OCR」**，或打开「设置 → 自动整理 → GLM-OCR 标题复核」。点「下载并安装」后，拾序会下载、校验、解压并启用增强包。两版都支持，日常整理可以跳过。

- 可自动选择 CNB 或 GitHub，也能手选来源、暂停和续传。下载约 1.38 GB，安装期间建议预留 3 GB。
- 已有 1.0.0 或 0.1.1 官方 ZIP，可以直接导入。也可选择已有的 `Sift-GLM-OCR` 文件夹。
- 点击「GLM-OCR 复核」才加载 CPU 模型。它只读图片或 PDF 首页上部，标题建议由你决定是否采用。

[看安装窗口](docs/screens/58-model-installer.png) · [看复核结果](docs/screens/22-vision-result.png) · [官方源码](https://github.com/zai-org/GLM-OCR) · [模型、权重与许可](src-tauri/MODELS.md) · [拾序推理程序](scripts/vision.cpp)

## 什么时候会移动我的文件？

第一次设置时，先选来源和去向，再决定自动程度、是否读取内容以及哪些样例可以沿用。最后一次试跑只预览。确认启用后，拾序才开始监听。

| 情况 | 处理方式 |
| --- | --- |
| 新下载有明确完成信号，文件稳定且符合已授权的样例 | 可按设置自动改名、同盘移动并记录原路径 |
| 旧文件、直接复制、识别冲突或只有相似度线索 | 保持原位，等你核对。开启历史学习后，两次一致的手动归档可以提供去向建议，撤销后不再参考那次决定 |
| 文件夹、开源工程和刚解压的资源 | 只观察来源第一层。陌生文件夹不拆开。普通目录需要单独预检和确认才能整夹移动，工程及配套文件受保护 |
| 同名目标、跨盘、重复文件 | 不覆盖。跨盘只预览。核对重复只读候选文件，不删除副本 |
| 批量任务中断 | 保留已完成记录。两端文件身份不明时暂停，在「整理历史」中重新核对 |

文件内容、名称、样例和历史留在本机。可以关闭内容识别，标题索引也可单独清除。下载增强包时才访问所选发行源及其下载节点。源码链接会打开外部浏览器。

## 开发与验证

准备提改动时，请先看[贡献指南](CONTRIBUTING.md)和[工程约束与合并标准](docs/工程约束.md)。界面改动可直接对照[实测截图](docs/视觉语言规范.md)和[可交互的正反例](docs/视觉语言规范.html#acceptance)（下载后用浏览器打开）。

下一版计划让拾序记住纠正，把同一批资料里重复的问题合在一起问。[1.1 开发任务与验收标准](docs/development-1.1.md) · [1.2 至 2.0 路线图](docs/roadmap.md)

前端使用 React 和 TypeScript，桌面层使用 Tauri，Rust 负责目录监听、识别、移动和撤销记录。开发环境需要 Windows、Rust MSVC、Visual Studio C++ Build Tools、Windows SDK、Node.js 24 和 PowerShell 7。

```powershell
npm ci
. .\scripts\windows.ps1
npm run desktop
```

运行 `npm test` 检查前端与两版内核。1.0.0 还在隔离目录里实测了 **5,000 份文件的同盘移动与恢复**。识别测试使用固定样本，真实目录的准确率取决于内容与画质。[查看验收数据和测试边界](docs/交付验收.md)

[构建、测试和发布](docs/开发与发布.md) · [使用手册](docs/使用说明.md) · [视觉语言规范](docs/视觉语言规范.md) · [问题反馈](https://github.com/zep4yrs/sift/issues) · [GitHub](https://github.com/zep4yrs/sift) · [CNB](https://cnb.cool/feng-qiao/sift)

反馈问题时，开发版可点击“设置”标题旁的版本号复制构建信息。反馈误分类请提供脱敏的文件名、预期分组和实际结果，避免上传原件、私人路径或数据库。改动移动与撤销逻辑时，请附临时目录测试，核对原件和目标。

拾序自有代码采用 [GPL-3.0-only](LICENSE)，不提供担保。模型、字库和第三方代码保留各自许可，见 [NOTICE](NOTICE.txt) 和 [第三方声明](src-tauri/THIRD-PARTY.txt)。发布修改版时请标明修改和来源。
