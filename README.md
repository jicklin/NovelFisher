# 浮页 · NovelFisher

Windows 本地 TXT 悬浮阅读器，使用 Rust、GPUI 和 Win32。支持 UTF-8、GBK / GB18030 和带 BOM 的 UTF-16 文本，不解析 EPUB 或 PDF。

## 使用

运行后，阅读窗不占用任务栏，在 Windows 右下角系统托盘寻找绿色书本图标（可能收在 `∧` 中）。左键单击切换阅读窗的显示和隐藏，右键可打开阅读设置或退出浮页。若系统无法创建托盘图标，阅读窗会保留任务栏入口。

首次打开时选择小说，调整字体、字号和颜色，点击「开始阅读」。右键正文可再次打开设置。拖动正文移动窗口，拖动边缘调整尺寸，滚轮翻页。聚焦阅读窗后也可用方向键、PageUp / PageDown 翻页，Alt+F4 退出。

选书后点击「目录」，可以跳到自动识别的章节。当前章节高亮显示，按 Esc 返回设置。支持「第十章」「第二回」「Chapter 2」等独立标题行。

悬浮到终端：开启「窗口置顶」，把「背景不透明度」点到最左端的 0%，选择「收为一行」，再把正文拖到终端空白处。文字不透明度可独立设为 10%–100%。阅读窗无可见边框，靠近四边或四角可缩放，按住正文或内部空白可移动。要操作被遮挡的区域，请先隐藏阅读窗。

| 默认全局快捷键 | 操作 |
| --- | --- |
| Ctrl+Alt+← | 上一页 |
| Ctrl+Alt+→ | 下一页 |
| Ctrl+Alt+H | 隐藏或恢复阅读窗 |
| Ctrl+Alt+O | 打开设置 |

点击快捷键按钮后按新组合，Esc 取消录制。如提示占用，请换用其他按键。设置、窗口位置和各本书的进度保存在 `%LOCALAPPDATA%\NovelFisher\settings.json`。

## 构建和验证

使用 Windows x64、Rust stable MSVC、Visual Studio C++ Build Tools 和 Windows SDK。在项目目录运行 `cargo run --locked`；发布构建使用 `cargo build --release --locked`。运行 `cargo test --locked` 执行单元测试，另可在 Windows 交互式桌面运行 `cargo test --locked window_smoke -- --ignored` 短暂创建测试窗口，使用独立的测试配置。
