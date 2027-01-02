use super::types::*;
use crate::model;

pub(crate) fn parse_args(args: &[String]) -> Result<Parsed, CliError> {
    let mut json = false;
    let mut tokens = Vec::with_capacity(args.len());
    let mut arg_index = 0;
    while arg_index < args.len() {
        let arg = &args[arg_index];
        if arg == "--json" {
            let config_set_json = tokens.len() >= 2
                && tokens[tokens.len() - 2] == "config"
                && tokens[tokens.len() - 1] == "set";
            if config_set_json {
                tokens.push(arg.clone());
                if let Some(value) = args.get(arg_index + 1) {
                    tokens.push(value.clone());
                    arg_index += 2;
                    continue;
                }
            } else {
                json = true;
            }
        } else {
            tokens.push(arg.clone());
        }
        arg_index += 1;
    }
    if tokens.is_empty() {
        return Err(CliError::usage("缺少子命令"));
    }
    if tokens[0] == "help" || tokens.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Ok(Parsed::Help);
    }
    if tokens[0] == "--version" || tokens[0] == "-V" {
        return Ok(Parsed::Version);
    }
    let mut game_dir = None;
    let mut config = None;
    let mut index = 0;
    while index < tokens.len() {
        let token = &tokens[index];
        if token == "--game-dir" {
            index += 1;
            let value = tokens
                .get(index)
                .ok_or_else(|| CliError::usage("--game-dir 缺少路径"))?;
            game_dir = Some(value.clone());
            index += 1;
        } else if let Some(value) = token.strip_prefix("--game-dir=") {
            if value.is_empty() {
                return Err(CliError::usage("--game-dir 缺少路径"));
            }
            game_dir = Some(value.to_string());
            index += 1;
        } else if token == "--config" {
            index += 1;
            let value = tokens
                .get(index)
                .ok_or_else(|| CliError::usage("--config 缺少路径"))?;
            config = Some(value.clone());
            index += 1;
        } else if let Some(value) = token.strip_prefix("--config=") {
            if value.is_empty() {
                return Err(CliError::usage("--config 缺少路径"));
            }
            config = Some(value.to_string());
            index += 1;
        } else if token.starts_with('-') {
            return Err(CliError::usage(format!("未知全局选项：{token}")));
        } else {
            break;
        }
    }
    if index >= tokens.len() {
        return Err(CliError::usage("缺少子命令"));
    }
    let command = parse_command(&tokens[index..])?;
    Ok(Parsed::Run(
        Global {
            json,
            game_dir,
            config,
        },
        command,
    ))
}

pub(crate) fn parse_command(tokens: &[String]) -> Result<Command, CliError> {
    let name = tokens[0].as_str();
    let rest = &tokens[1..];
    match name {
        "status" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(Command::Status)
        }
        "stats" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(Command::Stats)
        }
        "game" => Ok(Command::Game(parse_game(rest)?)),
        "runtime" => Ok(Command::Runtime(parse_runtime(rest)?)),
        "resource" => Ok(Command::Resource(parse_resource(rest)?)),
        "clean" => Ok(Command::Clean(parse_clean(rest)?)),
        "server" => Ok(Command::Server(parse_server(rest)?)),
        "config" => Ok(Command::Config(parse_config(rest)?)),
        "wallpaper" => Ok(Command::Wallpaper(parse_wallpaper(rest)?)),
        "backend" => Ok(Command::Backend(parse_backend(rest)?)),
        "kurobbs" => Ok(Command::Kurobbs(parse_kurobbs(rest)?)),
        "gacha" => Ok(Command::Gacha(parse_gacha(rest)?)),
        "doctor" => parse_doctor(rest),
        "paths" => Ok(parse_paths(rest)?),
        "self-update" => Ok(parse_self_update(rest)?),
        other => Err(CliError::usage(format!("未知子命令：{other}"))),
    }
}

