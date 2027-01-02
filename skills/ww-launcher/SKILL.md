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
- 需要 `--yes` 的命令：`game stop`、`game update`（非 `--check`）、`game discard-pending`、`resource remove`、`clean delete`、`server switch`、`wallpaper remove`、`wallpaper pack remove`、`backend update`、`backend install`、`config reset`、`runtime install --rebuild`。
- 全局 `--game-dir PATH`（或 `--game-dir=PATH`）放在子命令前，覆盖本次游戏目录；`--config PATH`（或 `--config=PATH`）覆盖本次读写和下载检查点使用的设置路径；`--json` 可放在任意位置，但 `config set <key> --json` 无法把字面量 `--json` 当值。
- 配置/环境变量：启动器设置默认 `~/.config/ww-launcher/settings.json`（`WW_LAUNCHER_CONFIG` 可覆盖）；`WW_LAUNCHER_WW` 可指定 ww-manager 可执行文件。长操作响应 Ctrl-C，会向 ww-manager 发送 cancel。

## 命令速查

```text
status

game launch [--tier sd|hd|uhd]
game stop --yes
game running
game log [--tail N]
game gacha
gacha import <file>
gacha url <url>
gacha sync
gacha stats --json
game download [--server cn|bilibili|global] [--tier sd|hd|uhd] [--force]
game sync [--new] [--recheck]
game update --check
game update --yes
game pending
game discard-pending --yes
game resume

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
config set k=v [k=v ...]
config set --json '{"key": value}'
config unset <key>
config reset --yes [--keep <key>]...
config fonts

wallpaper status
wallpaper set <path> [--kind file|directory]
wallpaper use [<key|path>] [--index N]
wallpaper source official|custom
wallpaper remove --yes
wallpaper pack status
wallpaper pack install
wallpaper pack remove --yes

backend version
backend ping
backend update --yes
backend install --yes
backend config list
backend config get <key>
backend config set <key> <value>
backend config unset <key>
backend doctor

kurobbs login [--token TOKEN]
kurobbs status
kurobbs daily [--role ROLE_ID]
kurobbs sync [--role ROLE_ID]
kurobbs icons [--all] [--prune]
kurobbs signin

doctor
paths [--open [KEY]]
self-update [--check]
```

## 常用工作流

### 状态与启动

```bash
ww-launcher --json status
```

`data` 包含 `game_dir`、`server`、`game_version`、`active_tier`、`running`、`backend`（`version`/`latest_version`/`update_available`）、`runtime`（proton/prefix/game 路径与就绪状态）、`resources`（档位/状态/是否 active）、`disk_free_bytes`、`cache_bytes`、`incomplete`、`pending_download`。

```bash
ww-launcher --json game launch
ww-launcher --json game launch --tier hd
ww-launcher --json game running
ww-launcher --json game log --tail 80
ww-launcher --json game gacha
```

- `game launch` 复用 `runtime::launch`；不传 `--tier` 时先查后端 active tier，找不到则取第一个已安装档位。命令在进程 spawn 后立即返回 `pid`、`mode`、`program`、`log_path`、`tier`，不会等待游戏退出。
- 停止游戏必须 `--yes`，返回 `stopped_processes`，这是游戏主进程 + SDK/平台辅助进程 + 属于该游戏/prefix 的 Wine 相关进程的总数，不是游戏实例数。可能较大（例如 18）。
- `game log` 读取本机 `game_log_path`（`WW_LINUX_HOME/logs/game.log` 或默认 `~/.local/share/ww-linux/logs/game.log`），不是后端 `log` RPC。
- `game gacha` 调用后端 `log` RPC 查找抽卡记录链接，返回 `found`、`url`、`reason`。

### 抽卡记录

```bash
ww-launcher --json gacha import ~/Downloads/gacha_logs.json
ww-launcher --json gacha url 'https://.../index.html#/record?...'
ww-launcher --json gacha sync
ww-launcher --json gacha stats
```

