---
name: ww-launcher
description: 通过 ww-launcher CLI 管理鸣潮 Linux 启动器与 ww-manager 后端。用户要求查看游戏/运行环境状态、启动或停止游戏、查看启动日志、下载/校验/增量更新游戏、安装运行环境、管理画质资源、清理缓存或文件、切换服务器、修改启动器配置或壁纸、检查或更新 ww-manager 时使用。适合 agent/脚本无显示环境调用，不要用 GUI 或自己拼 ww-manager NDJSON 请求。
license: MPL-2.0
---

# ww-launcher CLI

`ww-launcher` 是鸣潮 Linux 桌面启动器。无参数启动 GPUI 界面；带任意子命令时走 CLI，不初始化窗口，无 `DISPLAY`/`WAYLAND_DISPLAY` 也能运行。CLI 通过 `ww serve --stdio` 调用 ww-manager，长操作会阻塞到完成。

若 `ww-launcher` 不在 PATH，尝试 `~/.local/bin/ww-launcher` 或仓库里的 `target/release/ww-launcher`；还未构建时在仓库执行 `cargo build --release && install -Dm755 target/release/ww-launcher ~/.local/bin/ww-launcher`。后端 `ww` 不存在时用 `uv tool install ww-manager` 安装。

## 调用约定

- 面向 agent 一律加 `--json`。stdout 只输出一个 JSON：成功为 `{"ok":true,"command":"...","data":...}`，失败为 `{"ok":false,"command":"...","error":"...","kind":"usage"|"runtime"}`。
- 进度和后端日志写入 stderr：JSON 模式下是逐行 JSON（`{"type":"progress",...}` / `{"type":"log",...}`）。不要把 stderr 混进 stdout 再解析：
  ```bash
  ww-launcher --json status 2>/dev/null
  ```
- 退出码：`0` 成功，`1` 运行失败（后端/文件/校验等），`2` 参数或用法错误。
- 先查 `status` 或对应 `list`，再决定操作。下载/安装/更新/清理/切换服务器会改文件，先向用户确认；破坏性命令需要 `--yes`，只有在用户明确要求执行时才加。
- 需要 `--yes` 的命令：`game stop`、`game update`（非 `--check`）、`resource remove`、`clean delete`、`server switch`、`wallpaper remove`、`wallpaper pack remove`、`backend update`、`runtime install --rebuild`。
- 全局 `--game-dir PATH` 放在子命令前（或 `--game-dir=PATH`），覆盖本次游戏目录；`--json` 可放在任意位置，但 `config set <key> --json` 无法把字面量 `--json` 当值。
- 配置/环境变量：启动器设置默认 `~/.config/ww-launcher/settings.json`（`WW_LAUNCHER_CONFIG` 可覆盖）；`WW_LAUNCHER_WW` 可指定 ww-manager 可执行文件。

## 命令速查

```text
status

game launch [--tier sd|hd|uhd]
game stop --yes
game running
game log [--tail N]
game download [--server cn|bilibili|global] [--tier sd|hd|uhd] [--force]
game sync [--new] [--recheck]
game update --check
game update --yes

runtime status
runtime install [--check] [--proton VERSION] [--no-install] [--rebuild] [--yes]

resource list
resource install <sd|hd|uhd> [--force] [--force-md5|--no-md5] [--config-url URL]
resource use <sd|hd|uhd>
resource remove <sd|hd|uhd> --yes

clean list
clean delete <key>... --yes

server list
server switch <cn|bilibili|global> [--force-sync] [--force] [--cache-mode MODE] --yes

config list
config get <key>
config set <key> <value>
config unset <key>

wallpaper status
wallpaper set <path> [--kind file|directory]
wallpaper use <night|jade|amber|pack:ID>
wallpaper remove --yes
wallpaper pack status
wallpaper pack install
wallpaper pack remove --yes

backend version
backend update --yes
```

## 常用工作流

### 状态与启动

```bash
ww-launcher --json status
```

`data` 包含 `game_dir`、`server`、`game_version`、`active_tier`、`running`、`backend`（`version`/`latest_version`/`update_available`）、`runtime`（proton/prefix/game 路径与就绪状态）、`resources`（档位/状态/是否 active）、`disk_free_bytes`、`cache_bytes`、`incomplete`。

```bash
ww-launcher --json game launch
ww-launcher --json game launch --tier hd
ww-launcher --json game running
ww-launcher --json game log --tail 80
```

- `game launch` 复用 `runtime::launch`；不传 `--tier` 时先查后端 active tier，找不到则取第一个已安装档位。命令在进程 spawn 后立即返回 `pid`、`mode`、`program`、`log_path`、`tier`，不会等待游戏退出。
- 停止游戏必须 `--yes`，返回 `stopped_processes`，这是游戏主进程 + SDK/平台辅助进程 + 属于该游戏/prefix 的 Wine 相关进程的总数，不是游戏实例数。可能较大（例如 18）。
- `game log` 读取本机 `game_log_path`（`WW_LINUX_HOME/logs/game.log` 或默认 `~/.local/share/ww-linux/logs/game.log`），不是后端 `log` RPC。

### 游戏文件与增量更新