pub(crate) fn parse_gacha(tokens: &[String]) -> Result<GachaCmd, CliError> {
    let (name, rest) = subcommand(tokens, "gacha")?;
    match name {
        "import" => {
            let file = rest
                .first()
                .ok_or_else(|| CliError::usage("gacha import 缺少文件路径"))?;
            if let Some(extra) = rest.get(1) {
                return Err(unexpected(extra));
            }
            Ok(GachaCmd::Import { file: file.clone() })
        }
        "url" => {
            let url = rest
                .first()
                .ok_or_else(|| CliError::usage("gacha url 缺少抽卡链接"))?;
            if let Some(extra) = rest.get(1) {
                return Err(unexpected(extra));
            }
            Ok(GachaCmd::Url { url: url.clone() })
        }
        "sync" => {
            if let Some(extra) = rest.first() {
                return Err(unexpected(extra));
            }
            Ok(GachaCmd::Sync)
        }
        "stats" => {
            if let Some(extra) = rest.first() {
                return Err(unexpected(extra));
            }
            Ok(GachaCmd::Stats)
        }
        other => Err(CliError::usage(format!("未知 gacha 子命令：{other}"))),
    }
}

pub(crate) fn parse_kurobbs(tokens: &[String]) -> Result<KurobbsCmd, CliError> {
    let (name, rest) = subcommand(tokens, "kurobbs")?;
    match name {
        "login" => {
            let mut token = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--token" => token = Some(take_value(rest, &mut index, "--token")?),
                    other => return Err(unexpected(other)),
                }
            }
            if token
                .as_deref()
                .is_some_and(|value| value.trim().is_empty())
            {
                return Err(CliError::usage("--token 缺少参数"));
            }
            Ok(KurobbsCmd::Login { token })
        }
        "status" => {
            if let Some(extra) = rest.first() {
                return Err(unexpected(extra));
            }
            Ok(KurobbsCmd::Status)
        }
        "daily" => {
            let mut role = None;
            let mut index = 0;
            while index < rest.len() {
                let token = rest[index].as_str();
                if token == "--role" {
                    let value = take_value(rest, &mut index, "--role")?;
                    if value.trim().is_empty() {
                        return Err(CliError::usage("--role 缺少参数"));
                    }
                    role = Some(value);
                } else if let Some(value) = token.strip_prefix("--role=") {
                    if value.trim().is_empty() {
                        return Err(CliError::usage("--role 缺少参数"));
                    }
                    role = Some(value.to_string());
                    index += 1;
                } else {
                    return Err(unexpected(token));
                }
            }
            Ok(KurobbsCmd::Daily { role })
        }
        "sync" => {
            let mut role = None;
            let mut index = 0;
            while index < rest.len() {
                let token = rest[index].as_str();
                if token == "--role" {
                    let value = take_value(rest, &mut index, "--role")?;
                    if value.trim().is_empty() {
                        return Err(CliError::usage("--role 缺少参数"));
                    }
                    role = Some(value);
                } else if let Some(value) = token.strip_prefix("--role=") {
                    if value.trim().is_empty() {
                        return Err(CliError::usage("--role 缺少参数"));
                    }
                    role = Some(value.to_string());
                    index += 1;
                } else {
                    return Err(unexpected(token));
                }
            }
            Ok(KurobbsCmd::Sync { role })
        }
        "icons" => {
            let mut prune = false;
            let mut all = false;
            for token in rest {
                match token.as_str() {
                    "--prune" => prune = true,
                    "--all" => all = true,
                    other => return Err(unexpected(other)),
                }
            }
            if prune && all {
                return Err(CliError::usage("--all 与 --prune 不能同时使用"));
            }
            Ok(KurobbsCmd::Icons { prune, all })
        }
        "signin" => {
            if let Some(extra) = rest.first() {
                return Err(unexpected(extra));
            }
            Ok(KurobbsCmd::SignIn)
        }
        other => Err(CliError::usage(format!("未知 kurobbs 子命令：{other}"))),
    }
}

