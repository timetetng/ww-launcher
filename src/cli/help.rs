pub(crate) const HELP: &str = r#"ww-launcher - 鸣潮 · 潮汐驾驶台

用法：
  ww-launcher                              启动图形界面
  ww-launcher [--json] [--game-dir PATH] [--config PATH] <命令> [选项]

全局选项（--json 可放在任意位置；--game-dir 与 --config 必须写在子命令之前）：
  --json               stdout 只输出单个结构化 JSON；进度与日志以 JSON Lines 写入 stderr；可放在任意位置
  --game-dir PATH      覆盖本次命令使用的游戏目录；须写在子命令之前
  --config PATH        覆盖本次命令读取的 settings.json 路径；须写在子命令之前
  -h, --help           显示帮助
  -V, --version        显示启动器版本

状态：
  status               汇总服务器/游戏、运行环境、运行状态、版本、资源档位与待下载检查点

统计：
  stats                                本地游戏时长统计（总时长、今日/本周/本月、连续天数、启动次数、平均/最长、最近 10 条）

抽卡记录：
  gacha import <文件>                  自动识别 xwuid（json/gz/zip）、小黑盒、鸣潮工坊并合并进缓存
  gacha url <链接>                     解析抽卡链接并拉取全部卡池合并进缓存
  gacha sync                           从游戏日志查找抽卡链接并同步
  gacha stats --json                   输出本地抽卡统计与各卡池明细

游戏：
  game launch [--tier sd|hd|uhd]
  game stop --yes
  game running
  game log [--tail N]                  读取本地游戏日志文件
  game gacha                           通过后端 log RPC 查找抽卡记录链接
  game download [--server cn|bilibili|global] [--tier sd|hd|uhd] [--force]
  game sync [--new] [--recheck]
  game update [--check] [--yes]        检查并按状态执行游戏更新
  game pending                         查看待下载检查点
  game discard-pending --yes           丢弃待下载检查点
  game resume                          按检查点继续未完成的下载/校验

运行环境：
  runtime status
  runtime install [--check] [--proton VERSION] [--no-install] [--rebuild] [--yes]

资源：
  resource list
  resource install <tier> [--force] [--force-md5|--no-md5] [--config-url URL]
  resource use <tier>
  resource remove <tier> --yes

清理：
  clean list
  clean delete <key>... --yes

服务器：
  server list
  server switch <cn|bilibili|global> [--force-sync] [--force] [--cache-mode MODE] --yes

配置（启动器本机设置 settings.json）：
  config list
  config get <key>
  config set <key> <value>             设置单个配置项
  config set k=v [k=v ...]             批量设置并统一校验
  config set --json '{"key": value}'  用 JSON 对象批量设置
  config unset <key>
  config reset --yes [--keep <key>]... 重置为默认（默认保留 game_dir；--keep 可重复）
  config fonts                         列出系统字体

壁纸：
  wallpaper status                     查看壁纸池与 available_keys
  wallpaper set <图片或目录> [--kind file|directory]
  wallpaper use [<key|路径>] [--index N]
                                       选择壁纸；--index 单独按 available_keys 下标，或配合 custom:<路径> 选择自定义池第 N 张
  wallpaper source official|custom     切换壁纸来源（保留自定义路径）
  wallpaper remove --yes
  wallpaper pack status
  wallpaper pack install
  wallpaper pack remove --yes

后端（ww-manager）：
  backend version
  backend ping                         检查 ww-manager 是否响应
  backend update --yes
  backend install --yes                安装启动器托管的 ww-manager 后端
  backend config list|get <key>|set <key> <value>|unset <key>
  backend doctor                       输出后端与路径诊断信息

库街区（kurobbs）：
  kurobbs login [--token TOKEN]       网页验证码登录或手动指定 token，凭据以 0600 存本机
  kurobbs status                      查看本地登录状态与每日快照时间
  kurobbs daily [--role ROLE_ID]      拉取每日数据并写入本地快照缓存；默认选 isDefault 角色
  kurobbs sync [--role ROLE_ID]       抓取每日/深塔/海墟/矩阵/角色快照并写入本地缓存，同时预热图标
  kurobbs icons [--all] [--prune]     更新图标缓存；--all 全量校验下载，--prune 清理过期缓存
  kurobbs signin                      今日未签到时签到一次并刷新快照，每天最多一次

诊断与更新：
  doctor                               汇总环境、工具、路径、运行环境与后端诊断信息
  paths [--open [KEY]]                 输出 config/settings/wallpaper/backend/game/log 路径
  self-update [--check]                检查最新 Release，输出版本与更新地址（不下载）

示例：
  ww-launcher --json status
  ww-launcher stats --json
  ww-launcher wallpaper set ~/Pictures/ww.png
  ww-launcher wallpaper use custom:/home/me/Pictures/ww.png
  ww-launcher wallpaper use --index 0
  ww-launcher --config /tmp/settings.json config set wave_motion=false rotate_secs=30
  ww-launcher config set --json '{"wave_motion": false, "rotate_secs": 30}'
  ww-launcher config set env_vars 'FOO=bar; BAR=baz'
  ww-launcher backend config set lang zh
  ww-launcher game gacha --json
  ww-launcher gacha import ~/Downloads/gacha_logs.json
  ww-launcher gacha url 'https://.../index.html#/record?...'
  ww-launcher gacha sync --json
  ww-launcher gacha stats --json
  ww-launcher self-update --check --json

退出码：0 成功，1 运行失败，2 参数或用法错误。
破坏性操作需要显式 --yes；长命令响应 Ctrl-C 取消。命令不会弹出窗口或等待交互输入（kurobbs login 的浏览器登录回调除外）。
"#;
