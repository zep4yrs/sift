# 参与拾序开发

拾序会在磁盘上移动文件。请用临时目录、合成样本和隔离档案复现问题。反馈中不要附上私人路径、原件、档案数据库、凭据或模型缓存。

## 写代码之前

1. 先说明一个可重放的场景。写清初始授权、用户操作、应看到的文字、原件最终位置，以及出错后怎样恢复。已有 Issue 就直接关联。小修复不需要另开讨论。
2. 查[工程约束与合并标准](docs/工程约束.md)。改界面时先查[视觉验收](docs/视觉语言规范.md)，下载仓库后可双击打开[正反例](docs/视觉语言规范.html#acceptance)。改 1.1 功能时，按[开发计划第 5 节](docs/development-1.1.md)选取相关场景。
3. 先拿旧实现跑一遍。修问题要保留能在旧实现上失败、修复后通过的用例。新功能要说明它和已有状态同时出现时，哪一项先显示、哪一项仍能找回。

改界面时，先在原窗口里找到用户要点的控件。去掉新增的副标题、标签和说明，看看用户还能否判断要做什么、文件会怎样。只补回影响决定的内容。比如首次使用时框出「开始设置」，点它就进入设置。关掉提示仍能完成设置。新下载开始等待时，教学让位给文件名、当前位置和等待原因。可直接对照[四步实机示例](docs/视觉语言规范.html#acceptance)。

## 只跑与改动有关的检查

Windows 环境与完整命令见[开发与发布](docs/开发与发布.md)。首次构建先执行 `npm ci`，在当前 PowerShell 会话加载 `. .\scripts\windows.ps1`。

| 改动范围 | 提交前的证据 |
| --- | --- |
| 仅文档、示例、模板 | 检查链接与 `git diff --check`，打开改过的页面或实跑改过的命令。无需桌面全套或模型基准 |
| 应用代码 | `npm test`，加上受影响的正常、失败和恢复用例。功能涉及标准版与 Lite 差异时分别验证 |
| 任意界面、文案、动效、窗口或交互 | `npm run test:frontend`（已包含在 `npm test` 中）。为新增或改变的状态补充可执行场景，检查本次完整窗口及点击去向 |
| 首页与共用样式 | 跑[首页布局检查](tests/home_layout.py)，附问题前后完整窗口、关键状态及最小窗口。人工核对文案、层级、焦点和动效 |
| 桌面流程与跨模块变更 | `npm run test:desktop`，外加本次路径尚未覆盖的场景。改持久化时补旧档案升级和重启验证 |
| 文件操作、识别或性能 | 记录逐项来源、目标、摘要、读写与调用计数中相关的部分。批处理给两档规模对照和中断恢复结果 |

### 界面验收

首次运行先安装 Python 3.11+ 和浏览器。以下命令在仓库根目录执行。

```powershell
python -m pip install playwright==1.65.2
python -m playwright install --only-shell chromium
npm run test:frontend
```

检查会重新构建应用，在三个窗口中操作真实前端。测试桥只提供合成数据，不能证明磁盘操作正确。打开 `.test-output/frontend-ui/index.html` 对照三个尺寸，点击缩略图看原图，测量记录在同目录的 `report.json`。失败时按场景名复现，修复后跑完整命令。

增加状态时把样本写进 [ui_fixture.js](tests/ui_fixture.js)，在 [frontend_ui.py](tests/frontend_ui.py) 登记入口、交互和预期截图。在 [ui_report.py](tests/ui_report.py) 标明中文场景名，通用测量放在 [ui_checks.js](tests/ui_checks.js)。不要只加一张手工截图。

首页快速复测还要使用当前源码构建的调试程序。运行完整桌面套件另装 `python -m pip install Pillow psutil pymupdf`。

```powershell
npm run build
cargo build --locked --features custom-protocol --manifest-path src-tauri/Cargo.toml
python tests/home_layout.py
```

每一步成功后再继续。结果在 `.test-output/home-layout/`。测试连接本地 WebView2，在临时档案内生成文件。它会启动 `src-tauri/target/debug/sift.exe`，不读取其它目标目录的构建。核对 Lite 时在上面的构建命令加 `--no-default-features`，另存上一轮的截图和 JSON，构建后再跑同一用例。切回标准版时重新构建。

`npm test` 覆盖前端与两版内核。`npm run test:desktop` 另建标准版调试程序并跑窗口操作。没有在对应程序中运行过的场景请标为「未验证」。WebView 模拟缩放和 Windows 系统缩放要分开记录。

[GitHub](.github/workflows/windows.yml) 和 [CNB](.cnb.yml) 对面向 main 的 PR 及其更新执行界面检查。GitHub 的 `frontend-ui` 和 `home-layout` 保留截图、测量结果 7 天。下载并解压对应检查的附件，打开 `index.html`。只看当次运行中与改动有关的场景。`verify` 另验 Windows 前端及两版内核。CNB 运行 Linux 前端验收，涉及首页时另附本次 Windows 实机的测量结果和关键截图。缺失、失败、取消、跳过或过期的结果都不放行。

## 发起和复审 PR

- GitHub 与 CNB 共用[提交模板](PULL_REQUEST_TEMPLATE.md)。页面未自动带出时，复制适用的小节即可。用平台名和链接区分同号的 Issue 或 PR。
- 一个 PR 说明一个用户目标。依赖其他分支的改动，请列出依赖、分别测试的提交和最终组合的提交。复审以最新提交为准，说明哪些旧结果仍然适用。
- 审查意见写明复现步骤、实际结果、预期结果和需要补的证据。回复具体贡献者时，用平台的提及功能选中对方。已修复、已验证、已合并分开说明。
- 合并前按[工程约束第一节](docs/工程约束.md)给出「需要返修」「等待验证」或「可以合并」。没有运行的测试、已知问题和未覆盖范围要明说。