- `gacha import` 自动识别 xwuid（json/gz/zip）、小黑盒、鸣潮工坊导出，合并进本地缓存；返回 `format`（`xwuid`/`xhh`/`mcgf`）、`uid`、`added`、`total`、`cache`。
- `gacha url` 解析完整链接、query 串或 xwuid 日志片段（`recordId`/`playerId` 等），拉取全部 13 个卡池并合并；返回 `uid`、`added`、`total`、`pools_with_records`、`cache`。
- `gacha sync` 通过后端 `log` RPC 从游戏日志查找抽卡链接并强制同步；找不到链接时以运行错误退出；返回 `found`、`uid`、`added`、`total`、`pools_with_records`、`cache`。
- `gacha stats` 读取本地 `~/.local/share/ww-launcher/gacha/gacha_logs.json.gz`，输出 `uid`、`data_time`、`total`、`rank_s_count`、`up_count`、`lose_count`、`pools`（各池明细与五星列表）等汇总字段。
- 缓存路径可用 `XDG_DATA_HOME` 重定向；同步状态与上次链接指纹保存在同目录 `sync_state.json`。游戏运行时 GUI 每 15 秒自动检查日志链接并同步。
- 同一条链接在 180 秒冷却期内自动同步会跳过，手动 `gacha sync` / `gacha url` 仍会强制刷新。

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
- 下载检查点（默认与设置同目录的 `download-checkpoint.json`，随 `--config` 变化）：`game pending` 返回 `pending` 与 `path`；`game discard-pending --yes` 丢弃；`game resume` 按检查点动作继续未完成的增量下载、切服或 sync，成功后清理检查点，返回 `action`、`result`、`pending_cleared`。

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

- 这是启动器 `settings.json`，不是 ww-manager 配置；全局 `--config PATH` 可指定其他配置文件。
- `config set` 按现有字段类型解析：布尔值支持 `true/false/1/0/yes/no/on/off`；数组可写逗号分隔或 JSON 数组。
- 数值字段会被 `normalize()` 钳制到合法范围，输出返回实际写入值（如 `rotate_secs 999` 存入 `300`）。
- 相互依赖的字段（`custom_wallpaper_kind`、`custom_wallpaper_path`、`wallpaper_source="custom"`）不能用 `config set` 单条凑出来，会被校验拒绝并提示改用 `wallpaper set`；拒绝时不修改配置文件。
- `config set wallpaper <key>` 只接受当前 `wallpaper_source` 对应池子的有效 key：`official` 只接受官方 key（未安装壁纸包时 `night/jade/amber`，安装后为 `pack:<id>`），`custom` 只接受当前自定义图片池的 `custom:<路径>`；不匹配或非法值会报错且不修改配置。切换来源或自定义壁纸优先用 `wallpaper set` / `wallpaper use` / `wallpaper source`。
- `config set env_vars` 校验为 `KEY=VALUE` 列表（换行或 `;` 分隔，支持 `export ` 前缀，以 `#` 开头的行忽略）；`config set resolution` 接受空值或 `宽x高`（如 `1920x1080`，宽高必须大于 0）。无效值会被拒绝且不写入。
- `config unset` 返回 `unset:true` 和恢复默认后的 `effective_value`。
- `config set k=v k2=v2` 与 `config set --json '{...}'` 批量更新并统一校验，失败时不写入文件；成功返回 `updated`。单条 `config set <key> <value>` 返回 `key`、`value`、`path`。
- `config reset --yes` 将配置恢复默认值；不加 `--keep` 时保留 `game_dir`（与 GUI 一致），`--keep <key>` 可重复（也支持逗号分隔）以保留列出的配置项。
- `config fonts` 从 `fc-list` 列出本机可用字体族，用于选择 `ui_font`/`data_font`。

### 壁纸

```bash
ww-launcher --json wallpaper status
ww-launcher --json wallpaper set ~/Pictures/wallpaper.png
ww-launcher --json wallpaper set ~/Pictures/wallpapers --kind directory
ww-launcher --json wallpaper use ~/Pictures/other.png
ww-launcher --json wallpaper use custom:/home/me/Pictures/other.png
ww-launcher --json wallpaper use custom:/home/me/Pictures/wallpapers --index 0
ww-launcher --json wallpaper use --index 0
ww-launcher --json wallpaper use night
ww-launcher --json wallpaper source custom
ww-launcher --json wallpaper pack status
ww-launcher --json wallpaper pack install
ww-launcher --json wallpaper remove --yes
```

