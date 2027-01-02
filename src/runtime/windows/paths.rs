use super::*;

pub fn data_home() -> PathBuf {
    crate::paths::data_base()
}

pub fn game_log_path() -> PathBuf {
    crate::paths::data_dir().join("logs").join("game.log")
}

pub fn prefix_dir(_settings: &AppSettings) -> PathBuf {
    crate::paths::data_dir()
}

pub fn game_exe(game_dir: &Path) -> PathBuf {
    game_dir
        .join("Client")
        .join("Binaries")
        .join("Win64")
        .join("Client-Win64-Shipping.exe")
}

fn path_extensions() -> Vec<String> {
    env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string())
        .split(';')
        .filter(|ext| !ext.trim().is_empty())
        .map(|ext| {
            let trimmed = ext.trim();
            if trimmed.starts_with('.') {
                trimmed.to_string()
            } else {
                format!(".{trimmed}")
            }
        })
        .collect()
}

fn candidate_names(name: &str) -> Vec<String> {
    let mut names = vec![name.to_string()];
    if Path::new(name).extension().is_none() {
        for ext in path_extensions() {
            names.push(format!("{name}{ext}"));
        }
    }
    names
}

pub(crate) fn find_in_path(name: &str) -> Option<PathBuf> {
    let names = candidate_names(name);
    if name.contains('/') || name.contains('\\') {
        for candidate in names {
            let path = PathBuf::from(candidate);
            if is_executable(&path) {
                return Some(path);
            }
        }
        return None;
    }
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for candidate in &names {
            let path = dir.join(candidate);
            if is_executable(&path) {
                return Some(path);
            }
        }
    }
    None
}