pub(crate) fn parse_doctor(tokens: &[String]) -> Result<Command, CliError> {
    if let Some(extra) = tokens.first() {
        return Err(unexpected(extra));
    }
    Ok(Command::Doctor)
}

pub(crate) fn parse_paths(tokens: &[String]) -> Result<Command, CliError> {
    let mut open = false;
    let mut target = None;
    let mut index = 0;
    while index < tokens.len() {
        let token = &tokens[index];
        match token.as_str() {
            "--open" => {
                open = true;
                index += 1;
                if index < tokens.len() && !tokens[index].starts_with('-') && target.is_none() {
                    target = Some(tokens[index].clone());
                    index += 1;
                }
            }
            other => return Err(unexpected(other)),
        }
    }
    if target.is_some() && !open {
        return Err(CliError::usage("paths 指定目标时需要 --open"));
    }
    Ok(Command::Paths { open, target })
}

pub(crate) fn parse_self_update(tokens: &[String]) -> Result<Command, CliError> {
    let mut check = false;
    for arg in tokens {
        match arg.as_str() {
            "--check" => check = true,
            other => return Err(unexpected(other)),
        }
    }
    Ok(Command::SelfUpdate { check })
}

pub(crate) fn subcommand<'a>(
    tokens: &'a [String],
    command: &str,
) -> Result<(&'a str, &'a [String]), CliError> {
    let Some(name) = tokens.first() else {
        return Err(CliError::usage(format!("{command} 缺少子命令")));
    };
    Ok((name.as_str(), &tokens[1..]))
}

pub(crate) fn unexpected(token: &str) -> CliError {
    if token.starts_with('-') {
        CliError::usage(format!("未知选项：{token}"))
    } else {
        CliError::usage(format!("多余参数：{token}"))
    }
}

pub(crate) fn take_value(
    tokens: &[String],
    index: &mut usize,
    flag: &str,
) -> Result<String, CliError> {
    *index += 1;
    let value = tokens
        .get(*index)
        .ok_or_else(|| CliError::usage(format!("{flag} 缺少参数")))?;
    *index += 1;
    Ok(value.clone())
}

pub(crate) fn parse_tier(raw: &str) -> Result<String, CliError> {
    if model::tier_index(raw).is_some() {
        Ok(raw.to_ascii_lowercase())
    } else {
        Err(CliError::usage(format!(
            "无效画质档位：{raw}（可选 sd / hd / uhd）"
        )))
    }
}

pub(crate) fn parse_server_key(raw: &str) -> Result<String, CliError> {
    let normalized = raw.to_ascii_lowercase();
    if model::SERVERS.iter().any(|server| server.key == normalized) {
        Ok(normalized)
    } else {
        Err(CliError::usage(format!(
            "无效服务器：{raw}（可选 cn / bilibili / global）"
        )))
    }
}