- 只覆盖可配置部分：自定义壁纸路径/目录、当前选择、壁纸来源、官方壁纸包安装/移除/状态。动画、模糊、调色、渲染等纯视觉效果不走 CLI。
- `wallpaper status` 含 `source`、`selected_key`、`custom`（`kind`/`path`/`image_count`/`images` 自定义图片池）、`pack` 和 `available_keys`。
- `wallpaper set <path>` 与 `wallpaper use <path>` 都能直接填写本地图片或目录路径并立即设为当前背景（`~` 会展开，目录只读取第一层支持的图片）；`wallpaper use` 也接受 `custom:<路径>`、已配置池里的 key、`pack:ID` 或 `night/jade/amber`。`wallpaper use custom:<图片或目录路径>` 直接按 `wallpaper set` 的规则校验路径并切到自定义源。
- `wallpaper use --index N` 按 `available_keys` 下标选择；`wallpaper use custom:<目录> --index N` 选择该目录自定义图片池中的第 N 张（从 0 开始）。
- `available_keys` 与 GUI 当前可用池一致：未安装官方壁纸包时官方 key 是 `night/jade/amber`；安装壁纸包后只列出已安装的 `pack:<id>`，此时内置 key 会被 `wallpaper use` 拒绝；配置了自定义图片/目录时自定义 `custom:<路径>` 也会出现在池中。
- `wallpaper source official|custom` 切换来源并保留自定义路径；切到 `custom` 前须已有有效的自定义壁纸配置，切到 `official` 使用已选官方 key。`wallpaper remove --yes` 清空自定义壁纸设置与当前选择并回退官方源，不删除用户源文件；`wallpaper pack remove --yes` 才删除包文件。

### 库街区（kurobbs）

```bash
ww-launcher --json kurobbs login
ww-launcher --json kurobbs login --token <token>
ww-launcher --json kurobbs status
ww-launcher --json kurobbs daily
ww-launcher --json kurobbs sync
ww-launcher --json kurobbs icons
ww-launcher --json kurobbs icons --all
ww-launcher --json kurobbs icons --prune
ww-launcher --json kurobbs signin
```

- `kurobbs login` 默认启动 127.0.0.1 临时 HTTP 登录页，url 通过 stderr 日志输出（`请在浏览器打开：http://127.0.0.1:<port>/`），用户在浏览器用手机号 + 验证码或手动粘贴 token 完成登录后命令返回；最长等待 180 秒，超时报运行错误。这是唯一会等待交互的命令，agent 非交互场景优先用 `kurobbs login --token <token>`。
- token 与 b-at 保存在 `settings.json` 同目录的 `kurobbs.json`（权限 0600），不进日志、stdout 或错误消息。`login` 返回 `logged_in`、`method`（`web`/`token`）、`config_path`。
- `kurobbs status` 返回 `logged_in`、`config_path`、`has_b_at`、`role_id`、`role_name`、`server_id`、`updated_at` 和 `snapshot`（当前选中账号的每日快照 `fetched_at`/`role_id`/`server_id`/`cache_path`，未选账号或无快照时为 null）。
- `kurobbs daily [--role ROLE_ID]` 拉取 `/gamer/widget/game3/getData` 每日数据（无角色信息或显式指定 `--role` 时先用 `/gamer/role/list` 解析，默认优先 `isDefault=true` 的鸣潮角色），b-at 为空或返回 10903 时自动调 `/aki/roleBox/requestToken` 刷新并重试一次；220 提示重新登录，data.geeTest=true 提示去网页人工完成极验。成功返回每日字段（`energyData`、`livenessData`、`storeEnergyData`、`battlePassData`、`towerData`、`slashTowerData`、`weeklyData`、`weeklyRougeData`、`newTowerData`、`weeklyFrameData`、`activityData`、`serverTime`、`serverName`、`signInUrl`、`downloadUrl` 等）以及 `fetched_at`、`schema_version`、`cache_path`、`selected_role`（`role_id`/`role_name`/`server_id`）；stderr 日志会输出实际使用的角色；配置保存当前选中账号，快照按账号写入 `~/.local/share/ww-launcher/kurobbs/<roleId>/daily.json`，切换账号互不覆盖。
- `kurobbs sync [--role ROLE_ID]` 按同一账号解析规则抓取每日、深塔、海墟、矩阵与角色数据，分别写入 `~/.local/share/ww-launcher/kurobbs/<roleId>/{daily,tower,slash,matrix,role}.json`。每个快照均为 `{schema_version, fetched_at, role_id, server_id, data}`；`tower.json` 的 `data.difficultyList` 只保留 `difficulty == 3` 或 `difficultyName == "深境区"` 的分区。成功返回 `schema_version`、`role_id`、`server_id`、`fetched_at`、`cache_dir`、`selected_role`、`resources` 数组（每项含 `name`、`path`、`code`、`bytes`、`ok`、`error`）和 `icons`（`requested`/`downloaded`/`skipped`/`failed`/`missing` 计数）；抓取后会顺带预热当前账号图标缓存。任一资源抓取失败时仍写入成功项但命令以运行错误退出。
- `kurobbs icons [--all] [--prune]`：普通模式按当前选中账号的最新快照收集角色头像、信物、深塔层背景、每日组件与活动图等图标，增量更新 `~/.local/share/ww-launcher/cache/icons/`（所有账号共用，按文件名共享）并返回 `role_id`、`cache_dir`、`manifest`、`requested`、`downloaded`、`skipped`、`failed`、`missing`。`--all` 不需要登录，优先从 xwuid 镜像的 `resource/map/id2name.json` 枚举角色和武器图标，合并当前账号快照、本地抽卡记录和 manifest 已记录条目；镜像不可用时退回本地可枚举来源加当前快照，返回 `full`、`role_id`、`cache_dir`、`manifest`、`downloaded`、`skipped`、`failed`、`missing`。`--prune` 清理 `manifest.json` 中超过 30 天的过期条目及其对应缓存文件，返回 `cache_dir`、`manifest`、`pruned`、`kept`，不删除 manifest 之外的文件；`--all` 与 `--prune` 不能同时使用。`manifest.json` 记录每个图标的源 URL、大小、抓取时间与失败时间；缺失、URL 变化、文件大小不符、超过 30 天或失败退避满 24 小时才重新下载，均先写 `.part` 再原子替换，未变化的条目跳过。
- `kurobbs signin` 对当前账号执行库街区签到：先用 `/encourage/signIn/initSignInV2` 查询今日状态，未签时调用 `/encourage/signIn/v2`，b-at 为空或返回 10903 时自动刷新并重试一次；本地按日期记录在 `~/.local/share/ww-launcher/kurobbs/<roleId>/sign_in.json`，同一天再次执行直接跳过。返回 `signed`、`skipped`、`status`（`signed`/`already_signed`）、`date`、`role_id`、`cache_path`、`snapshot_updated`，刷新快照失败时附带 `daily_error`。GUI 启动时在已登录且今日未签时自动调用，失败静默记录；体力详情弹窗提供手动签到按钮。

