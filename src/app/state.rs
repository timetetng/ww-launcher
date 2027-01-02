use super::*;
use crate::home::StatsTab;

impl LauncherView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let specs = [
            ("night", "夜潮", "原创默认 · 月升", "wallpapers/night.png"),
            ("jade", "翠潮", "原创默认 · 汐林", "wallpapers/jade.png"),
            ("amber", "余晖", "原创默认 · 熔金", "wallpapers/amber.png"),
        ];
        let builtin_wallpapers: Vec<Wallpaper> = specs
            .iter()
            .map(|(key, title, subtitle, rel)| {
                let path = asset(rel);
                let palette = builtin_theme(key)
                    .map(|theme| palette_from_theme(&theme))
                    .unwrap_or_else(|| extract_palette(&path));
                Wallpaper {
                    key: (*key).to_string(),
                    title: (*title).to_string(),
                    subtitle: (*subtitle).to_string(),
                    path,
                    palette,
                    palette_ready: true,
                }
            })
            .collect();
        let settings = AppSettings::load();
        let _ = crate::stats::recover_stale(crate::stats::unix_now());
        let pending_download = transfer::load_pending();
        let resume_prompt_open = pending_download.is_some();
        let initial_key = settings.wallpaper.clone();
        let wallpaper_pack = wallpaper::status();
        let custom_images = wallpaper::collect_custom_images(
            settings.custom_wallpaper_kind.as_deref(),
            settings.custom_wallpaper_path.as_deref(),
        );
        let page = if settings.start_page == "install" {
            Page::Install
        } else {
            Page::Home
        };
        let initial_server = 0;
        let (ui_tx, ui_rx) = mpsc::channel();
        let (backend, backend_error) = match BackendClient::spawn(BackendConfig::default()) {
            Ok(client) => (Some(client), None),
            Err(error) => (None, Some(error.to_string())),
        };
        let status_busy = false;
        let text_input = cx.new(|cx| InputState::new(window, cx));
        let kurobbs_token_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("粘贴库街区 token")
                .masked(true)
        });
        let onboarding_input = cx.new(|cx| InputState::new(window, cx));
        let font_search = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&font_search, |_: &mut Self, _, _: &InputEvent, cx| {
            cx.notify();
        })
        .detach();
        cx.subscribe(
            &onboarding_input,
            |this: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.onboarding.use_picked = false;
                    cx.notify();
                }
            },
        )
        .detach();
        let slider_brightness = cx.new(|_| {
            SliderState::new()
                .min(20.)
                .max(100.)
                .step(1.)
                .default_value(settings.background_brightness as f32)
        });
        let slider_blur = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(24.)
                .step(2.)
                .default_value(settings.background_blur as f32)
        });
        let slider_glass = cx.new(|_| {
            SliderState::new()
                .min(30.)
                .max(100.)
                .step(1.)
                .default_value(settings.glass_opacity as f32)
        });
        let slider_speed = cx.new(|_| {
            SliderState::new()
                .min(50.)
                .max(200.)
                .step(5.)
                .default_value(settings.tab_animation_speed as f32)
        });
        cx.subscribe(
            &slider_brightness,
            |this: &mut Self, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    this.settings.background_brightness = value.start().round() as u8;
                    cx.notify();
                }
                SliderEvent::Release(value) => {
                    this.settings.background_brightness = value.start().round() as u8;
                    if let Err(error) = this.settings.save() {
                        this.notify_error(error);
                    }
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe(
            &slider_blur,
            |this: &mut Self, _, event: &SliderEvent, cx| {
                if let SliderEvent::Release(value) = event {
                    this.settings.background_blur = value.start().round() as u8;
                    if let Err(error) = this.settings.save() {
                        this.notify_error(error);
                    }
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe(
            &slider_glass,
            |this: &mut Self, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    this.settings.glass_opacity = value.start().round() as u8;
                    cx.notify();
                }
                SliderEvent::Release(value) => {
                    this.settings.glass_opacity = value.start().round() as u8;
                    if let Err(error) = this.settings.save() {
                        this.notify_error(error);
                    }
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe(
            &slider_speed,
            |this: &mut Self, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    this.settings.tab_animation_speed = value.start().round() as u8;
                    cx.notify();
                }
                SliderEvent::Release(value) => {
                    this.settings.tab_animation_speed = value.start().round() as u8;
                    if let Err(error) = this.settings.save() {
                        this.notify_error(error);
                    }
                    cx.notify();
                }
            },
        )
        .detach();
        let settings_tab = SettingsTab::Appearance;
        sync_fonts(&settings);
        let (kurobbs_config, kurobbs_config_error) = match ww_launcher::kurobbs::config::load_config(
            &ww_launcher::kurobbs::config::config_path(&crate::model::settings_path()),
        ) {
            Ok(config) => (config, None),
            Err(error) => (None, Some(error)),
        };

        let builtin_count = builtin_wallpapers.len();
        let mut view = Self {
            wallpapers: builtin_wallpapers.clone(),
            builtin_wallpapers,
            wallpaper_pack,
            custom_images,
            palette_cache: HashMap::new(),
            wallpaper_busy: false,
            wallpaper_progress: None,
            wallpaper_pick_busy: false,
            wallpaper_cancel: Arc::new(AtomicBool::new(false)),
            order: (0..builtin_count).collect(),
            order_pos: 0,
            current: 0,
            paused: false,
            idle_secs: 0,
            servers: crate::model::SERVERS
                .iter()
                .map(|server| Server {
                    key: server.key,
                    name: server.name,
                    version: "—".into(),
                    color: Hsla::from(rgba(server.color)),
                })
                .collect(),
            selected_server: initial_server,
            download_server: initial_server,
            download_tier: 1,
            tier_index: 0,
            tier_open: false,
            nav_menu_open: false,
            page,
            previous_page: None,
            page_anim_seq: 0,
            previous_settings_tab: None,
            settings_tab_anim_seq: 0,
            bezier_drag: None,
            bezier_chart_rect: Rc::new(Cell::new((0.0, 0.0, 0.0, 0.0))),
            system_fonts: Vec::new(),
            settings_tab,
            settings,
            settings_dirty: false,
            backend,
            backend_error,
            status: None,
            config: None,
            resources: None,
            setup: None,
            clean_categories: None,
            stats: None,
            stats_tab: StatsTab::Gacha,
            stats_abyss_difficulty: String::new(),
            stats_abyss_open: false,
            stats_icons_busy: false,
            icons_full_busy: false,
            icons_progress: None,
            icons_summary: None,
            icons_result: None,
            stats_busy: false,
            stats_reload_pending: false,
            stats_sync_busy: false,
            stats_sign_in_busy: false,
            last_kurobbs_sync_attempt: None,
            pending_kurobbs_auto_sync: false,
            kurobbs_login: KurobbsLoginState {
                config: kurobbs_config,
                config_error: kurobbs_config_error,
                ..Default::default()
            },
            kurobbs_token_input,
            gacha_sync_busy: false,
            gacha_pick_busy: false,
            gacha_message: None,
            last_gacha_auto_sync: None,
            selected_clean: Vec::new(),
            log_lookup: None,
            status_busy,
            config_busy: false,
            resources_busy: false,
            setup_busy: false,
            clean_busy: false,
            log_busy: false,
            config_mutating: false,
            setup_running: false,
            launching: false,
            game_running: false,
            stopping_game: false,
            game_launch_started: None,
            checkout_busy: false,
            checkout_target: None,
            game_job: None,
            game_job_kind: None,
            incremental_busy: None,
            resume_busy: false,
            pending_download,
            resume_prompt_open,
            last_checkpoint_save: None,
            update_plan: UpdatePlan::default(),
            plan_identity: String::new(),
            plan_auto_apply_attempted: false,
            plan_dismissed: false,
            last_plan_check: None,
            tool_updating: false,
            update_check: None,
            update_check_busy: false,
            manual_update_check: false,
            last_update_check: None,
            launcher_update_busy: false,
            launcher_update: None,
            tier_busy: None,
            modal: Modal::None,
            onboarding: OnboardingState::default(),
            onboarding_dismissed: false,
            onboarding_input,
            backend_install_running: false,
            backend_install_cancel: Arc::new(AtomicBool::new(false)),
            onboarding_pick_busy: false,
            setup_cancel: Arc::new(AtomicBool::new(false)),
            text_input,
            font_search,
            slider_brightness,
            slider_blur,
            slider_glass,
            slider_speed,
            ui_tx,
            last_log: None,
            logs: VecDeque::new(),
            activity_error: false,
            activity_visible_until: None,
            activity_leaving_until: None,
            activity_hidden: false,
            activity_anim_seq: 0,
            cancel_requested: false,
            progress: None,
            progress_tasks: HashMap::new(),
            progress_seen_overall: false,
            progress_seq: 0,
            wave_phase: 0.0,
            toast: None,
            toast_seq: 0,
            confirm_remember: false,
        };
        view.rebuild_wallpaper_pool(initial_key.as_deref());

        if let Some(error) = view.backend_error.clone() {
            view.push_log("ww-manager", "error", format!("后端启动失败：{error}"));
        }
        if view.backend.is_some() {
            view.refresh_status(cx);
            view.refresh_config(cx);
            if page == Page::Install {
                view.refresh_resources(cx);
            }
            if page == Page::Clean && view.effective_path().is_some() {
                view.refresh_clean(cx);
            }
        }
        if page == Page::Home {
            view.refresh_stats(cx);
        }
        view.auto_sync_gacha(cx);
        view.auto_sign_in_on_startup(cx);
        view.auto_sync_kurobbs_on_startup(cx);
        view.refresh_setup(cx);
        view.check_updates(cx);
        view.maybe_open_onboarding(window, cx);

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BACKEND_POLL_INTERVAL).await;
                let keep_going = this.update(cx, |this, cx| {
                    let mut dirty = false;
                    for message in ui_rx.try_iter() {
                        this.apply_ui_message(message, cx);
                        dirty = true;
                    }
                    if let Some(backend) = &this.backend {
                        for event in backend.drain_events() {
                            this.apply_backend_event(event);
                            dirty = true;
                        }
                        if !this.update_check_busy
                            && this
                                .last_update_check
                                .is_none_or(|last| last.elapsed() >= UPDATE_CHECK_INTERVAL)
                        {
                            this.check_updates(cx);
                        }
                    }
                    if this
                        .last_plan_check
                        .is_none_or(|last| last.elapsed() >= Duration::from_secs(1))
                    {
                        this.last_plan_check = Some(Instant::now());
                        if this.refresh_update_plan_state() {
                            dirty = true;
                        }
                    }
                    if this.update_plan.available
                        && this.update_plan.ready
                        && !this.plan_is_predownload()
                        && !this.plan_auto_apply_attempted
                        && this.backend.is_some()
                        && this.status.is_some()
                        && this.pending_download.is_none()
                        && !this.game_running
                        && !this.launching
                        && !this.stopping_game
                        && !this.setup_running
                        && !this.wallpaper_busy
                        && !this.clean_busy
                        && !this.checkout_busy
                        && !this.resume_busy
                        && this.tier_busy.is_none()
                        && this.game_job.is_none()
                        && this.incremental_busy.is_none()
                    {
                        this.plan_auto_apply_attempted = true;
                        this.install_ready_plan(cx);
                        dirty = true;
                    }
                    if let Some(toast) = &this.toast
                        && Instant::now() >= toast.expires
                    {
                        this.toast = None;
                        dirty = true;
                    }
                    if !this.logs.is_empty() {
                        if this.activity_engaged() {
                            if this.activity_visible_until.take().is_some()
                                || this.activity_leaving_until.take().is_some()
                            {
                                dirty = true;
                            }
                        } else if this.activity_error {
                            this.activity_visible_until = None;
                            this.activity_leaving_until = None;
                        } else {
                            let deadline = *this
                                .activity_visible_until
                                .get_or_insert_with(|| Instant::now() + ACTIVITY_LINGER);
                            if Instant::now() >= deadline {
                                let leave = if let Some(leave) = this.activity_leaving_until {
                                    leave
                                } else {
                                    let leave = Instant::now() + Duration::from_millis(360);
                                    this.activity_leaving_until = Some(leave);
                                    this.activity_anim_seq = this.activity_anim_seq.wrapping_add(1);
                                    dirty = true;
                                    leave
                                };
                                if Instant::now() >= leave {
                                    this.logs.clear();
                                    this.activity_visible_until = None;
                                    this.activity_leaving_until = None;
                                    this.activity_hidden = true;
                                    this.activity_anim_seq = this.activity_anim_seq.wrapping_add(1);
                                    dirty = true;
                                }
                            }
                        }
                    }
                    if dirty {
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let keep_going = this.update(cx, |this, cx| {
                    let mut dirty = false;
                    if this.settings.auto_rotate && !this.paused && this.modal_is_none() {
                        this.idle_secs += 1;
                        if this.idle_secs >= this.settings.rotate_secs.clamp(5, 300) {
                            this.step_wallpaper(1);
                            this.idle_secs = 0;
                            dirty = true;
                        }
                    } else {
                        this.idle_secs = 0;
                    }
                    let path = this.effective_path();
                    let was_running = this.game_running;
                    let running = path
                        .as_ref()
                        .is_some_and(|path| runtime::game_running(path, &this.settings));
                    if running != this.game_running {
                        this.game_running = running;
                        dirty = true;
                    }
                    if running {
                        crate::stats::heartbeat(crate::stats::unix_now());
                        if !this.gacha_sync_busy
                            && this
                                .last_gacha_auto_sync
                                .is_none_or(|last| last.elapsed() >= Duration::from_secs(15))
                        {
                            this.auto_sync_gacha(cx);
                            dirty = true;
                        }
                    } else if was_running && !this.launching {
                        crate::stats::finish_session_clean(crate::stats::unix_now());
                    }
                    let stamina_active =
                        this.page == Page::Home || matches!(this.modal, Modal::Stamina);
                    if stamina_active && this.home_stamina_tick_needed() {
                        dirty = true;
                    }
                    if was_running
                        && !running
                        && !this.stopping_game
                        && !this.launching
                        && let Some(path) = path
                        && runtime::take_restart_lock(&path)
                    {
                        this.push_log("launcher", "info", "检测到热补丁重启标记，正在重新启动游戏");
                        this.launch_game(cx);
                        dirty = true;
                    }
                    if running {
                        if this.launching {
                            this.launching = false;
                            this.game_launch_started = None;
                            dirty = true;
                        }
                    } else if this.launching
                        && this
                            .game_launch_started
                            .is_some_and(|started| started.elapsed() > Duration::from_secs(25))
                    {
                        this.launching = false;
                        this.game_launch_started = None;
                        this.push_log("launcher", "warning", "未检测到游戏主进程，请查看运行日志");
                        dirty = true;
                    }
                    if dirty {
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(WAVE_INTERVAL).await;
                let keep_going = this.update(cx, |this, cx| {
                    if this.wave_active() {
                        this.wave_phase = (this.wave_phase + 0.022) % 1.0;
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        view
    }

    pub fn palette(&self) -> Palette {
        let base = if self.settings.theme_mode == "custom" {
            parse_hex_color(&self.settings.theme_color)
                .map(palette_from_rgb)
                .unwrap_or_else(|| self.wallpapers[self.current].palette)
        } else {
            self.wallpapers[self.current].palette
        };
        base.with_glass(self.settings.glass_opacity)
    }

    pub fn modal_is_none(&self) -> bool {
        matches!(self.modal, Modal::None)
    }

    pub fn current_wallpaper_key(&self) -> Option<String> {
        self.wallpapers.get(self.current).map(|w| w.key.clone())
    }

    pub(super) fn compose_wallpapers(&self) -> Vec<Wallpaper> {
        if self.settings.wallpaper_source == "custom" && !self.custom_images.is_empty() {
            return self
                .custom_images
                .iter()
                .map(|image| {
                    let key = format!("custom:{}", image.path.display());
                    let palette = self
                        .palette_cache
                        .get(&key)
                        .copied()
                        .unwrap_or_else(fallback_palette);
                    let title = image
                        .path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .filter(|stem| !stem.is_empty())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| image.name.clone());
                    let palette_ready = self.palette_cache.contains_key(&key);
                    Wallpaper {
                        key,
                        title,
                        subtitle: "自定义背景".into(),
                        path: image.path.clone(),
                        palette,
                        palette_ready,
                    }
                })
                .collect();
        }
        if let Some(items) = crate::ops::installed_wallpaper_pack_items(&self.wallpaper_pack) {
            return items
                .into_iter()
                .map(|item| {
                    let palette = item.theme.as_ref().map(palette_from_theme);
                    Wallpaper {
                        key: format!("pack:{}", item.id),
                        title: item.title.clone(),
                        subtitle: item.tab.clone(),
                        path: item.path.clone(),
                        palette: palette.unwrap_or_else(fallback_palette),
                        palette_ready: item.theme.is_some(),
                    }
                })
                .collect();
        }
        self.builtin_wallpapers.clone()
    }

    pub(crate) fn rebuild_wallpaper_pool(&mut self, preferred: Option<&str>) {
        if self.settings.wallpaper_source == "custom" && self.custom_images.is_empty() {
            self.settings.wallpaper_source = "official".into();
            self.settings.wallpaper = None;
            let _ = self.settings.save();
        }
        let preferred = preferred
            .map(ToString::to_string)
            .or_else(|| self.settings.wallpaper.clone());
        let pool = self.compose_wallpapers();
        let current = preferred
            .as_deref()
            .and_then(|key| pool.iter().position(|wallpaper| wallpaper.key == key))
            .unwrap_or(0);
        self.wallpapers = pool;
        self.order = (0..self.wallpapers.len()).collect();
        self.current = current.min(self.wallpapers.len().saturating_sub(1));
        self.order_pos = self.current;
        self.idle_secs = 0;
        self.settings.wallpaper = self.wallpapers.get(self.current).map(|w| w.key.clone());
        let _ = self.settings.save();
        self.ensure_current_palette();
    }

    pub(super) fn ensure_current_palette(&mut self) {
        let Some(wallpaper) = self.wallpapers.get(self.current) else {
            return;
        };
        if wallpaper.palette_ready {
            return;
        }
        let key = wallpaper.key.clone();
        let path = wallpaper.path.clone();
        let palette = if let Some(palette) = self.palette_cache.get(&key).copied() {
            palette
        } else {
            let palette = extract_palette(&path);
            self.palette_cache.insert(key.clone(), palette);
            palette
        };
        if let Some(wallpaper) = self.wallpapers.get_mut(self.current) {
            wallpaper.palette = palette;
            wallpaper.palette_ready = true;
        }
    }

    pub(super) fn apply_custom_wallpaper(
        &mut self,
        kind: &str,
        raw: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (next, images) = crate::ops::prepare_custom_wallpaper(&self.settings, kind, raw)?;
        next.save()?;
        self.settings = next;
        self.custom_images = images;
        self.rebuild_wallpaper_pool(None);
        let message = if kind == "directory" {
            format!(
                "已选择自定义背景目录（{} 张图片）",
                self.custom_images.len()
            )
        } else if let Some(image) = self.custom_images.first() {
            format!("已选择自定义背景图片：{}", image.name)
        } else {
            "已选择自定义背景图片".to_string()
        };
        self.notify_ok(message);
        cx.notify();
        Ok(())
    }

    pub fn apply_custom_wallpaper_path(
        &mut self,
        raw: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let resolved = wallpaper::resolve_user_path(raw);
        let path =
            fs::canonicalize(&resolved).map_err(|_| "找不到选择的图片或目录。".to_string())?;
        let kind = if path.is_dir() { "directory" } else { "file" };
        self.apply_custom_wallpaper(kind, &path.to_string_lossy(), cx)
    }
}
