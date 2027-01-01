use super::*;

pub(super) fn spawn_status(client: BackendClient, tx: Sender<UiMessage>, path: Option<PathBuf>) {
    thread::spawn(move || {
        let result = client.status(path.as_deref());
        let _ = tx.send(UiMessage::Status(result));
    });
}

pub(super) fn spawn_config(client: BackendClient, tx: Sender<UiMessage>) {
    thread::spawn(move || {
        let result = client.config_list();
        let _ = tx.send(UiMessage::Config(result));
    });
}

pub(super) fn spawn_game_log_tail(path: PathBuf, pid: u32, tx: Sender<UiMessage>) {
    thread::spawn(move || {
        let mut seen = HashSet::new();
        let mut offset = fs::metadata(&path)
            .map(|meta| meta.len().saturating_sub(16 * 1024))
            .unwrap_or(0);
        let mut dead_since: Option<Instant> = None;
        let mut carry = String::new();
        let deadline = Instant::now() + Duration::from_secs(30 * 60);
        loop {
            if let Ok(mut file) = fs::File::open(&path) {
                let len = file.metadata().map(|meta| meta.len()).unwrap_or(0);
                if len > offset {
                    if file.seek(SeekFrom::Start(offset)).is_ok() {
                        let mut buffer = Vec::new();
                        if file.read_to_end(&mut buffer).is_ok() {
                            offset += buffer.len() as u64;
                            carry.push_str(&String::from_utf8_lossy(&buffer));
                            while let Some(position) = carry.find('\n') {
                                let line = carry[..position].trim_end_matches('\r').to_string();
                                carry.drain(..=position);
                                if !line.trim().is_empty()
                                    && !game_log_is_noise(&line)
                                    && seen.insert(game_log_key(&line))
                                    && tx.send(UiMessage::GameLog(line)).is_err()
                                {
                                    return;
                                }
                            }
                        }
                    }
                }
            }
            let alive = Path::new("/proc").join(pid.to_string()).exists();
            if alive {
                dead_since = None;
            } else {
                let since = *dead_since.get_or_insert_with(Instant::now);
                if since.elapsed() > Duration::from_secs(1) {
                    break;
                }
            }
            if Instant::now() > deadline {
                break;
            }
            thread::sleep(Duration::from_millis(250));
        }
    });
}