### 后端与调试

```bash
ww-launcher --json backend version
ww-launcher --json backend ping
ww-launcher --json backend update --yes
ww-launcher --json backend install --yes
ww-launcher --json backend config list
ww-launcher --json backend config get lang
ww-launcher --json backend config set lang zh
ww-launcher --json backend config unset lang
ww-launcher --json backend doctor
ww-launcher --json doctor
ww-launcher --json paths
ww-launcher --json paths --open game
ww-launcher --json self-update --check
```

- `backend version` 返回 ww-manager 的 `version`、`latest_version`、`update_available`；`backend ping` 检查后端是否响应并返回 `program`、`is_managed`、`response`；`backend update` 透传 ww-manager 更新结果，托管后端走 `managed::update`；`backend install` 安装启动器托管的 ww-manager。
- `backend config` 读写 ww-manager 的用户级配置（不是启动器 `settings.json`；`list` 返回全部配置项及其生效值/来源，`set` 的值按 JSON 解析，失败则作为字符串，字段与校验以 ww-manager 为准）；`backend doctor` 输出后端程序、托管路径、配置/游戏/壁纸/日志/检查点路径、`stderr_tail` 与后端错误。
- `doctor` 在 `backend doctor` 基础上附带 `environment`（版本/系统/架构/显示会话）、`tools`（curl/tar/sha512sum/sha256sum/xdg-open/python3/uv 是否在 PATH）和 `runtime`（proton/prefix/游戏路径与就绪状态）。
- `paths` 返回 `config/settings/wallpaper/backend/game/log/checkpoint`；`paths --open [KEY]` 调用 `xdg-open` 打开对应目录或文件，`KEY` 缺省为 `config`。
- `self-update --check` 请求 GitHub latest Release，返回 `current`、`latest`、`update_available`、`release_url`，不下载安装。

## 常见错误

- `exit 2` + `kind:"usage"`：参数/子命令/档位/服务器名错误，或破坏性命令缺少 `--yes`。先读 `error` 修正参数，不要绕过 `--yes`。
- `尚未设置游戏目录`：给命令加全局 `--game-dir /path/to/game`，或用 `config set game_dir /path` 设置。
- 后端启动失败：检查 `ww` 是否在 PATH，或用 `WW_LAUNCHER_WW=/path/to/ww`；用 `doctor` 或 `backend doctor` 查看程序路径、工具、运行时与日志尾部。
- 长任务超时：CLI 本身会等到完成并在 stderr 持续输出进度/日志；执行环境有超时限制时用后台任务运行并读取 stderr，不要反复重发操作。
- `wallpaper use` 拒绝内置 key：官方壁纸包已安装，用 `wallpaper status` 查看 `available_keys` 里的 `pack:<id>`（或直接给本地图片/目录路径切换为自定义壁纸）。
- `wallpaper use custom:<路径>` 报错：检查路径存在且是支持的图片或包含受支持图片的目录；目录只读取顶层文件。
