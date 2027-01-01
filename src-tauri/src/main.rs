#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use sift::{
    engine::Engine,
    guard, lab,
    model::*,
    model_install::{self, Installer, Source},
    reader,
};
use std::{
    collections::HashSet,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager,
};
use tauri_plugin_autostart::ManagerExt;
struct Session {
    engine: Engine,
    data: PathBuf,
    allowed: HashSet<String>,
}
impl Session {
    fn new(engine: Engine, data: PathBuf) -> Self {
        let mut session = Self {
            engine,
            data,
            allowed: HashSet::new(),
        };
        session.refresh();
        session
    }
    fn refresh(&mut self) {
        self.engine.managed_vision = Some(model_install::destination(&self.data));
        self.allowed.clear();
        for p in &self.engine.places {
            if p.available {
                self.allowed.insert(key(&p.path));
            }
        }
        if let Some(a) = self.engine.active.as_ref() {
            self.allowed.extend(a.config.sources.iter().map(|p| key(p)));
            self.allowed
                .extend(a.config.routes.iter().map(|p| key(&p.root)));
            self.allowed
                .extend(a.config.topics.iter().map(|t| key(&t.root)));
        }
        if let Ok(Some(d)) = self.engine.db.get::<Draft>("draft") {
            self.allowed.extend(d.config.sources.iter().map(|p| key(p)));
            self.allowed
                .extend(d.config.routes.iter().map(|r| key(&r.root)));
            self.allowed
                .extend(d.config.topics.iter().map(|r| key(&r.root)));
        }
    }
    fn permitted(&self, c: &Config) -> Result<()> {
        for p in c
            .sources
            .iter()
            .chain(c.routes.iter().filter(|r| r.enabled).map(|r| &r.root))
            .chain(c.topics.iter().filter(|t| t.enabled).map(|t| &t.root))
        {
            ensure!(
                self.allowed.contains(&key(p)),
                "请用系统文件夹选择器授权一个位置"
            );
            if self.engine.lab.is_none() {
                ensure!(
                    !child_of(p, &self.data) && !child_of(&self.data, p),
                    "应用数据区域受保护，请另选位置"
                );
            }
        }
        Ok(())
    }
}
#[derive(Clone)]
struct Controls {
    models: Arc<Installer>,
    home: Arc<PathBuf>,
    session: Arc<Mutex<Session>>,
    signals: Arc<Mutex<(Arc<AtomicBool>, Arc<AtomicBool>)>>,
    hide: Arc<AtomicBool>,
}
impl Controls {
    fn current_model(&self) -> Result<PathBuf> {
        self.session
            .lock()
            .map_err(|_| anyhow::anyhow!("本地会话不可用"))?
            .engine
            .vision_dir()?
            .context("未找到本地增强包")
    }
    fn quit(&self, app: &AppHandle) {
        self.interrupt(true);
        self.models.pause();
        if !self.models.status().busy {
            app.exit(0);
            return;
        }
        // Let the worker release files and remove its own staging area. The
        // request runs outside the UI thread. WinHTTP has finite read timeouts.
        let models = self.models.clone();
        let app = app.clone();
        std::thread::spawn(move || {
            while models.status().busy {
                std::thread::sleep(Duration::from_millis(80));
            }
            app.exit(0);
        });
    }
    fn sync(&self, engine: &Engine) {
        if let Ok(mut s) = self.signals.lock() {
            *s = (engine.stop.clone(), engine.cancel.clone())
        }
        self.hide.store(
            engine.active.as_ref().is_some_and(|a| a.config.tray),
            Ordering::Release,
        );
    }
    fn interrupt(&self, paused: bool) {
        if let Ok(s) = self.signals.lock() {
            if paused {
                s.0.store(true, Ordering::Release)
            }
            s.1.store(true, Ordering::Release);
        }
    }
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Op {
    State,
    Notices,
    Pick,
    InstallVision {
        source: Source,
    },
    VisionProgress,
    OpenVisionFolder,
    PauseVision,
    ClearVisionCache,
    VisionLink {
        link: ModelLink,
    },
    DeepReview {
        id: String,
    },
    SaveDraft {
        draft: Draft,
    },
    DiscardDraft,
    Habits,
    ForgetHabit {
        id: String,
    },
    Discover {
        config: Config,
    },
    Trial {
        config: Config,
        limit: usize,
    },
    Activate {
        config: Config,
        token: String,
        confirmed: Vec<bool>,
    },
    Scan {
        limit: usize,
    },
    RefreshInbox {
        limit: usize,
    },
    InspectDir {
        id: String,
        target: PathBuf,
        folder: String,
    },
    Customize {
        choice: Choice,
    },
    Commit {
        ids: Vec<String>,
        directory: bool,
    },
    Undo {
        ids: Vec<String>,
    },
    Keep {
        ids: Vec<String>,
        hold: bool,
    },
    Pause {
        paused: bool,
    },
    Cancel,
    Recheck {
        id: String,
    },
    Preview {
        id: String,
        version: String,
        lease: String,
    },
    ReleasePreview {
        id: String,
        version: String,
        lease: String,
    },
    Locate {
        id: String,
        history: bool,
    },
    OpenPlace {
        path: PathBuf,
    },
    Recycle,
    EnterLab,
    LeaveLab,
    Inject,
    ClearNotices,
    CompareCopies {
        token: String,
    },
    ConfirmExisting {
        ids: Vec<String>,
    },
    IndexControl {
        action: String,
        #[serde(default)]
        token: String,
    },
    AutoStart {
        enabled: bool,
    },
    Exit,
    Preference {
        key: String,
        value: bool,
    },
    Guide {
        action: String,
    },
}
fn explorer(path: &Path, select: bool) -> Result<()> {
    let windows = std::env::var_os("WINDIR").context("找不到 Windows 目录")?;
    let mut cmd = Command::new(PathBuf::from(windows).join("explorer.exe"));
    if select {
        cmd.arg("/select,");
    }
    cmd.arg(path).creation_flags(0x08000000).spawn()?;
    Ok(())
}
fn go_home(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        #[cfg(debug_assertions)]
        if std::env::var_os("SIFT_TEST_HOME").is_some() {
            let _ = w.set_skip_taskbar(true);
            let _ = w.set_position(tauri::PhysicalPosition::new(-29000, -29000));
            let _ = w.show();
            return;
        }
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
fn personal(data: &Path) -> Result<Engine> {
    let engine = Engine::open(&data.join("sift.sqlite3"), None)?;
    #[cfg(debug_assertions)]
    if std::env::var_os("SIFT_TEST_HOME").is_some() {
        let mut mock = engine;
        let folders = data.parent().context("无效测试目录")?.join("模拟用户");
        lab::init_dirs(&folders)?;
        mock.places = places(Some(&folders));
        return Ok(mock);
    }
    Ok(engine)
}
fn batch_emitter(app: &AppHandle) -> impl FnMut(BatchProgress) + '_ {
    let mut last = std::time::Instant::now();
    move |p| {
        if p.processed == 0
            || p.processed == p.total
            || last.elapsed() >= Duration::from_millis(100)
        {
            let _ = app.emit("sift-batch", p);
            last = std::time::Instant::now();
        }
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum ModelLink {
    Upstream,
    Weights,
    Quantized,
    Runtime,
    Sift,
}
impl ModelLink {
    fn url(&self) -> &'static str {
        match self {
            Self::Upstream => "https://github.com/zai-org/GLM-OCR",
            Self::Weights => "https://huggingface.co/zai-org/GLM-OCR",
            Self::Quantized => "https://huggingface.co/ggml-org/GLM-OCR-GGUF/tree/65a42de1148dbed2297e922b5dbc7d9b70c36578",
            Self::Runtime => "https://github.com/ggml-org/llama.cpp/tree/b13793",
            Self::Sift => "https://github.com/zep4yrs/sift/blob/v1.0.0/scripts/vision.cpp",
        }
    }
}
fn pick_model(source: Source) -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if std::env::var_os("SIFT_TEST_HOME").is_some() && source == Source::Local {
        if let Some(path) = std::env::var_os("SIFT_TEST_MODEL_ZIP") {
            return Some(path.into());
        }
    }
    if source == Source::Local {
        rfd::FileDialog::new()
            .set_title("导入拾序 GLM-OCR 增强包")
            .add_filter("ZIP 压缩包", &["zip"])
            .pick_file()
    } else {
        rfd::FileDialog::new()
            .set_title("选择完整的 Sift-GLM-OCR 增强包目录")
            .pick_folder()
    }
}
fn dispatch(app: &AppHandle, ctl: &Controls, req: Op) -> Result<Value> {
    match &req {
        Op::Cancel => {
            ctl.interrupt(false);
            return Ok(json!(true));
        }
        Op::Pause { paused: true } => ctl.interrupt(true),
        Op::Exit => {
            ctl.quit(app);
            return Ok(Value::Null);
        }
        Op::Recycle => {
            explorer(Path::new("shell:RecycleBinFolder"), false)?;
            return Ok(Value::Null);
        }
        Op::OpenVisionFolder => {
            let path = ctl.current_model()?;
            let _dirs = guard::HeldDirs::lock(&guard::folders(&path, false)?.0)?;
            explorer(&path, false)?;
            return Ok(Value::Null);
        }
        Op::VisionProgress => return Ok(json!(ctl.models.status())),
        Op::PauseVision => {
            ctl.models.pause();
            return Ok(json!(ctl.models.status()));
        }
        Op::ClearVisionCache => {
            ctl.models.clear(&ctl.home)?;
            return Ok(json!(ctl.models.status()));
        }
        Op::VisionLink { link } => {
            explorer(Path::new(link.url()), false)?;
            return Ok(Value::Null);
        }
        Op::InstallVision { source } => {
            let choice = if *source == Source::Current {
                Some(ctl.current_model()?)
            } else if matches!(source, Source::Local | Source::Folder) {
                let Some(path) = pick_model(*source) else {
                    return Ok(json!(false));
                };
                Some(path)
            } else {
                None
            };
            // Long downloads, extraction and verification never hold the organizer lock.
            ctl.models
                .install(&ctl.home, *source, choice.as_deref(), |verified| {
                    let mut s = ctl
                        .session
                        .lock()
                        .map_err(|_| anyhow::anyhow!("本地会话不可用"))?;
                    s.engine.db.set("vision", &verified)?;
                    s.engine.revision += 1;
                    Ok(())
                })?;
            let _ = app.emit("sift-change", ());
            return Ok(json!(ctl.models.status().phase_ready()));
        }
        Op::Preview { id, version, lease } => {
            // Reading and rendering run outside the session lock. The engine
            // re-validates permission, plan version and file identity both
            // before the read and again before the result is released.
            let job = {
                let mut session = ctl
                    .session
                    .lock()
                    .map_err(|_| anyhow::anyhow!("本地会话不可用"))?;
                session.engine.preview_begin(id, version, lease)?
            };
            let outcome = reader::preview(&job.path, &job.stamp, Some(&job.cancel));
            let result = {
                let mut session = ctl
                    .session
                    .lock()
                    .map_err(|_| anyhow::anyhow!("本地会话不可用"))?;
                session.engine.preview_finish(&job, outcome)?
            };
            return Ok(json!(result));
        }
        Op::ReleasePreview { id, version, lease } => {
            let mut session = ctl
                .session
                .lock()
                .map_err(|_| anyhow::anyhow!("本地会话不可用"))?;
            session.engine.preview_release(id, version, lease);
            return Ok(json!(true));
        }
        Op::Pick => {
            let path = rfd::FileDialog::new()
                .set_title("选择一个本地文件夹")
                .pick_folder();
            if let Some(p) = &path {
                guard::folders(p, false)?;
                let mut s = ctl
                    .session
                    .lock()
                    .map_err(|_| anyhow::anyhow!("本地会话不可用"))?;
                if let Some(lab) = &s.engine.lab {
                    ensure!(child_of(p, lab), "体验区不会接触个人文件夹")
                }
                s.allowed.insert(key(p));
            }
            return Ok(json!(path));
        }
        _ => {}
    }
    let mut s = ctl
        .session
        .lock()
        .map_err(|_| anyhow::anyhow!("本地会话无法使用，请重启应用"))?;
    match req {
        Op::Notices => {
            return Ok(json!(concat!(
                include_str!("../../NOTICE.txt"),
                "\n\n",
                include_str!("../../LICENSE"),
                "\n\n",
                include_str!("../THIRD-PARTY.txt")
            )))
        }
        Op::State => {
            let mut snapshot = serde_json::to_value(s.engine.state()?)?;
            snapshot["build"] = json!({
                "version": env!("CARGO_PKG_VERSION"),
                "revision": option_env!("SIFT_BUILD_REVISION"),
                "debug": cfg!(debug_assertions),
                "arch": std::env::consts::ARCH,
                "edition": match (cfg!(feature = "paddle"), cfg!(feature = "semantic")) {
                    (true, true) => "standard",
                    (false, false) => "lite",
                    _ => "custom",
                },
            });
            snapshot["vision"] = json!(s.engine.vision_dir()?.is_some());
            snapshot["autoStart"] = json!(app.autolaunch().is_enabled().unwrap_or(false));
            return Ok(snapshot);
        }
        Op::EnterLab => {
            ensure!(s.engine.lab.is_none(), "已在独立体验区");
            let dir = s.data.join("体验区");
            let engine = lab::create(&dir)?;
            s.engine = engine;
            s.refresh();
        }
        Op::Guide { action } => {
            return Ok(json!(s.engine.guide_action(&action)?));
        }
        Op::LeaveLab => {
            ensure!(s.engine.lab.is_some(), "当前不在体验区");
            let engine = personal(&s.data)?;
            s.engine = engine;
            s.refresh();
        }
        Op::Habits => return Ok(json!(s.engine.habits()?)),
        Op::ForgetHabit { id } => s.engine.forget_habit(&id)?,
        Op::Inject => lab::inject(&mut s.engine)?,
        Op::IndexControl { action, token } => {
            return Ok(json!(s.engine.index_control(&action, &token)?))
        }
        Op::CompareCopies { token } => return Ok(json!(s.engine.compare_copies(&token)?)),
        Op::ConfirmExisting { ids } => return Ok(json!(s.engine.confirm_existing(&ids)?)),
        Op::ClearNotices => s.engine.clear_notices(),
        Op::Preference { key, value } => {
            let mut a = s.engine.active.clone().context("请先完成设置")?;
            match key.as_str() {
                "tray" => a.config.tray = value,
                "reduceMotion" => a.config.reduce_motion = value,
                _ => anyhow::bail!("未知偏好"),
            }
            s.engine.db.set("active", &a)?;
            s.engine.active = Some(a);
            s.engine.revision += 1;
        }
        Op::SaveDraft { draft } => {
            s.permitted(&draft.config)?;
            s.engine.save_draft(draft)?;
            return Ok(Value::Null);
        }
        Op::DiscardDraft => s.engine.discard_draft()?,
        Op::Discover { config } => {
            s.permitted(&config)?;
            return Ok(json!(s.engine.discover(config)?));
        }
        Op::Trial { config, limit } => {
            s.permitted(&config)?;
            return Ok(json!(s.engine.trial(config, limit)?));
        }
        Op::Activate {
            config,
            token,
            confirmed,
        } => {
            s.permitted(&config)?;
            s.engine.activate(config, &token, &confirmed)?;
            s.refresh();
        }
        Op::Pause { paused } => s.engine.pause(paused)?,
        Op::Scan { limit } => return Ok(json!(s.engine.scan(limit)?)),
        Op::DeepReview { id } => return Ok(json!(s.engine.deep_review(&id)?)),
        Op::RefreshInbox { limit } => s.engine.refresh_inbox(limit)?,
        Op::InspectDir { id, target, folder } => {
            return Ok(json!(s.engine.inspect_dir(&id, target, folder)?))
        }
        Op::Customize { choice } => return Ok(json!(s.engine.customize(&choice)?)),
        Op::Commit { ids, directory } => {
            return Ok(json!(s.engine.commit_with_progress(
                &ids,
                directory,
                batch_emitter(app)
            )?))
        }
        Op::Undo { ids } => {
            return Ok(json!(s
                .engine
                .undo_with_progress(&ids, batch_emitter(app))?))
        }
        Op::Keep { ids, hold } => s.engine.keep(&ids, hold)?,
        Op::Recheck { id } => return Ok(json!(s.engine.recheck(&id)?)),
        Op::Locate { id, history } => {
            let p = s.engine.locate(&id, history)?;
            explorer(&p, true)?;
            return Ok(Value::Null);
        }
        Op::OpenPlace { path } => {
            ensure!(s.allowed.contains(&key(&path)), "请选择已授权位置");
            guard::folders(&path, false)?;
            explorer(&path, false)?;
            return Ok(Value::Null);
        }
        Op::AutoStart { enabled } => {
            ensure!(
                s.engine.lab.is_none() && s.engine.active.is_some(),
                "请先完成个人设置"
            );
            if enabled {
                app.autolaunch().enable()?
            } else {
                app.autolaunch().disable()?
            }
        }
        Op::Exit
        | Op::Recycle
        | Op::Cancel
        | Op::Pick
        | Op::InstallVision { .. }
        | Op::VisionProgress
        | Op::OpenVisionFolder
        | Op::PauseVision
        | Op::ClearVisionCache
        | Op::VisionLink { .. }
        | Op::Preview { .. }
        | Op::ReleasePreview { .. } => unreachable!(),
    }
    ctl.sync(&s.engine);
    Ok(Value::Null)
}
#[tauri::command]
async fn request(
    app: AppHandle,
    ctl: tauri::State<'_, Controls>,
    req: Op,
) -> Result<Value, String> {
    let ctl = ctl.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        dispatch(&app, &ctl, req).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}
fn tray(app: &AppHandle, ctl: Controls) -> Result<()> {
    let entry = MenuItem::with_id(app, "open", "打开 拾序 · Sift", true, None::<&str>)?;
    let last = MenuItem::with_id(app, "recent", "定位最近归档", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "暂停 / 恢复整理", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let exit = MenuItem::with_id(app, "quit", "退出 拾序 · Sift", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&entry, &last, &pause, &sep, &exit])?;
    let icon = app.default_window_icon().context("应用图标不可用")?.clone();
    TrayIconBuilder::with_id("sift-tray")
        .icon(icon)
        .tooltip("拾序 · Sift · 本机归档")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|t, e| {
            if matches!(
                e,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                go_home(t.app_handle());
            }
        })
        .on_menu_event(move |app, event| {
            let ctl = ctl.clone();
            match event.id.as_ref() {
                "quit" => ctl.quit(app),
                "open" => go_home(app),
                "pause" | "recent" => {
                    let app = app.clone();
                    let pause = event.id.as_ref() == "pause";
                    std::thread::spawn(move || {
                        if pause {
                            ctl.interrupt(true)
                        }
                        if let Ok(mut s) = ctl.session.lock() {
                            if s.engine.active.is_none() {
                                go_home(&app);
                                return;
                            }
                            if pause {
                                let next = !s.engine.paused;
                                if let Err(e) = s.engine.pause(next) {
                                    s.engine.notice(e.to_string());
                                }
                            } else {
                                let path = s
                                    .engine
                                    .db
                                    .records(false)
                                    .ok()
                                    .and_then(|rr| {
                                        rr.into_iter().find(|r| r.entry.status == "moved")
                                    })
                                    .and_then(|r| s.engine.locate(&r.entry.id, true).ok());
                                if let Some(p) = path {
                                    let _ = explorer(&p, true);
                                } else {
                                    go_home(&app);
                                }
                            }
                        }
                        let _ = app.emit("sift-change", ());
                    });
                }
                _ => {}
            }
        })
        .build(app)?;
    Ok(())
}
fn run() -> Result<()> {
    let builder = tauri::Builder::default();
    // A disposable UI test must never redirect its launch to a user's running instance.
    #[cfg(debug_assertions)]
    let isolated = std::env::var_os("SIFT_TEST_HOME").is_some();
    #[cfg(not(debug_assertions))]
    let isolated = false;
    let builder = if isolated {
        builder
    } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, _, _| go_home(app)))
    };
    builder
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--background")
                .build(),
        )
        .invoke_handler(tauri::generate_handler![request])
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                if let Some(c) = w.try_state::<Controls>() {
                    if c.hide.load(Ordering::Acquire) {
                        api.prevent_close();
                        let _ = w.hide();
                    } else if c.models.status().busy {
                        api.prevent_close();
                        c.quit(w.app_handle());
                    } else {
                        c.interrupt(true);
                    }
                }
            }
        })
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_title(concat!("拾序 · Sift ", env!("CARGO_PKG_VERSION")));
            }
            let data = app.path().app_local_data_dir()?.join("profiles");
            #[cfg(debug_assertions)]
            let data = std::env::var_os("SIFT_TEST_HOME")
                .map(PathBuf::from)
                .unwrap_or(data);
            std::fs::create_dir_all(&data)?;
            let engine = personal(&data)?;
            let hide = engine.active.as_ref().is_some_and(|a| a.config.tray);
            let minimized = hide && std::env::args_os().any(|s| s == "--background");
            let ctl = Controls {
                models: Arc::new(Installer::new(&data)),
                home: Arc::new(data.clone()),
                signals: Arc::new(Mutex::new((engine.stop.clone(), engine.cancel.clone()))),
                session: Arc::new(Mutex::new(Session::new(engine, data))),
                hide: Arc::new(AtomicBool::new(hide)),
            };
            app.manage(ctl.clone());
            tray(app.handle(), ctl.clone())?;
            if !minimized {
                go_home(app.handle())
            }
            let index_ctl = ctl.clone();
            let events = app.handle().clone();
            std::thread::spawn(move || {
                let mut last = std::time::Instant::now();
                let mut previous = (0, 0, "idle");
                loop {
                    let job = if let Ok(mut s) = index_ctl.session.try_lock() {
                        s.engine.next_index_job()
                    } else {
                        None
                    };
                    let busy = job.is_some();
                    if let Some(job) = job {
                        let outcome = job.run();
                        if let Ok(mut s) = index_ctl.session.lock() {
                            s.engine.accept_index(outcome);
                        }
                    }
                    if let Ok(s) = index_ctl.session.try_lock() {
                        let status = s.engine.index_progress();
                        let state = (status.processed, status.total, status.phase);
                        if state != previous
                            && (status.phase == "finished"
                                || last.elapsed() >= Duration::from_millis(350))
                        {
                            previous = state;
                            last = std::time::Instant::now();
                            let _ = events.emit("sift-index", status);
                        }
                    }
                    std::thread::sleep(Duration::from_millis(if busy { 22 } else { 300 }));
                }
            });
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(750));
                let changed = if let Ok(mut s) = ctl.session.try_lock() {
                    match s.engine.tick(now()) {
                        Ok(changed) => changed,
                        Err(e) => {
                            let _ = s.engine.halt_auto(
                                AutoHaltKind::SourceUnavailable,
                                format!("自动整理已暂停 · {e}"),
                            );
                            true
                        }
                    }
                } else {
                    false
                };
                if changed {
                    let _ = handle.emit("sift-change", ());
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())?;
    Ok(())
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    let flag = args.next();
    if flag.as_ref().is_some_and(|s| s == "--vision-frame") {
        if let Some(ext) = args.next().and_then(|s| s.into_string().ok()) {
            if sift::vision::frame_worker(&ext).is_ok() {
                return;
            }
        }
        std::process::exit(2);
    }
    if flag.as_ref().is_some_and(|s| s == "--local-reader") {
        if let Some(ext) = args.next().and_then(|s| s.into_string().ok()) {
            if reader::worker(&ext).is_ok() {
                return;
            }
        }
        std::process::exit(2);
    }
    if flag.as_ref().is_some_and(|s| s == "--local-preview") {
        if let Some(ext) = args.next().and_then(|s| s.into_string().ok()) {
            let truncated = args.next().is_some_and(|v| v == "1");
            if reader::preview_worker(&ext, truncated).is_ok() {
                return;
            }
        }
        std::process::exit(2);
    }
    if let Err(err) = run() {
        rfd::MessageDialog::new()
            .set_title("拾序 · Sift 未能启动")
            .set_level(rfd::MessageLevel::Error)
            .set_description(format!("{err:#}"))
            .show();
    }
}
