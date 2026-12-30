# 拾序 · Sift

**让刚下载的文件有个好名字，也有个找得到的位置。**

拾序是一款 Windows 本地文件整理工具。先确认要观察的位置和文件去向，再给它几个样例。遇到 `004.pdf` 这样的名字，它可以在本机识别标题，把文件改成 `年度报告.pdf`，和前几年的年度报告放在一起。用旧名也能搜到归档记录。

[下载 Windows 版](https://github.com/zep4yrs/sift/releases/latest) · [CNB 国内下载](https://cnb.cool/feng-qiao/sift/-/releases) · [产品演示](https://work.feng-qiao.top/zh/works/sift) · [使用手册](docs/使用说明.md) · [English](README.en.md)

![在圆环上预览课程素材组的文件数、大小、格式、最近一份文件和位置](docs/screens/56-orbit-inspect.png)

## 从一堆下载到一组资料

- **先看圆环。** 切换到「资料分组」，停在彩色刻度上预览文件数、大小、格式和最近去向。点刻度进入清单。文件多时可以直接搜组名、路径或组里的文件。
- **让电脑慢慢读。** 开启本机识别后，旧文件可在后台逐份读取。圆环显示进度，随时暂停。年报会区分公司、年份、摘要和修订版。音乐标签和照片拍摄时间由你单独授权。
- **让下一份有去处。** 开启历史学习后，同一来源、项目、格式的两份手动归档可以给下一份提供建议。你可以忘记这条习惯，撤销的记录也不再参与。
- **想不起来名字时按 Ctrl+K。** 试试“上周从桌面归档到文档的 PDF”或“今天的线性代数试卷，不要答案”。还可按大小、组名、旧名和已索引的封面主色查找。

![用时间、科目和排除词从本机整理记录找回三份试卷](docs/screens/45-search.png)

## 第一次使用

1. 从发行页下载标准版安装程序，或把 portable 压缩包解压到一个独立文件夹后打开 Sift.exe。适用于 Windows x64，需要 WebView2。当前构建未签名，下载后可以对照 SHA256SUMS.txt 检查文件。
2. 先点「用样本体验」，再点「模拟下载 D 卷」。体验区与个人目录分开。观察自动改名和归档，再到「整理历史」用旧名搜索，试一次撤销。
3. 打开「开始设置」，确认来源、去向、自动程度、内容读取和可沿用的样例。只读试跑后才会启用。原有文件保留在原位，等你在「存量预览」里确认。

| 版本 | 适合谁 | 本地识别 |
| --- | --- | --- |
| 标准版 | 经常整理扫描件、文档和截图 | Windows OCR 与 PP-OCRv6 Tiny 交叉核对，BGE 中文模型辅助判断主题 |
| Lite | 主要按文件名和类型整理 | 使用系统 OCR 与轻量规则，识别中文需要对应的系统语言包 |
| GLM-OCR 增强包 | 偶尔需要再读一次模糊标题 | 在设置或文件详情里下载并安装。支持离线导入，点击复核时才加载，结果需要确认 |

### 在拾序里安装 GLM-OCR

从「设置 → 自动整理 → GLM-OCR 标题复核」点「下载并安装」。也可以打开一份可读取的 PDF 或图片，直接点「安装 GLM-OCR」。默认优先使用 CNB，失败后尝试 GitHub，可以手选来源、暂停和续传。下载约 1.38 GB，安装时建议预留 3 GB。安装器核对整个 ZIP 的 SHA-256 和 22 个运行文件的 BLAKE3，再启用本机 CPU 推理。

已经下载过增强包，可以直接导入 1.0.0 或 0.1.1 的官方 ZIP，或选已有的 Sift-GLM-OCR 目录。安装窗口提供[官方源码](https://github.com/zai-org/GLM-OCR)、[原始模型](https://huggingface.co/zai-org/GLM-OCR)、[Q8 权重](https://huggingface.co/ggml-org/GLM-OCR-GGUF/tree/65a42de1148dbed2297e922b5dbc7d9b70c36578)和[拾序推理程序](scripts/vision.cpp)的入口。[查看应用内安装窗口](docs/screens/58-model-installer.png)

## 会动哪些文件

- **新下载**　只有在下载完成、文件稳定、等待期结束且满足授权条件时才自动归档。直接复制、判断冲突或来源不确定的文件会等待核对。
- **一组资料**　同一项目的文档、图片和视频可以一起归组。预览会显示匹配依据、文件列表和实际目标。确认过的样例只在指定来源、主题和格式下生效。
- **整份工程**　仅观察来源目录的第一层。陌生文件夹默认保持原位。普通文件夹需先允许预检，再单独确认整夹移动。工程目录、配套资源和链接受保护。
- **真实移动**　同盘归档后可以在资源管理器中找到文件。跨盘只预览，不覆盖同名文件。撤销前会重新检查原名和文件身份。回收站入口只打开系统窗口。

[查看压缩包确认清单](docs/screens/28-archives.png) · [查看出行分组](docs/screens/29-travel.png) · [查看增强复核](docs/screens/22-vision-result.png)

## 隐私与实测范围

应用不上传文件内容，不自动下载模型。只有主动下载增强包时，安装器才会请求所选发行源及其下载节点。点击源码链接会打开外部浏览器。可以关闭内容识别。文件名、目标位置、样例和操作记录保存在本机。请勿在公开反馈中附上原件、私人路径或数据库。

- [本机模型](src-tauri/MODELS.md) 介绍模型来源、处理范围与许可。
- [验收记录](docs/交付验收.md) 列出实测环境、合成样本、操作流程和局限。印刷标题测试结果不能代替实际资料的分类准确率。
- [产品定位](docs/竞品与定位.md)、[内核设计](docs/engine.md)、[识别方案](docs/recognition.md) 和 [场景走查](docs/scenarios.md) 是早期设计记录。

## 从 0.1.1 升级

先从托盘退出旧版，再打开 1.0.0。标准版和 Lite 使用同一份设置和历史。已有的保留项、设置草稿与撤销记录继续有效。新增的历史学习、打开预览时自动识别、媒体标签与本机标题索引不会自行开启。

- [后台识别进度](docs/screens/42-index-ring.png) · [个人归档习惯](docs/screens/54-habits.png) · [在 160 组资料中查找](docs/screens/50-all-groups.png) · [只读核对同内容副本](docs/screens/48-twins.png)
- 一组文件有相同来源和实际接收位置时，才可以一起确认。已有目录单独核对，批量移动和撤销随时可以在当前文件完成后停止。
- 工程、疑似解压的文件、字幕、照片配套文件和分卷受到保护。中断时如两处文件身份不明，保留两端并暂停，可在「整理历史 → 需复核」重新核对。
- 选用标题索引时，路径、标题和封面主色等信息会保存在本机，可单独清除。文件名和去向仍会保留在操作历史里。更多变化见[更新记录](CHANGELOG.md)。

## 开发环境

需要 Windows x64、WebView2、Rust stable MSVC、Visual Studio Build Tools 的 C++ x64 工具、Windows SDK、Node.js 24、npm 和 PowerShell 7。已将标准版的量化模型、Tiny OCR 模型、词表与参考向量保存在 src-tauri/models 中。常规构建无需下载 Python 模型。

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

npm test 包含本机搜索与分组用例、TypeScript、前端构建、Rust 格式检查、Clippy、默认版和 Lite 内核测试。窗口测试额外需要 Python 3.11+ 与 playwright 包，连接本地 WebView2 调试实例。调试构建只在测试进程显式设置隔离目录后启用测试路径，正式版不使用这些变量。隔离的窗口测试可以与正式版同时运行。

完整的离线安装验收可运行 `pwsh -File scripts/verify.ps1 -Offline -Install`。将环境变量 `SIFT_MODEL_ZIP` 指向已下载的正式增强包。测试从文件详情进入，先停止再安装，重开窗口后核验模型，最后用真实模型复核一份测试扫描件。

如果需要重新生成或验证附加资源，可使用以下入口。

| 入口 | 作用 |
| --- | --- |
| scripts/semantic.py | 从内置 BGE 权重和 references.tsv 生成参考向量。需要 numpy、onnxruntime。 |
| scripts/paddle.py | 校验官方模型，检测 IR 兼容性及结果一致性，重建 OCR 词表。需要 onnx、onnxruntime、numpy、PyYAML。 |
| scripts/model-pack.ps1 | 可选。下载并校验约 1.47 GB 的 CPU 推理库和 GLM 权重，编译独立进程，重建校验清单。清单变化后须重新编译主程序。 |
| scripts/notices.py | 在安装依赖后生成随程序分发的第三方许可清单。 |
| scripts/release.ps1 -IncludeVision | 构建标准版、安装包并复制已校验的增强包。使用 -Offline 可限制 Cargo 只读已缓存的依赖。 |
| scripts/verify.ps1 -Ui -Vision -ReleaseArtifacts | 桌面、增强识别与成品回归。额外需要 .local/glm/assets 中的增强包、两个版本的发布文件和命令行 7-Zip。 |
| scripts/verify.ps1 -Upgrade -Scale | 从本地 Git 历史构建原版 0.1.1 内核并生成临时旧档案，验证迁移、隐私开关、冲突复核与撤销。另用优化构建预览、移动并恢复 5,000 个临时文件。需要完整 Git 历史、对应 Cargo 缓存与窗口测试环境。 |
| tests/record.py | 在隔离目录重放真实桌面操作，使用 ffmpeg 输出无声演示。加 --groups 可重放出行资料与压缩包的分组回归。 |
| scripts/archives.py | 用 Python 3.11+ 为两个版本生成免安装压缩包、源码快照和 SHA-256 清单。增强包单独保留。 |
| scripts/stage-release.py | 准备安装包与便携文件，校验录屏、增强包与许可，准备两站共用的八份附件并写入校验清单。需要先构建两版、准备可选包、运行两段录屏和编写发行说明。只处理本地文件。 |
| tests/bench_headings.py | 用临时排版的合成标题测试发布程序，记录耗时和进程工作集。需要 Pillow、psutil 和本机中文字体。 |

## 发行与校验

当前版本的[发行说明](docs/releases/1.0.0/README.md)和[校验清单](docs/releases/1.0.0/SHA256SUMS.txt)随源码保存。在 Windows 中用 `Get-FileHash -Algorithm SHA256 文件名` 核对下载文件。两处发行页使用同一套附件。

维护者先核对版本号、更新发行清单，运行 `node scripts/mirror-release.mjs check`。GitHub 发行版公开后，再向 CNB 推送同一版本标签。CNB 逐项比对标签中的 SHA-256，先发布四个 Windows 包与两段演示，再单独校验和上传可选视觉包。

## 实现索引

- src/Ring.tsx 和 src/Home.tsx 用 Canvas 绘制四圈程序化刻度。标题、计数、近期操作和资料分组来自后端快照。窗口隐藏或选择减少动态效果时降低绘制开销。
- src/Setup.tsx 管理前置授权、样例发现、草稿和试跑。src/Files.tsx 管理批量预览、组选择、检索、复核和撤销。
- src-tauri/src/engine.rs 协调基线、待核对、缓存与计划。watcher.rs 使用非递归 Windows 目录变更通知。
- guard.rs 和 archive.rs 负责父目录及文件身份核验、同卷句柄重命名、防覆盖与整目录保护。store.rs 用 SQLite 记录准备、归档、恢复和冲突状态。
- model_install.rs 负责按需下载、断点续传、校验和安装。发布前先生成模型 ZIP，再固定其大小与 SHA-256 并构建桌面版。复用已核对的 ZIP，重新压缩可能改变摘要。发布脚本会检查附件与程序内摘要一致。
- reader.rs 在独立进程解码图像、PDF 与办公文档。paddle.rs 定位与识别标题，semantic.rs 比较文本向量，vision.rs 按需校验并调用 scripts/vision.cpp 构建的可选 GLM-OCR 进程。
- 默认推断结果只能提出建议。授权样例限定来源、格式、主题、排除词、去向和改名许可。模型既不能生成任意绝对路径，也不能自行扩大移动权限。

## 贡献与许可

欢迎通过 [Issues](https://github.com/zep4yrs/sift/issues) 提交可复现的脱敏案例。涉及文件操作的修改请附临时目录测试，用例要同时核对目标与原件。

拾序自有代码采用 [GNU GPL 第 3 版](LICENSE)（仅此版本，GPL-3.0-only）。本项目不提供担保。第三方代码、权重和字库保留其各自许可，详见 [NOTICE](NOTICE.txt)、[模型说明](src-tauri/MODELS.md) 和 [第三方声明](src-tauri/THIRD-PARTY.txt)。发布修改版时请清楚标示修改和来源，避免与官方构建混淆。