pub(crate) fn parse_game(tokens: &[String]) -> Result<GameCmd, CliError> {
    let (name, rest) = subcommand(tokens, "game")?;
    match name {
        "launch" => {
            let mut tier = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--tier" => tier = Some(take_value(rest, &mut index, "--tier")?),
                    other => return Err(unexpected(other)),
                }
            }
            let tier = tier.map(|value| parse_tier(&value)).transpose()?;
            Ok(GameCmd::Launch { tier })
        }
        "stop" => {
            let mut yes = false;
            for arg in rest {
                match arg.as_str() {
                    "--yes" => yes = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(GameCmd::Stop { yes })
        }
        "running" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(GameCmd::Running)
        }
        "log" => {
            let mut tail = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--tail" => {
                        let raw = take_value(rest, &mut index, "--tail")?;
                        let count: usize = raw
                            .parse()
                            .map_err(|_| CliError::usage(format!("--tail 应为非负整数：{raw}")))?;
                        tail = Some(count);
                    }
                    other => return Err(unexpected(other)),
                }
            }
            Ok(GameCmd::Log { tail })
        }
        "gacha" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(GameCmd::Gacha)
        }
        "pending" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(GameCmd::Pending)
        }
        "discard-pending" => {
            let mut yes = false;
            for arg in rest {
                match arg.as_str() {
                    "--yes" => yes = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(GameCmd::DiscardPending { yes })
        }
        "resume" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(GameCmd::Resume)
        }
        "download" => {
            let mut server = "cn".to_string();
            let mut tier = "HD".to_string();
            let mut force = false;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--server" => {
                        server = parse_server_key(&take_value(rest, &mut index, "--server")?)?
                    }
                    "--tier" => tier = parse_tier(&take_value(rest, &mut index, "--tier")?)?,
                    "--force" => {
                        force = true;
                        index += 1;
                    }
                    other => return Err(unexpected(other)),
                }
            }
            Ok(GameCmd::Download {
                server,
                tier,
                force,
            })
        }
        "sync" => {
            let mut new = false;
            let mut recheck = false;
            for arg in rest {
                match arg.as_str() {
                    "--new" => new = true,
                    "--recheck" => recheck = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(GameCmd::Sync { new, recheck })
        }
        "update" => {
            let mut check = false;
            let mut yes = false;
            for arg in rest {
                match arg.as_str() {
                    "--check" => check = true,
                    "--yes" => yes = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(GameCmd::Update { check, yes })
        }
        other => Err(CliError::usage(format!("未知 game 子命令：{other}"))),
    }
}

pub(crate) fn parse_runtime(tokens: &[String]) -> Result<RuntimeCmd, CliError> {
    let (name, rest) = subcommand(tokens, "runtime")?;
    match name {
        "status" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(RuntimeCmd::Status)
        }
        "install" => {
            let mut proton = None;
            let mut check = false;
            let mut no_install = false;
            let mut rebuild = false;
            let mut yes = false;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--proton" => proton = Some(take_value(rest, &mut index, "--proton")?),
                    "--check" => {
                        check = true;
                        index += 1;
                    }
                    "--no-install" => {
                        no_install = true;
                        index += 1;
                    }
                    "--rebuild" => {
                        rebuild = true;
                        index += 1;
                    }
                    "--yes" => {
                        yes = true;
                        index += 1;
                    }
                    other => return Err(unexpected(other)),
                }
            }
            Ok(RuntimeCmd::Install {
                proton,
                check,
                no_install,
                rebuild,
                yes,
            })
        }
        other => Err(CliError::usage(format!("未知 runtime 子命令：{other}"))),
    }
}

pub(crate) fn parse_resource(tokens: &[String]) -> Result<ResourceCmd, CliError> {
    let (name, rest) = subcommand(tokens, "resource")?;
    match name {
        "list" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(ResourceCmd::List)
        }
        "install" => {
            let mut tier = None;
            let mut force = false;
            let mut force_md5 = None;
            let mut config_url = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--force" => {
                        force = true;
                        index += 1;
                    }
                    "--force-md5" => {
                        force_md5 = Some(true);
                        index += 1;
                    }
                    "--no-md5" => {
                        force_md5 = Some(false);
                        index += 1;
                    }
                    "--config-url" => {
                        config_url = Some(take_value(rest, &mut index, "--config-url")?)
                    }
                    value if value.starts_with('-') => return Err(unexpected(value)),
                    value => {
                        if tier.is_some() {
                            return Err(unexpected(value));
                        }
                        tier = Some(parse_tier(value)?);
                        index += 1;
                    }
                }
            }
            let tier = tier.ok_or_else(|| CliError::usage("resource install 缺少档位"))?;
            Ok(ResourceCmd::Install {
                tier,
                force,
                force_md5,
                config_url,
            })
        }
        "use" => {
            if rest.len() != 1 {
                return Err(CliError::usage("resource use 需要且只需要一个档位"));
            }
            Ok(ResourceCmd::Use {
                tier: parse_tier(&rest[0])?,
            })
        }
        "remove" => {
            let mut tier = None;
            let mut yes = false;
            for arg in rest {
                if arg == "--yes" {
                    yes = true;
                } else if arg.starts_with('-') || tier.is_some() {
                    return Err(unexpected(arg));
                } else {
                    tier = Some(parse_tier(arg)?);
                }
            }
            let tier = tier.ok_or_else(|| CliError::usage("resource remove 缺少档位"))?;
            Ok(ResourceCmd::Remove { tier, yes })
        }
        other => Err(CliError::usage(format!("未知 resource 子命令：{other}"))),
    }
}