```bash
ww-launcher --json game sync --recheck
ww-launcher --json game download --server cn --tier HD
ww-launcher --json game update --check
ww-launcher --json game update --yes
```

- `game download` 默认 `--server cn --tier HD`。
- `game update --check` 不执行修改，返回 `update_available`、`latest_version`、`package_cached`、`predownload_enabled`、`maintenance_end_unix`、`status`（`up_to_date`/`waiting`/`ready`）和 `action`（`apply`/`update`/`download`）。
- `game update --yes` 按同一计划执行：已合并且可应用则 `apply`；未缓存且可立即更新则先 `download` 再 `apply`；维护前预下载模式只 `download`；等待维护结束时返回 `status:"waiting"` 且不操作。执行完成输出 `status:"done"`、`action` 和 `result`。

### 运行环境

```bash
ww-launcher --json runtime status
ww-launcher --json runtime install --check
ww-launcher --json runtime install --yes
```

- `runtime install` 调用 `runtime::setup_linux`，下载/校验 dwproton、初始化 prefix、配置 DXVK/VKD3D/字体，耗时较长，输出到 stderr 的是安装日志。
- `--check` 只检查；`--rebuild` 会重建 prefix，必须同时 `--yes`；`--proton VERSION` 可覆盖版本。

### 资源、清理与切服

```bash
ww-launcher --json resource list
ww-launcher --json resource install uhd
ww-launcher --json resource use hd
ww-launcher --json resource remove sd --yes

ww-launcher --json clean list
ww-launcher --json clean delete <key> --yes

ww-launcher --json server list
ww-launcher --json server switch bilibili --yes
```

- `resource install` 针对状态为 `unverified` 的档位会自动带 `force_md5`；可用 `--force-md5`/`--no-md5` 强制开关，`--force` 强制重装。
- `clean delete` 的 key 必须来自 `clean list`；空项、被阻止项、未知 key 会报错。返回 `deleted_targets`（目标数）和 `target_keys`（实际处理的 key 列表）。
- `resource install/use/remove`、`clean list`、`server switch` 的 `result` 透传 ww-manager 返回，字段以 ww-manager 为准。

### 配置（启动器本地 AppSettings）

```bash
ww-launcher --json config get rotate_secs
ww-launcher --json config set rotate_secs 30
ww-launcher --json config unset rotate_secs
ww-launcher --json config list
```

- 这是启动器 `settings.json`，不是 ww-manager 配置。
- `config set` 按现有字段类型解析：布尔值支持 `true/false/1/0/yes/no/on/off`；数组可写逗号分隔或 JSON 数组。
- 数值字段会被 `normalize()` 钳制到合法范围，输出返回实际写入值（如 `rotate_secs 999` 存入 `300`）。
- 相互依赖的字段（`custom_wallpaper_kind`、`custom_wallpaper_path`、`wallpaper_source="custom"`）不能用 `config set` 单条凑出来，会被校验拒绝并提示改用 `wallpaper set`；拒绝时不修改配置文件。
- `config unset` 返回 `unset:true` 和恢复默认后的 `effective_value`。

### 壁纸

```bash
ww-launcher --json wallpaper status
ww-launcher --json wallpaper set ~/Pictures/wallpaper.png
ww-launcher --json wallpaper set ~/Pictures/wallpapers --kind directory
ww-launcher --json wallpaper use night
ww-launcher --json wallpaper pack status
ww-launcher --json wallpaper pack install
ww-launcher --json wallpaper remove --yes
```

- 只覆盖可配置部分：自定义壁纸路径/目录、当前选择、官方壁纸包安装/移除/状态。动画、模糊、调色、渲染等纯视觉效果不走 CLI。
- `available_keys` 与 GUI 当前可用池一致：未安装官方壁纸包时是 `night/jade/amber`；安装壁纸包后只列出已安装的 `pack:<id>`，此时内置 key 会被 `wallpaper use` 拒绝。
- `wallpaper remove --yes` 清空自定义壁纸设置并回退官方源，不删除用户源文件；`wallpaper pack remove --yes` 才删除包文件。

### 后端版本与更新

```bash
ww-launcher --json backend version
ww-launcher --json backend update --yes
```

`backend version` 返回 ww-manager 的 `version`、`latest_version`、`update_available`；`backend update` 透传 ww-manager 更新结果。

## 常见错误

- `exit 2` + `kind:"usage"`：参数/子命令/档位/服务器名错误，或破坏性命令缺少 `--yes`。先读 `error` 修正参数，不要绕过 `--yes`。
- `尚未设置游戏目录`：给命令加全局 `--game-dir /path/to/game`，或用 `config set game_dir /path` 设置。
- 后端启动失败：检查 `ww` 是否在 PATH，或用 `WW_LAUNCHER_WW=/path/to/ww`。
- 长任务超时：CLI 本身会等到完成并在 stderr 持续输出进度/日志；执行环境有超时限制时用后台任务运行并读取 stderr，不要反复重发操作。
- `wallpaper use` 拒绝内置 key：官方壁纸包已安装，用 `wallpaper status` 查看 `available_keys` 里的 `pack:<id>`。
