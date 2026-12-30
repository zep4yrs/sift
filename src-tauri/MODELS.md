# 拾序 · Sift 本机识别说明

标准版把三个 ONNX 模型和词表放进主程序，合计约 30.4 MB。应用通过 Windows ML 在 CPU 上运行，不需要 Python、独立推理服务、账号或生成式 AI 接口。首次设置中可以关闭内容读取。关闭后，应用只按目录、文件名和类型运行。启用“规则自动”也不会执行语义模型或 OCR。

## 默认识别

- [PaddlePaddle PP-OCRv6 Tiny 文字检测](https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx/tree/2ba1506c0380b8f0b03dd142459aac66d4421f6c) 和 [文字识别](https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_rec_onnx/tree/2612ab37152ae0a677521bae4e1e3d4fb4cf7c30) 合计约 6.24 MB，采用 Apache 2.0。拾序只调整了检测文件的 ONNX IR 标记，从 10 调整到 9，计算图、算子版本和权重不变。识别词表从官方配置中提取。变更和输出等价性检查在 scripts/paddle.py 中。
- Windows OCR 是第二个独立读者。标准版会交叉核对打印标题。缺少语言包、出现分歧或置信度不足时，识别结果仅供核对。没有文字时不虚构地点、人物或场景。
- [BAAI BGE-small-zh-v1.5](https://huggingface.co/BAAI/bge-small-zh-v1.5) 使用 [Xenova Q8 ONNX 转换版](https://huggingface.co/Xenova/bge-small-zh-v1.5/tree/75c43b069aac4d136ba6bc1122f995fedcfd2781)，约 24.01 MB，采用 MIT 许可。用于短中文标题分类和与用户确认过的样例比较。内置示例涵盖课程、票据、求职、会议、合同、竞赛、出行、项目、身份和阅读资料。语义相似只会产生建议。默认在闲置约一分钟后释放模型会话。
- 常规标题识别每个文件限 24 MiB，纯文本仅读取前 32 KiB。PDF 最多检查前三页，读到可用文字就停止。图片先检查像素数，再缩小到最长边约 2050 像素。建议人工核对手写、倾斜、多栏、图表和字号过小的内容。

## 批量识别和本机索引

存量识别队列一次处理一个文件。开始识别和写回结果前分别核对来源、文件身份、大小及修改时间。可以在圆环查看进度，暂停、停止或稍后补读。不会通过扫描触发大型视觉模型。压缩包、安装程序、疑似解压文件、保留项、同名配套文件和未知目录跳过内容识别。

对于带结构的文件，优先读取可用的标题、首张表的有效单元格、演示文稿首页或 EPUB 书名。另行授权后，MP3、FLAC 和 JPEG 可以读取开头最多 512 KiB 的音乐标签或原始拍摄日期，不读取定位信息作为分类依据。封面主色来自缩小后的图像，只用于查找。

允许保留本机标题索引后，拾序会在当前用户的 SQLite 数据库中保存有效标题、文件身份和主色等索引信息。设置中可以单独清除索引。历史学习只参考仍有效的手动归档，按项目、来源与格式统计。它不训练模型，不会增加自动归档权限。

## 可选 GLM-OCR 标题复核

[GLM-OCR 模型](https://huggingface.co/zai-org/GLM-OCR) 的模型卡标明 MIT 许可。拾序使用 [ggml-org 的 Q8_0 转换版](https://huggingface.co/ggml-org/GLM-OCR-GGUF/tree/65a42de1148dbed2297e922b5dbc7d9b70c36578) 和 [llama.cpp b13793](https://github.com/ggml-org/llama.cpp/releases/tag/b13793) 的 Windows x64 CPU 库。模型和投影器合计约 1.43 GB。完整可选包约 1.47 GB。另附 llama.cpp 与 LLVM OpenMP 的许可。

在“设置 → 自动整理 → GLM-OCR 标题复核”中选择完整的 Sift-GLM-OCR 目录。免安装版也会查找程序旁边的同名目录。文件详情中点击“GLM-OCR 复核”才加载。应用核验本版本的包文件清单，生成受限制的页面上部 RGB 数据，经管道交给独立的四线程进程。只读首张图片或 PDF 首页上部，不生成页图文件，不启动服务。复核结果须由你确认，无法授权自动移动。

## 记录和许可

应用记录原路径、目标路径、操作时间、文件身份、归档依据和撤销状态。经允许时，部分文件还会保存内容校验摘要。识别片段会短暂存在内存中。文件名、分组和设置中的样例本身可能包含个人信息。请妥善保管本机配置目录。

完整第三方许可见随附的 THIRD-PARTY.txt，程序内可从“设置 → 偏好”打开。Lite 版保留 Windows OCR、标题提取和文件名匹配，不含两种 Tiny 视觉模型和 BGE 模型。