pub(crate) fn parse_clean(tokens: &[String]) -> Result<CleanCmd, CliError> {
    let (name, rest) = subcommand(tokens, "clean")?;
    match name {
        "list" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(CleanCmd::List)
        }
        "delete" => {
            let mut keys = Vec::new();
            let mut yes = false;
            for arg in rest {
                if arg == "--yes" {
                    yes = true;
                } else if arg.starts_with('-') {
                    return Err(unexpected(arg));
                } else {
                    keys.push(arg.clone());
                }
            }
            if keys.is_empty() {
                return Err(CliError::usage("clean delete 需要至少一个清理项 key"));
            }
            Ok(CleanCmd::Delete { keys, yes })
        }
        other => Err(CliError::usage(format!("未知 clean 子命令：{other}"))),
    }
}

pub(crate) fn parse_server(tokens: &[String]) -> Result<ServerCmd, CliError> {
    let (name, rest) = subcommand(tokens, "server")?;
    match name {
        "list" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(ServerCmd::List)
        }
        "switch" => {
            let mut server = None;
            let mut force_sync = false;
            let mut force = false;
            let mut cache_mode = None;
            let mut yes = false;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--force-sync" => {
                        force_sync = true;
                        index += 1;
                    }
                    "--force" => {
                        force = true;
                        index += 1;
                    }
                    "--yes" => {
                        yes = true;
                        index += 1;
                    }
                    "--cache-mode" => {
                        cache_mode = Some(take_value(rest, &mut index, "--cache-mode")?)
                    }
                    value if value.starts_with('-') => return Err(unexpected(value)),
                    value => {
                        if server.is_some() {
                            return Err(unexpected(value));
                        }
                        server = Some(parse_server_key(value)?);
                        index += 1;
                    }
                }
            }
            let server = server.ok_or_else(|| CliError::usage("server switch 缺少服务器"))?;
            Ok(ServerCmd::Switch {
                server,
                force_sync,
                force,
                cache_mode,
                yes,
            })
        }
        other => Err(CliError::usage(format!("未知 server 子命令：{other}"))),
    }
}

pub(crate) fn parse_config(tokens: &[String]) -> Result<ConfigCmd, CliError> {
    let (name, rest) = subcommand(tokens, "config")?;
    match name {
        "list" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(ConfigCmd::List)
        }
        "get" => {
            if rest.len() != 1 {
                return Err(CliError::usage("config get 需要一个 key"));
            }
            Ok(ConfigCmd::Get {
                key: rest[0].clone(),
            })
        }
        "set" => parse_config_set(rest),
        "unset" => {
            if rest.len() != 1 {
                return Err(CliError::usage("config unset 需要一个 key"));
            }
            Ok(ConfigCmd::Unset {
                key: rest[0].clone(),
            })
        }
        "reset" => {
            let mut yes = false;
            let mut keep: Option<Vec<String>> = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--yes" => {
                        yes = true;
                        index += 1;
                    }
                    "--keep" => {
                        let raw = take_value(rest, &mut index, "--keep")?;
                        let keys = raw
                            .split(',')
                            .map(str::trim)
                            .filter(|key| !key.is_empty())
                            .map(ToString::to_string);
                        keep.get_or_insert_with(Vec::new).extend(keys);
                    }
                    other => return Err(unexpected(other)),
                }
            }
            Ok(ConfigCmd::Reset {
                yes,
                keep: keep.unwrap_or_else(|| vec!["game_dir".into()]),
            })
        }
        "fonts" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(ConfigCmd::Fonts)
        }
        other => Err(CliError::usage(format!("未知 config 子命令：{other}"))),
    }
}

