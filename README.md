<div align="center">
  <img src="assets/brand/wuthering-waves-logo.png" alt="鸣潮" height="72" />
  <h1>ww-launcher</h1>
  <h3>潮汐驾驶台 · 鸣潮 Linux 桌面启动器</h3>
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/Rust-orange.svg" alt="Rust 2024"></a>&nbsp;<img src="https://img.shields.io/badge/UI-GPUI-blue.svg" alt="GPUI">&nbsp;<img src="https://img.shields.io/badge/Platform-Linux-green.svg" alt="Linux">&nbsp;<img src="https://img.shields.io/badge/version-0.3.0-orange.svg" alt="Version 0.3.0">&nbsp;<img src="https://img.shields.io/badge/License-MPL--2.0-lightgrey.svg" alt="License MPL-2.0">
</div>

![预览](docs/screenshot.png)

## 简介

ww-launcher（潮汐驾驶台）是鸣潮的非官方 Linux 桌面启动器，当前版本 0.3.0。界面基于 GPUI / gpui-kit，运行时通过 stdio 调用 [ww-manager](https://github.com/timetetng/wutheringwaves-cli-manager) 提供的 NDJSON 协议服务，完成三服切换、运行环境安装、资源管理等工作。

本项目是非官方启动器，与库洛游戏无关；《鸣潮》及游戏素材版权归其权利人所有。

## 功能

- 服务器状态查看，启动日志，启动与停止游戏
- 运行环境（dwproton）检查与安装、启动参数
- 游戏资源下载与清晰度档位（流畅 / 高清 / 极致）、增量更新、校验与清理
- 抽卡记录链接查询，待下载检查点查看、恢复与丢弃
- 壁纸：官方壁纸包、自定义图片或目录、来源切换、定时轮换，按当前壁纸动态取色
- ww-manager 后端版本检查、更新、托管安装、配置读写与诊断
- 启动器配置查看、修改、批量更新与重置，路径查看，环境与工具诊断，自更新检查
- 命令行模式：覆盖 GUI 主要操作，面向 agent 与脚本提供 `--json`、非交互和可区分退出码
- Agent skill：`skills/ww-launcher/SKILL.md`，可安装到多种 Agent Skills 兼容客户端

## 安装

可以从 release 获取、通过 AUR 安装或从源码构建。

Arch Linux 用户可直接从 AUR 安装预构建包（自动安装桌面入口和图标，依赖 ww-manager）：

```bash
yay -S ww-launcher-bin
```

从源码构建前先安装 ww-manager（启动器默认在 `PATH` 里找 `ww`，也可以用环境变量 `WW_LAUNCHER_WW` 指定可执行文件）：

```bash
uv tool install ww-manager
```

然后构建并安装启动器：

```bash
git clone https://github.com/timetetng/ww-launcher.git
cd ww-launcher
cargo build --release
install -Dm755 target/release/ww-launcher ~/.local/bin/ww-launcher
```

## 命令行模式

`ww-launcher` 不带参数启动 GUI；带子命令时进入 CLI，不初始化窗口，无显示环境也能运行。CLI 与 GUI 共用业务逻辑，后端命令通过 `ww serve --stdio` 调用 ww-manager，覆盖状态、游戏启动与更新、抽卡记录与检查点、运行环境、资源、清理、切服、启动器配置、壁纸、后端管理与诊断、路径查看和自更新等操作。

```bash
ww-launcher status
ww-launcher game launch --tier hd
ww-launcher --json game gacha
ww-launcher --json config reset --yes --keep game_dir
ww-launcher --json backend doctor
ww-launcher --json paths
ww-launcher --json self-update --check
ww-launcher --help
```

默认输出人类可读文本；全局 `--json` 时 stdout 只输出单个 JSON，进度与日志以 JSON Lines 写入 stderr。退出码 `0` 为成功、`1` 为运行失败、`2` 为参数错误。除 `kurobbs login` 的网页登录流程需在浏览器操作并等待回调外全程非交互，破坏性操作需要 `--yes`；全局 `--game-dir PATH` 与 `--config PATH` 须写在子命令之前，分别覆盖本次游戏目录和启动器配置路径。长操作在前台可用 Ctrl-C 取消；壁纸 CLI 覆盖自定义路径或目录、来源切换与壁纸包管理，动画、模糊、调色等视觉效果只在 GUI 提供。

完整命令、参数与 JSON 字段见 [`skills/ww-launcher/SKILL.md`](skills/ww-launcher/SKILL.md)。

### Agent skill 安装

仓库遵循 [Agent Skills](https://agentskills.io) 目录规范。使用 `npx skills` 安装到各支持的客户端，或运行仓库自带脚本自动检测本机 agent：

```bash
npx skills add timetetng/ww-launcher --skill ww-launcher -g
./skills/install.sh
```

无需克隆仓库时可直接运行：

```bash
curl -fsSL https://raw.githubusercontent.com/timetetng/ww-launcher/main/skills/install.sh | bash
```

`skills/install.sh --help` 查看 `--agent`、`--dir`、`--project` 等选项。

Claude Code 也可以直接安装插件：

```bash
claude plugin marketplace add timetetng/ww-launcher
claude plugin install ww-launcher@ww-launcher
```

发版时需同步 `.claude-plugin/marketplace.json` 的 `version`。

## 构建

需要：

- Linux
- Cargo
- 系统命令：`fc-list`、`xdg-open`、`curl`、`tar`、`sha512sum`、`sha256sum`
- 选择自定义壁纸路径时调用 `python3` + PyGObject（GTK 3），不能用时也可以手输路径

```bash
cargo build --release
```

产物为 `target/release/ww-launcher`。

## 开发

```bash
cargo run            # 运行开发版本
cargo fmt --check
cargo check --locked --all-targets
cargo test --locked
```

默认运行 94 项测试，涵盖单元测试、CLI 解析与命令测试，以及 `tests/` 下运行真实二进制的集成测试；另有 1 项联网 GitHub 冒烟测试标记为 `#[ignore]`。集成测试使用临时目录隔离配置、检查点、壁纸目录和 HOME，不启动后端、不访问网络。提交前确保格式检查、编译与测试通过。

### 架构

入口按参数分流：`src/main.rs` 无参数时初始化 GPUI 窗口；带子命令时进入 CLI，不初始化窗口。CLI 与 GUI 共用同一套业务和数据模型。

- 界面层：`app/` 保存 `LauncherView` 状态、动作域与消息调度；`render.rs`、`home/`、`install.rs`、`settings/`、`clean.rs`、`modal/`、`onboarding/`、`about.rs` 负责页面与弹窗；`components.rs`、`icons.rs`、`theme.rs`、`motion.rs`、`bezier.rs` 提供组件、图标、配色和动效。
- 命令行层：`cli/` 负责参数解析（`args.rs`）、帮助（`help.rs`）、命令分发与实现（`commands/`）、人类可读 / `--json` 输出与退出码（`output.rs`、`types.rs`）以及解析与命令测试（`tests.rs`）。配置、壁纸、路径和待下载检查点命令直接读写本地文件；依赖 ww-manager 的命令通过 `backend/` 调用其 stdio 协议；`doctor` 与 `self-update` 还会检查本机环境、工具和 GitHub Release。
- 共享业务层：`ops.rs` 放 CLI 与 GUI 共用的操作决策；`runtime/` 负责运行环境、游戏启动与日志；`wallpaper.rs`、`wallpaper_keys.rs` 负责壁纸包与自定义壁纸；`managed.rs` 负责受管 ww-manager 的安装与更新；`transfer.rs` 负责下载检查点与更新计划；`release.rs` 检查启动器新版本。
- 数据层：`model/` 定义 `AppSettings`、协议数据结构、配置校验与持久化；`paths.rs`、`config_parse.rs` 处理路径与配置格式。设置默认位于 `~/.config/ww-launcher/settings.json`，可由 `WW_LAUNCHER_CONFIG` 或全局 `--config PATH` 覆盖；下载检查点位于设置文件同目录的 `download-checkpoint.json`。
- 纯逻辑与工具：`format.rs`、`progress.rs`、`logging.rs`、`onboarding_state.rs` 抽出与 GPUI 无关的格式化、进度、日志和向导逻辑，便于单元测试。

### 目录结构

| 路径 | 职责 |
| --- | --- |
| `src/main.rs` / `src/lib.rs` | 入口：无参数启动窗口，带子命令进入 CLI；库导出 `backend`、`managed` |
| `src/cli/` | CLI：手写参数解析（`args.rs`）、帮助（`help.rs`）、输出与退出码（`output.rs`）、共享类型与辅助（`types.rs`、`support.rs`）、按命令拆分的 `commands/` 与测试（`tests.rs`） |
| `src/ops.rs` | CLI 与 GUI 共用的业务操作与壁纸 key 决策 |
| `src/app/` | 状态类型、动作域（wallpaper/update/game/settings）、确认流程、消息与后台任务 |
| `src/render.rs` / `src/home/` / `src/install.rs` / `src/clean.rs` | 主页面、首页状态/进度/活动、安装页与清理页渲染 |
| `src/settings/` / `src/modal/` / `src/onboarding/` / `src/onboarding_state.rs` | 设置页（外观/运行环境/维护）、按功能拆分的弹窗、首次启动引导与纯状态逻辑 |
| `src/about.rs` | 关于页与启动器更新检查 |
| `src/fonts.rs` / `src/ui_assets.rs` | 随仓字体加载与文本系统注册；战绩图标缓存命名、收集、manifest 增量更新与异步下载 |
| `src/kurobbs/` | 库街区登录、每日/深塔/海墟/矩阵/角色快照抓取（`sync.rs`）、战绩模型、解析、角色链数与限定五星金数派生（`derive.rs`）、面板评分 |
| `src/backend/` | 与 ww-manager 的协议通信客户端与事件解析（`protocol.rs`） |
| `src/managed.rs` | 受管 ww-manager / uv 的安装与更新 |
| `src/runtime/` | 运行环境、Proton/前缀/进程与游戏启动、日志路径 |
| `src/wallpaper.rs` / `src/wallpaper_keys.rs` | 壁纸包、自定义壁纸与轮换；可用壁纸 key 池 |
| `src/transfer.rs` | 下载检查点与更新计划读取 |
| `src/model/` | 设置与协议数据结构、配置校验与持久化 |
| `src/theme.rs` / `src/motion.rs` / `src/bezier.rs` | 配色与调色板提取、页面切换与贝塞尔动效 |
| `src/components.rs` / `src/icons.rs` | 基础组件与内嵌 SVG 图标 |
| `src/format.rs` / `src/progress.rs` / `src/logging.rs` / `src/config_parse.rs` / `src/paths.rs` / `src/release.rs` | 无 GPUI 依赖的格式化、进度、日志、配置解析、路径与版本检查工具 |
| `tests/` | 真实二进制 CLI 集成测试（`tests/common/mod.rs` 提供隔离环境） |
| `skills/ww-launcher/` | Agent skill（SKILL.md） |
| `skills/install.sh` | Agent skill 安装脚本 |
| `.claude-plugin/marketplace.json` | Claude Code 插件市场清单 |

### 战绩图标缓存

统计页图标缓存在 `~/.local/share/ww-launcher/cache/icons/`（遵循 `XDG_DATA_HOME`，所有账号共用）。目录下的 `manifest.json` 记录每个图标文件（`role_<id>.png`、`weapon_<id>.png`、`buff_<id>.png`、`floor_<id>.png` 及每日组件/活动图文件名）对应的源 URL、大小、抓取时间与失败记录。每次按当前账号最新快照收集所需图标，只下载缺失、URL 变化、文件大小不符、超过 30 天或失败退避满 24 小时的条目；下载先写 `.part` 再原子替换。`ww-launcher kurobbs sync` 会顺带更新图标，`ww-launcher kurobbs icons [--all] [--prune]` 可单独预热、全量校验或清理过期清单条目及其缓存文件；`--all` 优先从 xwuid 镜像的 `resource/map/id2name.json` 枚举角色与武器图标，镜像不可用时退回本地可枚举来源，清理不会删除清单外文件。

UI 接线：统计页调用 `ui_assets::ensure_icons_for_ui(requests, tx)`；设置页与首次引导调用 `ui_assets::ensure_all_icons_for_ui(tx)`（或自行线程调用 `ensure_all_icons_with_progress`）。下载进度以 `UiMessage::IconsProgress { done, total }` 回传，`total == 0` 表示正在整理清单，可显示不定进度；并发下载（最多 8 个）逐个回报，结束时发送 `UiMessage::IconsSynced(outcome)`。

### 更新检查

关于页的「检查更新」与 CLI `self-update [--check]` 请求
`https://github.com/timetetng/ww-launcher/releases/latest`，
跟随重定向从地址解析 Release tag，与编译时版本（`Cargo.toml`）比较，不自动下载或安装。

## 已知说明

- 启动器只通过协议调用 ww-manager，游戏与运行环境相关的实际行为以 ww-manager 为准。
- 配置与 `download-checkpoint.json` 默认位于 `~/.config/ww-launcher/`；`--config PATH` 或 `WW_LAUNCHER_CONFIG` 改变配置路径时，检查点随配置目录变化。
- 自定义壁纸目录只读取第一层受支持的图片；GUI 选择自定义路径依赖 `python3` + PyGObject（GTK 3），无法使用时也可以手输路径。
- 更新检查与 `self-update --check` 需要访问 GitHub；`tests/` 集成测试不启动后端也不访问网络。

## 许可证

本项目以 **MPL-2.0** 协议开源，见 [LICENSE](LICENSE)。许可证按依赖中取并集确定：依赖里 `option-ext` 为 MPL-2.0，其余多为 MIT / Apache-2.0；`ww-manager` 为 MIT。

## 致谢

- [GPUI](https://github.com/zed-industries/zed) / [gpui-kit](https://github.com/longbridge/gpui-kit) / [gpui-component](https://github.com/longbridge/gpui-component)
- [ww-manager](https://github.com/timetetng/wutheringwaves-cli-manager)
