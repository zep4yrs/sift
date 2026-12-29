# 拾序 · Sift

**让刚下载的文件有个好名字，也有个找得到的位置。**

拾序是一款 Windows 本地文件整理工具。先确认要观察的位置和文件去向，再给它几个样例。遇到 `004.pdf` 这样的名字，它可以在本机识别标题，把文件改成 `年度报告.pdf`，和前几年的年度报告放在一起。用旧名也能搜到归档记录。

[下载 Windows 版](https://github.com/zep4yrs/sift/releases/latest) · [CNB 国内下载](https://cnb.cool/feng-qiao/sift/-/releases) · [产品演示](https://work.feng-qiao.top/zh/works/sift) · [使用手册](docs/使用说明.md) · [English](README.en.md)

![拾序的体验区。圆环汇总六种文件类型，底部显示试卷从旧名到新名的变化。](docs/screens/10-auto.png)

## 第一次使用

1. 从发行页下载标准版安装程序，或把 portable 压缩包解压到一个独立文件夹后打开 Sift.exe。适用于 Windows x64，需要 WebView2。当前构建未签名，下载后可以对照 SHA256SUMS.txt 检查文件。
2. 先点「用样本体验」，再点「模拟下载 D 卷」。体验区与个人目录分开。观察自动改名和归档，再到「整理历史」用旧名搜索，试一次撤销。
3. 打开「开始设置」，确认来源、去向、自动程度、内容读取和可沿用的样例。只读试跑后才会启用。原有文件保留在原位，等你在「存量预览」里确认。

| 版本 | 适合谁 | 本地识别 |
| --- | --- | --- |
| 标准版 | 经常整理扫描件、文档和截图 | Windows OCR 与 PP-OCRv6 Tiny 交叉核对，BGE 中文模型辅助判断主题 |
| Lite | 主要按文件名和类型整理 | 使用系统 OCR 与轻量规则，识别中文需要对应的系统语言包 |
| GLM-OCR 增强包 | 偶尔需要再读一次模糊标题 | 单独下载，解压后在「设置 → 自动整理」中指定 Sift-GLM-OCR 文件夹。点击复核时才加载，结果需要确认 |

## 会动哪些文件

- **新下载**　只有在下载完成、文件稳定、等待期结束且满足授权条件时才自动归档。直接复制、判断冲突或来源不确定的文件会等待核对。
- **一组资料**　同一项目的文档、图片和视频可以一起归组。预览会显示匹配依据、文件列表和实际目标。确认过的样例只在指定来源、主题和格式下生效。
- **整份工程**　仅观察来源目录的第一层。陌生文件夹默认保持原位。普通文件夹需先允许预检，再单独确认整夹移动。工程目录、配套资源和链接受保护。
- **真实移动**　同盘归档后可以在资源管理器中找到文件。跨盘只预览，不覆盖同名文件。撤销前会重新检查原名和文件身份。回收站入口只打开系统窗口。

[查看压缩包确认清单](docs/screens/28-archives.png) · [查看出行分组](docs/screens/29-travel.png) · [查看增强复核](docs/screens/22-vision-result.png)

## 隐私与实测范围

应用不上传文件内容，不自动下载模型。可以关闭内容识别。文件名、目标位置、样例和操作记录保存在本机。请勿在公开反馈中附上原件、私人路径或数据库。

- [本机模型](src-tauri/MODELS.md) 介绍模型来源、处理范围与许可。
- [验收记录](docs/交付验收.md) 列出实测环境、合成样本、操作流程和局限。印刷标题测试结果不能代替实际资料的分类准确率。
- [产品定位](docs/竞品与定位.md)、[内核设计](docs/engine.md)、[识别方案](docs/recognition.md) 和 [场景走查](docs/scenarios.md) 是早期设计记录。

## 0.1.1 的调整

- 修复部分英文软件名和压缩包被误判为出行资料的问题。完整单词、中文短语和标题提供证据，含糊的单词要有其他线索支持。
- “建议成组”只会一起选择分组、来源和实际去向一致的可处理文件。点击后列表显示选中组，确认框明确给出来源、目标与数量。
- 自动识别会忽略文档编号等页眉。Windows ML 支持时，推理会限制单算子线程数并关闭线程空转。
- 当前版本与旧版共用用户设置。使用新版前先在托盘退出旧版，打开新版后重新进入存量预览即可。

## 开发环境

需要 Windows x64、WebView2、Rust stable MSVC、Visual Studio Build Tools 的 C++ x64 工具、Windows SDK、Node.js、npm 和 PowerShell 7。已将标准版的量化模型、Tiny OCR 模型、词表与参考向量保存在 src-tauri/models 中。常规构建无需下载 Python 模型。

```powershell
npm ci
. .\scripts\windows.ps1
npm run desktop
```

如果本机已有 MSVC，但 Windows SDK 不完整，可先运行 scripts/setup-sdk.ps1。它会校验并解压固定版本的微软 NuGet 包至工作区 .local/sdk。脚本只调整当前进程的构建路径。直接运行 npm run dev 仅能调试网页层，原生路径授权、识别和移动需要 Tauri 宿主。

## 验证和打包

```powershell
npm test
npm run test:desktop
npm run package:lite
npm run package:windows
```

npm test 包含 TypeScript、前端构建、Rust 格式检查、Clippy、默认版和 Lite 内核测试。窗口测试额外需要 Python 3.11+ 与 playwright 包，连接本地 WebView2 调试实例。调试构建只在测试进程显式设置隔离目录后启用测试路径，正式版不使用这些变量。隔离的窗口测试可以与正式版同时运行。

如果需要重新生成或验证附加资源，可使用以下入口。

| 入口 | 作用 |
| --- | --- |
| scripts/semantic.py | 从内置 BGE 权重和 references.tsv 生成参考向量。需要 numpy、onnxruntime。 |
| scripts/paddle.py | 校验官方模型，检测 IR 兼容性及结果一致性，重建 OCR 词表。需要 onnx、onnxruntime、numpy、PyYAML。 |
| scripts/model-pack.ps1 | 可选。下载并校验约 1.47 GB 的 CPU 推理库和 GLM 权重，编译独立进程，重建校验清单。清单变化后须重新编译主程序。 |
| scripts/notices.py | 在安装依赖后生成随程序分发的第三方许可清单。 |
| scripts/release.ps1 -IncludeVision | 构建标准版、安装包并复制已校验的增强包。使用 -Offline 可限制 Cargo 只读已缓存的依赖。 |
| scripts/verify.ps1 -Ui -Vision -ReleaseArtifacts | 全套回归，额外需要 .local/glm/assets 中的增强包、两个版本的发布文件和命令行 7-Zip。 |
| tests/record.py | 在隔离目录重放真实桌面操作，使用 ffmpeg 输出无声演示。加 --groups 可重放出行资料与压缩包的分组回归。 |
| scripts/archives.py | 用 Python 3.11+ 为两个版本生成免安装压缩包、源码快照和 SHA-256 清单。增强包单独保留。 |
| tests/bench_headings.py | 用临时排版的合成标题测试发布程序，记录耗时和进程工作集。需要 Pillow、psutil 和本机中文字体。 |

## 发行与校验

当前版本的[发行说明](docs/releases/0.1.1/README.md)和[校验清单](docs/releases/0.1.1/SHA256SUMS.txt)随源码保存。在 Windows 中用 `Get-FileHash -Algorithm SHA256 文件名` 核对下载文件。两处发行页使用同一套附件。

维护者先核对版本号、更新发行清单，运行 `node scripts/mirror-release.mjs check`。GitHub 发行版公开后，再向 CNB 推送同一版本标签。CNB 逐项比对标签中的 SHA-256，先发布四个 Windows 包与两段演示，再单独校验和上传可选视觉包。

## 实现索引

- src/Ring.tsx 和 src/Home.tsx 用 Canvas 绘制四圈程序化刻度。标题、计数、近期操作和资料分组来自后端快照。窗口隐藏或选择减少动态效果时降低绘制开销。
- src/Setup.tsx 管理前置授权、样例发现、草稿和试跑。src/Files.tsx 管理批量预览、组选择、检索、复核和撤销。
- src-tauri/src/engine.rs 协调基线、待核对、缓存与计划。watcher.rs 使用非递归 Windows 目录变更通知。
- guard.rs 和 archive.rs 负责父目录及文件身份核验、同卷句柄重命名、防覆盖与整目录保护。store.rs 用 SQLite 记录准备、归档、恢复和冲突状态。
- reader.rs 在独立进程解码图像、PDF 与办公文档。paddle.rs 定位与识别标题，semantic.rs 比较文本向量，vision.rs 按需校验并调用 scripts/vision.cpp 构建的可选 GLM-OCR 进程。
- 默认推断结果只能提出建议。授权样例限定来源、格式、主题、排除词、去向和改名许可。模型既不能生成任意绝对路径，也不能自行扩大移动权限。

## 贡献与许可

欢迎通过 [Issues](https://github.com/zep4yrs/sift/issues) 提交可复现的脱敏案例。涉及文件操作的修改请附临时目录测试，用例要同时核对目标与原件。

拾序自有代码采用 [GNU GPL 第 3 版](LICENSE)（仅此版本，GPL-3.0-only）。本项目不提供担保。第三方代码、权重和字库保留其各自许可，详见 [NOTICE](NOTICE.txt)、[模型说明](src-tauri/MODELS.md) 和 [第三方声明](src-tauri/THIRD-PARTY.txt)。发布修改版时请清楚标示修改和来源，避免与官方构建混淆。