pub(crate) fn parse_config_set(rest: &[String]) -> Result<ConfigCmd, CliError> {
    if rest.first().map(String::as_str) == Some("--json") {
        if rest.len() != 2 {
            return Err(CliError::usage("config set --json 需要一个 JSON 对象参数"));
        }
        return Ok(ConfigCmd::Set {
            pairs: Vec::new(),
            json: Some(rest[1].clone()),
        });
    }
    if rest.len() == 2 && !rest[0].contains('=') {
        return Ok(ConfigCmd::Set {
            pairs: vec![(rest[0].clone(), rest[1].clone())],
            json: None,
        });
    }
    if !rest.is_empty()
        && rest
            .iter()
            .all(|arg| !arg.starts_with('-') && arg.contains('='))
    {
        let mut pairs = Vec::with_capacity(rest.len());
        for arg in rest {
            let (key, value) = arg.split_once('=').unwrap();
            if key.trim().is_empty() {
                return Err(CliError::usage(format!(
                    "config set 配置项名不能为空：{arg}"
                )));
            }
            pairs.push((key.trim().to_string(), value.to_string()));
        }
        return Ok(ConfigCmd::Set { pairs, json: None });
    }
    Err(CliError::usage(
        "config set 需要 key 和 value，或 k=v [k=v ...]，或 --json '{...}'",
    ))
}

pub(crate) fn parse_wallpaper(tokens: &[String]) -> Result<WallpaperCmd, CliError> {
    let (name, rest) = subcommand(tokens, "wallpaper")?;
    match name {
        "status" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(WallpaperCmd::Status)
        }
        "set" => {
            let mut path = None;
            let mut kind = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--kind" => {
                        let value = take_value(rest, &mut index, "--kind")?;
                        if !matches!(value.as_str(), "file" | "directory") {
                            return Err(CliError::usage(format!(
                                "--kind 应为 file 或 directory：{value}"
                            )));
                        }
                        kind = Some(value);
                    }
                    value if value.starts_with('-') => return Err(unexpected(value)),
                    value => {
                        if path.is_some() {
                            return Err(unexpected(value));
                        }
                        path = Some(value.to_string());
                        index += 1;
                    }
                }
            }
            let path = path.ok_or_else(|| CliError::usage("wallpaper set 缺少图片或目录路径"))?;
            Ok(WallpaperCmd::Set { path, kind })
        }
        "use" => {
            let mut key = None;
            let mut index_value = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--index" => {
                        let raw = take_value(rest, &mut index, "--index")?;
                        let parsed: usize = raw
                            .parse()
                            .map_err(|_| CliError::usage(format!("--index 应为非负整数：{raw}")))?;
                        index_value = Some(parsed);
                    }
                    value if value.starts_with('-') => return Err(unexpected(value)),
                    value => {
                        if key.is_some() {
                            return Err(unexpected(value));
                        }
                        key = Some(value.to_string());
                        index += 1;
                    }
                }
            }
            if key.is_none() && index_value.is_none() {
                return Err(CliError::usage(
                    "wallpaper use 需要壁纸 key 或 --index N（二选一）",
                ));
            }
            if let (Some(key), Some(_)) = (&key, index_value)
                && !key.starts_with("custom:")
            {
                return Err(CliError::usage(
                    "wallpaper use 的 --index 只能单独使用或与 custom:<路径> 一起使用",
                ));
            }
            Ok(WallpaperCmd::Use {
                key,
                index: index_value,
            })
        }
        "source" => {
            if rest.len() != 1 {
                return Err(CliError::usage("wallpaper source 需要 official 或 custom"));
            }
            if !matches!(rest[0].as_str(), "official" | "custom") {
                return Err(CliError::usage(format!(
                    "无效壁纸来源：{}（可选 official / custom）",
                    rest[0]
                )));
            }
            Ok(WallpaperCmd::Source {
                source: rest[0].clone(),
            })
        }
        "remove" => {
            let mut yes = false;
            for arg in rest {
                match arg.as_str() {
                    "--yes" => yes = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(WallpaperCmd::Remove { yes })
        }
        "pack" => {
            let (pack, pack_rest) = subcommand(rest, "wallpaper pack")?;
            match pack {
                "status" => {
                    if !pack_rest.is_empty() {
                        return Err(unexpected(&pack_rest[0]));
                    }
                    Ok(WallpaperCmd::Pack(PackCmd::Status))
                }
                "install" => {
                    if !pack_rest.is_empty() {
                        return Err(unexpected(&pack_rest[0]));
                    }
                    Ok(WallpaperCmd::Pack(PackCmd::Install))
                }
                "remove" => {
                    let mut yes = false;
                    for arg in pack_rest {
                        match arg.as_str() {
                            "--yes" => yes = true,
                            other => return Err(unexpected(other)),
                        }
                    }
                    Ok(WallpaperCmd::Pack(PackCmd::Remove { yes }))
                }
                other => Err(CliError::usage(format!(
                    "未知 wallpaper pack 子命令：{other}"
                ))),
            }
        }
        other => Err(CliError::usage(format!("未知 wallpaper 子命令：{other}"))),
    }
}

