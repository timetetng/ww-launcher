<div align="center">
  <img src="assets/brand/wuthering-waves-logo.png" alt="鸣潮" height="72" />
  <h1>ww-launcher</h1>
  <h3>潮汐驾驶台 · 鸣潮 Linux 桌面启动器</h3>
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/Rust-2024-orange.svg" alt="Rust 2024"></a>&nbsp;<img src="https://img.shields.io/badge/UI-GPUI-blue.svg" alt="GPUI">&nbsp;<img src="https://img.shields.io/badge/Platform-Linux-green.svg" alt="Linux">&nbsp;<img src="https://img.shields.io/badge/License-MPL--2.0-lightgrey.svg" alt="License MPL-2.0">
</div>

![预览](docs/screenshot.png)

## 简介

ww-launcher（潮汐驾驶台）是本人使用[溜溜梅](https://cubk.cn/articles/stop-rewriting-minecraft-stuff-with-llm) **0人工**搓的鸣潮 Linux 桌面启动器。界面基于 GPUI / gpui-kit，运行时通过 stdio 调用 [ww-manager](https://github.com/timetetng/wutheringwaves-cli-manager) 提供的 NDJSON 协议服务，完成三服切换、运行环境安装、资源管理等工作。

本项目是非官方启动器，与库洛游戏无关；《鸣潮》及游戏素材版权归其权利人所有。

## 功能

- 服务器状态查看，启动日志，启动游戏
- 运行环境（dwproton）检查与安装、启动参数
- 游戏资源下载与清晰度档位（流畅 / 高清 / 极致）、增量更新、校验与清理等 ww-manager 已经实现的功能
- 壁纸：官方壁纸包、自定义图片、定时轮换，按当前壁纸动态取色
- ww-manager 后端更新与配置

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
cargo check --all-targets
cargo test
```

提交前确保 `cargo check` 无 warning、`cargo test` 通过。

### 目录结构

| 路径 | 职责 |
| --- | --- |
| `src/main.rs` | 入口与窗口参数 |
| `src/app.rs` | 状态、UiMessage 通道与交互 |
| `src/render.rs` | 页面 / 顶栏 / 侧边栏渲染 |
| `src/settings.rs` | 设置页 |
| `src/about.rs` | 关于页与启动器更新检查 |
| `src/backend.rs` | 与 ww-manager 的协议通信 |
| `src/runtime.rs` | 运行环境安装与游戏启动 |
| `src/wallpaper.rs` | 壁纸包、自定义壁纸与轮换 |
| `src/model.rs` | 设置与协议数据结构 |
| `src/theme.rs` | 配色与调色板提取 |
| `src/motion.rs` | 页面切换与贝塞尔动效 |
| `src/components.rs` / `src/icons.rs` | 基础组件与内嵌 SVG 图标 |

### 更新检查

关于页的「检查更新」会请求 GitHub API
`https://api.github.com/repos/timetetng/ww-launcher/releases/latest`，
读取 `tag_name` 与 `Cargo.toml` 中的版本比较。

## 协议

本项目以 **MPL-2.0** 协议开源，见 [LICENSE](LICENSE)。许可证按依赖中选择约束最严格的一项确定：依赖里 `option-ext` 为 MPL-2.0，其余多为 MIT / Apache-2.0；`ww-manager` 为 MIT。

## 相关项目
- 仓库：[timetetng/ww-launcher](https://github.com/timetetng/ww-launcher)

## 致谢

- [GPUI](https://github.com/zed-industries/zed) / [gpui-kit](https://github.com/longbridge/gpui-kit) / [gpui-component](https://github.com/longbridge/gpui-component)
- [ww-manager](https://github.com/timetetng/wutheringwaves-cli-manager)
