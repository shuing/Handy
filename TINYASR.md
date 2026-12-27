# Handy + tinyasr（fork 改造说明）

这个 fork 给 Handy 加了一个 **tinyasr 引擎**：把 tinyasr 的 `.tzf` 模型放进 Handy 的模型目录，就能用 Handy 原有的热键、悬浮球、托盘和粘贴来听写中文。

## 用法

1. **准备模型文件**（两个都要，放在同一目录）：
   - `zh.tzf` —— 从 tinyasr 仓库的 `models/zh.tzf.gz` 解压（gunzip）
   - `silero_vad.onnx` —— 从 `models/silero_vad.onnx.gz` 解压
   - 下载：<https://github.com/dkaraush/tinyasr/tree/main/models>
2. **放到 Handy 的模型目录**：
   - Windows 普通安装：`%APPDATA%\com.pais.handy\models\`
   - 即 `C:\Users\<你的用户名>\AppData\Roaming\com.pais.handy\models\`
3. 重启 Handy → 设置里的模型列表会出现一个自定义模型（`zh.tzf` 显示为 **Zh**，描述是 `TinyASR model (local .tzf)`）。
4. 选中它，像平时一样按热键说话、松手出字（按住说话或点按切换都行；Handy 原有行为不变）。

## 行为说明

- 一次识别只用一种语言。`zh.tzf` 里有两个语言变体，默认用第一个 **zh-Hans**（简体）；要繁体可用 Handy 自带的「中文文字转换」设置。
- 模型走**批次识别**：说完松手后整段转写（不支持 transcribe-cpp 那种实时逐字预览），Handy 的悬浮球/托盘状态照常。
- tinyasr 用 CPU（int4 + SIMD），线程数取 `min(CPU 核数, 4)`。
- 录音时 Handy 的 VAD 过滤对 `.tzf` 模型会自动关掉——tinyasr 自己带 Silero VAD，需要保留真实停顿。
- 原来的 Whisper / Parakeet 等模型照常可用，互不影响；`.tzf` 只是一个额外的自定义模型类型。

## 改了什么

| 文件 | 改动 |
|---|---|
| `src-tauri/vendor/tinyasr/` | vendored tinyasr 引擎源码（Rust crate，不含 1.4 GB 模型文件） |
| `src-tauri/Cargo.toml` | 加 `tinyasr = { path = "vendor/tinyasr" }` |
| `src-tauri/src/engine_supervisor/tiny.rs` | 新增：tinyasr 适配（加载 `.tzf` + `silero_vad.onnx`，`Transcription` 批处理，产出 `transcript`） |
| `src-tauri/src/engine_supervisor/worker.rs` | worker 里按路径扩展名分流：`.tzf` → tinyasr，其他 → transcribe-cpp |
| `src-tauri/src/engine_supervisor/mod.rs` | 声明 `mod tiny;` |
| `src-tauri/src/managers/model.rs` | 模型发现增加 `.tzf`（自定义模型，`ModelSource::Local`） |
| `src-tauri/src/actions.rs` | `.tzf` 模型：关闭 Handy 的录音 VAD 过滤；不启动实时流/分块 live 路径（按 long_form 处理） |
| `src-tauri/tauri.conf.json` | fork 构建：去掉官方签名命令、关闭 updater 产物（才能无密钥在 GitHub Actions 上打包） |
| `.github/workflows/tinyasr-windows.yml` | 新增 Windows 构建 workflow：`workflow_dispatch` 或推送即打包 NSIS 安装包 |
| `.github/workflows/main-build.yml` / `release.yml` | 从 fork 中移除（它们依赖官方签名/发布密钥，会误触发） |

## 构建

推到 GitHub 后，在仓库 Actions 页运行 **Build Handy + tinyasr (Windows)**（或直接 push 自动触发）。完成后在该次运行页面下载 artifact `handy-tinyasr-windows-x64`，里面是 NSIS 安装包（未签名，SmartScreen 会拦一下，选「仍要运行」）。

- runner 自带 MSVC / CMake / WebView2，不需要本机装任何工具链。
- 公开仓库免费；私有仓库按 GitHub 免费额度（Windows runner 2× 计）消耗。
- 本地开发（可选）：`bun install` → `bun run tauri dev`；需要 Rust stable（≥1.85，tinyasr 用 edition 2024）、MSVC、CMake。

## 许可

- Handy：MIT。
- tinyasr（代码与模型）：GPL-3.0-or-later。两者合成后整体按 GPL-3.0-or-later 分发；对外发布必须开源。