pub(crate) fn parse_backend(tokens: &[String]) -> Result<BackendCmd, CliError> {
    let (name, rest) = subcommand(tokens, "backend")?;
    match name {
        "version" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(BackendCmd::Version)
        }
        "ping" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(BackendCmd::Ping)
        }
        "update" => {
            let mut yes = false;
            for arg in rest {
                match arg.as_str() {
                    "--yes" => yes = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(BackendCmd::Update { yes })
        }
        "install" => {
            let mut yes = false;
            for arg in rest {
                match arg.as_str() {
                    "--yes" => yes = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(BackendCmd::Install { yes })
        }
        "doctor" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(BackendCmd::Doctor)
        }
        "config" => {
            let (config_name, config_rest) = subcommand(rest, "backend config")?;
            let command = match config_name {
                "list" => {
                    if !config_rest.is_empty() {
                        return Err(unexpected(&config_rest[0]));
                    }
                    BackendConfigCmd::List
                }
                "get" => {
                    if config_rest.len() != 1 {
                        return Err(CliError::usage("backend config get 需要一个 key"));
                    }
                    BackendConfigCmd::Get {
                        key: config_rest[0].clone(),
                    }
                }
                "set" => {
                    if config_rest.len() != 2 {
                        return Err(CliError::usage("backend config set 需要 key 和 value"));
                    }
                    BackendConfigCmd::Set {
                        key: config_rest[0].clone(),
                        value: config_rest[1].clone(),
                    }
                }
                "unset" => {
                    if config_rest.len() != 1 {
                        return Err(CliError::usage("backend config unset 需要一个 key"));
                    }
                    BackendConfigCmd::Unset {
                        key: config_rest[0].clone(),
                    }
                }
                other => {
                    return Err(CliError::usage(format!(
                        "未知 backend config 子命令：{other}"
                    )));
                }
            };
            Ok(BackendCmd::Config(command))
        }
        other => Err(CliError::usage(format!("未知 backend 子命令：{other}"))),
    }
}
