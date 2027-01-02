use std::path::PathBuf;

use crate::model;
use crate::runtime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Global {
    pub(crate) json: bool,
    pub(crate) game_dir: Option<String>,
    pub(crate) config: Option<String>,
}

impl Global {
    pub(crate) fn settings_path(&self) -> PathBuf {
        self.config
            .as_deref()
            .map(runtime::expand_home)
            .unwrap_or_else(model::settings_path)
    }

    pub(crate) fn wallpaper_dir(&self) -> PathBuf {
        crate::wallpaper::pack_dir_for_settings(&self.settings_path())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Command {
    Status,
    Stats,
    Game(GameCmd),
    Runtime(RuntimeCmd),
    Resource(ResourceCmd),
    Clean(CleanCmd),
    Server(ServerCmd),
    Config(ConfigCmd),
    Wallpaper(WallpaperCmd),
    Backend(BackendCmd),
    Kurobbs(KurobbsCmd),
    Gacha(GachaCmd),
    Doctor,
    Paths { open: bool, target: Option<String> },
    SelfUpdate { check: bool },
}

impl Command {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Stats => "stats",
            Self::Game(GameCmd::Launch { .. }) => "game.launch",
            Self::Game(GameCmd::Stop { .. }) => "game.stop",
            Self::Game(GameCmd::Running) => "game.running",
            Self::Game(GameCmd::Log { .. }) => "game.log",
            Self::Game(GameCmd::Gacha) => "game.gacha",
            Self::Game(GameCmd::Download { .. }) => "game.download",
            Self::Game(GameCmd::Sync { .. }) => "game.sync",
            Self::Game(GameCmd::Update { .. }) => "game.update",
            Self::Game(GameCmd::Pending) => "game.pending",
            Self::Game(GameCmd::DiscardPending { .. }) => "game.discard-pending",
            Self::Game(GameCmd::Resume) => "game.resume",
            Self::Runtime(RuntimeCmd::Status) => "runtime.status",
            Self::Runtime(RuntimeCmd::Install { .. }) => "runtime.install",
            Self::Resource(ResourceCmd::List) => "resource.list",
            Self::Resource(ResourceCmd::Install { .. }) => "resource.install",
            Self::Resource(ResourceCmd::Use { .. }) => "resource.use",
            Self::Resource(ResourceCmd::Remove { .. }) => "resource.remove",
            Self::Clean(CleanCmd::List) => "clean.list",
            Self::Clean(CleanCmd::Delete { .. }) => "clean.delete",
            Self::Server(ServerCmd::List) => "server.list",
            Self::Server(ServerCmd::Switch { .. }) => "server.switch",
            Self::Config(ConfigCmd::List) => "config.list",
            Self::Config(ConfigCmd::Get { .. }) => "config.get",
            Self::Config(ConfigCmd::Set { .. }) => "config.set",
            Self::Config(ConfigCmd::Unset { .. }) => "config.unset",
            Self::Config(ConfigCmd::Reset { .. }) => "config.reset",
            Self::Config(ConfigCmd::Fonts) => "config.fonts",
            Self::Wallpaper(WallpaperCmd::Status) => "wallpaper.status",
            Self::Wallpaper(WallpaperCmd::Set { .. }) => "wallpaper.set",
            Self::Wallpaper(WallpaperCmd::Use { .. }) => "wallpaper.use",
            Self::Wallpaper(WallpaperCmd::Source { .. }) => "wallpaper.source",
            Self::Wallpaper(WallpaperCmd::Remove { .. }) => "wallpaper.remove",
            Self::Wallpaper(WallpaperCmd::Pack(PackCmd::Status)) => "wallpaper.pack.status",
            Self::Wallpaper(WallpaperCmd::Pack(PackCmd::Install)) => "wallpaper.pack.install",
            Self::Wallpaper(WallpaperCmd::Pack(PackCmd::Remove { .. })) => "wallpaper.pack.remove",
            Self::Backend(BackendCmd::Version) => "backend.version",
            Self::Backend(BackendCmd::Ping) => "backend.ping",
            Self::Backend(BackendCmd::Update { .. }) => "backend.update",
            Self::Backend(BackendCmd::Install { .. }) => "backend.install",
            Self::Backend(BackendCmd::Doctor) => "backend.doctor",
            Self::Backend(BackendCmd::Config(BackendConfigCmd::List)) => "backend.config.list",
            Self::Backend(BackendCmd::Config(BackendConfigCmd::Get { .. })) => "backend.config.get",
            Self::Backend(BackendCmd::Config(BackendConfigCmd::Set { .. })) => "backend.config.set",
            Self::Backend(BackendCmd::Config(BackendConfigCmd::Unset { .. })) => {
                "backend.config.unset"
            }
            Self::Kurobbs(KurobbsCmd::Login { .. }) => "kurobbs.login",
            Self::Kurobbs(KurobbsCmd::Status) => "kurobbs.status",
            Self::Kurobbs(KurobbsCmd::Daily { .. }) => "kurobbs.daily",
            Self::Kurobbs(KurobbsCmd::Sync { .. }) => "kurobbs.sync",
            Self::Kurobbs(KurobbsCmd::Icons { .. }) => "kurobbs.icons",
            Self::Kurobbs(KurobbsCmd::SignIn) => "kurobbs.signin",
            Self::Gacha(GachaCmd::Import { .. }) => "gacha.import",
            Self::Gacha(GachaCmd::Url { .. }) => "gacha.url",
            Self::Gacha(GachaCmd::Sync) => "gacha.sync",
            Self::Gacha(GachaCmd::Stats) => "gacha.stats",
            Self::Doctor => "doctor",
            Self::Paths { .. } => "paths",
            Self::SelfUpdate { .. } => "self-update",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GameCmd {
    Launch {
        tier: Option<String>,
    },
    Stop {
        yes: bool,
    },
    Running,
    Log {
        tail: Option<usize>,
    },
    Gacha,
    Download {
        server: String,
        tier: String,
        force: bool,
    },
    Sync {
        new: bool,
        recheck: bool,
    },
    Update {
        check: bool,
        yes: bool,
    },
    Pending,
    DiscardPending {
        yes: bool,
    },
    Resume,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RuntimeCmd {
    Status,
    Install {
        proton: Option<String>,
        check: bool,
        no_install: bool,
        rebuild: bool,
        yes: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ResourceCmd {
    List,
    Install {
        tier: String,
        force: bool,
        force_md5: Option<bool>,
        config_url: Option<String>,
    },
    Use {
        tier: String,
    },
    Remove {
        tier: String,
        yes: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CleanCmd {
    List,
    Delete { keys: Vec<String>, yes: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ServerCmd {
    List,
    Switch {
        server: String,
        force_sync: bool,
        force: bool,
        cache_mode: Option<String>,
        yes: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConfigCmd {
    List,
    Get {
        key: String,
    },
    Set {
        pairs: Vec<(String, String)>,
        json: Option<String>,
    },
    Unset {
        key: String,
    },
    Reset {
        yes: bool,
        keep: Vec<String>,
    },
    Fonts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WallpaperCmd {
    Status,
    Set {
        path: String,
        kind: Option<String>,
    },
    Use {
        key: Option<String>,
        index: Option<usize>,
    },
    Source {
        source: String,
    },
    Remove {
        yes: bool,
    },
    Pack(PackCmd),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PackCmd {
    Status,
    Install,
    Remove { yes: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BackendCmd {
    Version,
    Ping,
    Update { yes: bool },
    Install { yes: bool },
    Doctor,
    Config(BackendConfigCmd),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BackendConfigCmd {
    List,
    Get { key: String },
    Set { key: String, value: String },
    Unset { key: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum KurobbsCmd {
    Login { token: Option<String> },
    Status,
    Daily { role: Option<String> },
    Sync { role: Option<String> },
    Icons { prune: bool, all: bool },
    SignIn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GachaCmd {
    Import { file: String },
    Url { url: String },
    Sync,
    Stats,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Parsed {
    Help,
    Version,
    Run(Global, Command),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    Usage,
    Runtime,
}

impl ErrorKind {
    pub(crate) fn code(self) -> u8 {
        match self {
            Self::Usage => 2,
            Self::Runtime => 1,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Usage => "usage",
            Self::Runtime => "runtime",
        }
    }
}

#[derive(Debug)]
pub(crate) struct CliError {
    pub(crate) kind: ErrorKind,
    pub(crate) message: String,
}

impl CliError {
    pub(crate) fn usage(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Usage,
            message: message.into(),
        }
    }

    pub(crate) fn runtime(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Runtime,
            message: message.into(),
        }
    }
}
