mod desk;
mod google;
mod notion;
mod oauth;
mod state;

use serde_json::{json, Value};
use state::{AppErr, AppState, Res};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::UpdaterExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_window_state::StateFlags;

const SHORTCUT: &str = "Alt+Shift+C";

// ---------- 설정 보기 ----------
fn cfg_view(app: &AppHandle, st: &AppState) -> Value {
    let c = st.cfg();
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "mode": c.mode,
        "shortcut": c.shortcut,
        "shortcutOk": !c.shortcut || app.global_shortcut().is_registered(SHORTCUT),
        "autostart": app.autolaunch().is_enabled().unwrap_or(false),
        "notion": {"connected": !st.secret("notion_token").is_empty(), "sources": c.notion_sources, "builtin": oauth::notion_builtin(), "viaLogin": !st.secret("notion_refresh").is_empty()},
        "google": {
            "connected": google::connected(st),
            "builtin": oauth::google_builtin(),
            "email": c.google_email,
            "clientId": c.google_client_id,
            "hasSecret": !st.secret("google_secret").is_empty()
        }
    })
}

#[tauri::command]
fn cfg_get(app: AppHandle, state: State<'_, AppState>) -> Value {
    cfg_view(&app, &state)
}

// ---------- 일정 ----------
#[tauri::command]
async fn cal_list(state: State<'_, AppState>, time_min: String, time_max: String) -> Res<Value> {
    let st = state.inner();
    let ntoken = st.secret("notion_token");
    let g = google::connected(st);
    if ntoken.is_empty() && !g {
        return Err(AppErr::new("not_configured", "Notion이나 Google 캘린더를 연결하면 일정이 여기에 나와요."));
    }
    let mut accounts = vec![];
    let mut warns: Vec<String> = vec![];
    let mut errs: Vec<AppErr> = vec![];
    // 예전 버전에서 저장한 데이터베이스 정보에는 완료 속성이 없어서 한 번 다시 읽는다.
    if !ntoken.is_empty() && st.cfg().notion_sources.iter().any(|s| s.schema < notion::SCHEMA) {
        if let Ok(sources) = notion::reload_sources(st, &ntoken).await {
            st.update_cfg(|c| c.notion_sources = sources)?;
        }
    }
    if !ntoken.is_empty() {
        match notion::list(st, &ntoken, &time_min, &time_max).await {
            Ok((a, w)) => {
                accounts.push(a);
                warns.extend(w);
            }
            Err(e) => errs.push(e),
        }
    }
    if g {
        match google::list(st, &time_min, &time_max).await {
            Ok((a, w)) => {
                accounts.push(a);
                warns.extend(w);
            }
            Err(e) => errs.push(e),
        }
    }
    if accounts.is_empty() {
        return Err(errs.remove(0));
    }
    warns.extend(errs.into_iter().map(|e| e.message));
    Ok(json!({"accounts": accounts, "warn": if warns.is_empty() { Value::Null } else { json!(warns.join(" ")) }}))
}

fn notion_token(st: &AppState) -> Res<String> {
    let t = st.secret("notion_token");
    if t.is_empty() {
        Err(AppErr::new("notion_auth", "Notion이 연결돼 있지 않아요."))
    } else {
        Ok(t)
    }
}

async fn create_one(st: &AppState, ev: &Value, tz: &str, notion_ev: bool) -> Res<String> {
    if notion_ev {
        notion::create(st, &notion_token(st)?, ev, tz).await
    } else {
        google::create(st, ev, tz).await
    }
}

#[tauri::command]
async fn cal_create(state: State<'_, AppState>, input: Value) -> Res<Vec<String>> {
    let st = state.inner();
    let tz = input["timeZone"].as_str().unwrap_or("Asia/Seoul").to_string();
    let events = input["events"].as_array().cloned().unwrap_or_default();
    let mut ids: Vec<String> = Vec::new();
    for (i, ev) in events.iter().enumerate() {
        let notion_ev = ev["calendar"]["accountId"] == notion::ACCOUNT;
        // 반복 일정은 Notion에 하나씩 만들기 때문에, 요청 제한(초당 3번)에 걸리지 않게 간격을 둔다.
        if notion_ev && i > 0 {
            tokio::time::sleep(Duration::from_millis(350)).await;
        }
        let mut r = create_one(st, ev, &tz, notion_ev).await;
        if matches!(&r, Err(e) if e.code == "rate_limited") {
            tokio::time::sleep(Duration::from_secs(2)).await;
            r = create_one(st, ev, &tz, notion_ev).await;
        }
        match r {
            Ok(id) => ids.push(id),
            Err(e) if i == 0 => return Err(e),
            Err(e) => return Err(AppErr::new("partial", format!("{}개 중 {i}개까지 만들고 멈췄어요. {}", events.len(), e.message))),
        }
    }
    Ok(ids)
}

#[tauri::command]
async fn cal_update(state: State<'_, AppState>, input: Value) -> Res<()> {
    let st = state.inner();
    let tz = input["timeZone"].as_str().unwrap_or("Asia/Seoul").to_string();
    for u in input["updates"].as_array().cloned().unwrap_or_default() {
        if u["event"]["calendar"]["accountId"] == notion::ACCOUNT {
            notion::update(st, &notion_token(st)?, &u, &tz).await?;
        } else {
            google::update(st, &u, &tz).await?;
        }
    }
    Ok(())
}

#[tauri::command]
async fn cal_delete(state: State<'_, AppState>, input: Value) -> Res<()> {
    let st = state.inner();
    for ev in input["events"].as_array().cloned().unwrap_or_default() {
        if ev["calendar"]["accountId"] == notion::ACCOUNT {
            notion::delete(st, &notion_token(st)?, &ev).await?;
        } else {
            google::delete(st, &ev).await?;
        }
    }
    Ok(())
}

// ---------- 연결 설정 ----------
#[tauri::command]
async fn notion_connect(app: AppHandle, state: State<'_, AppState>, token: String) -> Res<Value> {
    let st = state.inner();
    let token = token.trim().to_string();
    notion::check_token(st, &token).await?;
    st.set_secret("notion_token", Some(&token))?;
    // 직접 넣은 토큰이므로 로그인으로 받은 갱신 토큰은 지운다.
    st.set_secret("notion_refresh", None)?;
    let sources = notion::reload_sources(st, &token).await?;
    st.update_cfg(|c| c.notion_sources = sources)?;
    Ok(cfg_view(&app, st))
}

#[tauri::command]
async fn notion_login(app: AppHandle, state: State<'_, AppState>) -> Res<Value> {
    let st = state.inner();
    let opener = app.clone();
    notion::login(st, move |u| opener.opener().open_url(u, None::<&str>).map_err(|e| e.to_string())).await?;
    let token = notion_token(st)?;
    let sources = notion::reload_sources(st, &token).await?;
    st.update_cfg(|c| c.notion_sources = sources)?;
    Ok(cfg_view(&app, st))
}

#[tauri::command]
async fn notion_reload(app: AppHandle, state: State<'_, AppState>) -> Res<Value> {
    let st = state.inner();
    let sources = notion::reload_sources(st, &notion_token(st)?).await?;
    st.update_cfg(|c| c.notion_sources = sources)?;
    Ok(cfg_view(&app, st))
}

#[tauri::command]
fn notion_set_source(app: AppHandle, state: State<'_, AppState>, id: String, enabled: bool, date_prop: String) -> Res<Value> {
    state.update_cfg(|c| {
        if let Some(s) = c.notion_sources.iter_mut().find(|s| s.id == id) {
            s.enabled = enabled;
            if s.date_props.contains(&date_prop) {
                s.date_prop = date_prop;
            }
        }
    })?;
    Ok(cfg_view(&app, &state))
}

/// 사용자가 고른 데이터베이스에 색 저장용 속성을 만들고 속성 정보를 다시 읽는다.
#[tauri::command]
async fn notion_add_color(app: AppHandle, state: State<'_, AppState>, id: String) -> Res<Value> {
    let st = state.inner();
    let token = notion_token(st)?;
    notion::add_color_prop(st, &token, &id).await?;
    let sources = notion::reload_sources(st, &token).await?;
    st.update_cfg(|c| c.notion_sources = sources)?;
    Ok(cfg_view(&app, st))
}

#[tauri::command]
fn notion_disconnect(app: AppHandle, state: State<'_, AppState>) -> Res<Value> {
    state.set_secret("notion_token", None)?;
    state.set_secret("notion_refresh", None)?;
    state.update_cfg(|c| c.notion_sources.clear())?;
    Ok(cfg_view(&app, &state))
}

#[tauri::command]
fn google_set_client(app: AppHandle, state: State<'_, AppState>, client_id: String, client_secret: String) -> Res<Value> {
    let id = client_id.trim().to_string();
    if !id.ends_with(".apps.googleusercontent.com") {
        return Err(AppErr::new("google_setup", "클라이언트 ID는 ….apps.googleusercontent.com 으로 끝나야 해요."));
    }
    state.update_cfg(|c| c.google_client_id = id)?;
    if !client_secret.trim().is_empty() {
        state.set_secret("google_secret", Some(client_secret.trim()))?;
    }
    Ok(cfg_view(&app, &state))
}

#[tauri::command]
async fn google_connect(app: AppHandle, state: State<'_, AppState>) -> Res<Value> {
    let opener = app.clone();
    google::connect(state.inner(), move |u| opener.opener().open_url(u, None::<&str>).map_err(|e| e.to_string())).await?;
    Ok(cfg_view(&app, &state))
}

// ---------- 업데이트 ----------
/// 새 버전이 있으면 {version, notes}, 없거나 확인하지 못하면 null.
/// 개발 빌드에서는 설치된 앱을 건드리지 않게 확인하지 않는다.
#[tauri::command]
async fn update_check(app: AppHandle) -> Value {
    if cfg!(debug_assertions) {
        return Value::Null;
    }
    let Ok(updater) = app.updater() else { return Value::Null };
    match updater.check().await {
        Ok(Some(u)) => json!({"version": u.version, "notes": u.body.unwrap_or_default()}),
        _ => Value::Null,
    }
}

/// 새 버전을 받아 설치하고 앱을 다시 시작한다. 서명이 맞지 않으면 설치하지 않는다.
#[tauri::command]
async fn update_install(app: AppHandle) -> Res<()> {
    let fail = |m: &str| AppErr::new("update", m.to_string());
    let updater = app.updater().map_err(|_| fail("업데이트를 준비하지 못했어요."))?;
    let update = updater
        .check()
        .await
        .map_err(|_| fail("업데이트를 확인하지 못했어요. 인터넷 연결을 확인해 주세요."))?
        .ok_or_else(|| fail("이미 최신 버전이에요."))?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|_| fail("업데이트를 설치하지 못했어요. 나중에 다시 시도해 주세요."))?;
    set_full(&app, false); // 크게 본 크기가 다음 실행 크기로 저장되지 않게
    app.restart();
}

#[tauri::command]
fn login_cancel() {
    oauth::cancel_login();
}

#[tauri::command]
async fn google_disconnect(app: AppHandle, state: State<'_, AppState>) -> Res<Value> {
    google::disconnect(state.inner()).await?;
    Ok(cfg_view(&app, &state))
}

// ---------- 창 ----------
fn set_shortcut(app: &AppHandle, on: bool) -> Res<()> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    if on {
        gs.register(SHORTCUT)
            .map_err(|_| AppErr::new("shortcut", "Alt+Shift+C를 다른 앱이 쓰고 있어요."))?;
    }
    Ok(())
}

#[tauri::command]
fn win_set(app: AppHandle, state: State<'_, AppState>, patch: Value) -> Res<Value> {
    if let Some(m) = patch["mode"].as_str() {
        if !["desk", "normal", "top"].contains(&m) {
            return Err(AppErr::new("bad_input", "알 수 없는 창 모드예요."));
        }
        state.update_cfg(|c| c.mode = m.to_string())?;
        // 크게 보는 동안에는 저장만 하고, 원래 크기로 돌아갈 때 적용한다(set_full이 cfg의 모드를 다시 읽음)
        if let Some(w) = app.get_webview_window("main").filter(|_| !desk::is_full()) {
            desk::apply(&w, m);
        }
    }
    if let Some(on) = patch["shortcut"].as_bool() {
        state.update_cfg(|c| c.shortcut = on)?;
        set_shortcut(&app, on)?;
    }
    if let Some(on) = patch["autostart"].as_bool() {
        let al = app.autolaunch();
        let r = if on { al.enable() } else { al.disable() };
        r.map_err(|e| AppErr::new("autostart", format!("자동 실행 설정을 바꾸지 못했어요: {e}")))?;
    }
    Ok(cfg_view(&app, &state))
}

/// 크게 보기 전의 창 위치·크기 (되돌릴 때 씀)
static FULL_PREV: std::sync::Mutex<Option<(tauri::PhysicalPosition<i32>, tauri::PhysicalSize<u32>)>> = std::sync::Mutex::new(None);

/// 크게 보기: 창을 지금 모니터의 작업 영역(작업 표시줄 제외) 가득 채운다. off면 원래 위치·크기와 창 모드로 되돌린다.
fn set_full(app: &AppHandle, on: bool) -> bool {
    let Some(w) = app.get_webview_window("main") else { return false };
    let mut prev = FULL_PREV.lock().unwrap_or_else(|e| e.into_inner());
    if on {
        let mon = w.current_monitor().ok().flatten().or_else(|| w.primary_monitor().ok().flatten());
        let Some(m) = mon else { return false };
        if prev.is_none() {
            if let (Ok(p), Ok(s)) = (w.outer_position(), w.outer_size()) {
                *prev = Some((p, s));
                let _ = app.state::<AppState>().update_cfg(|c| c.full_prev = Some((p.x, p.y, s.width, s.height)));
            }
        }
        let a = *m.work_area();
        desk::FULL.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = w.set_always_on_top(false);
        let _ = w.set_skip_taskbar(false);
        let _ = w.set_position(a.position);
        let _ = w.set_size(a.size);
        let _ = w.set_focus();
        true
    } else {
        if let Some((p, s)) = prev.take() {
            let _ = w.set_size(s);
            let _ = w.set_position(p);
        }
        desk::FULL.store(false, std::sync::atomic::Ordering::Relaxed);
        let _ = app.state::<AppState>().update_cfg(|c| c.full_prev = None);
        let mode = app.state::<AppState>().cfg().mode;
        desk::apply(&w, &mode);
        false
    }
}

#[tauri::command]
fn win_full(app: AppHandle, on: bool) -> bool {
    set_full(&app, on)
}

#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Res<()> {
    if !url.starts_with("https://") {
        return Err(AppErr::new("bad_input", "https 주소만 열 수 있어요."));
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| AppErr::new("open", e.to_string()))
}

#[tauri::command]
fn notify(app: AppHandle, title: String, body: String) -> Res<()> {
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|e| AppErr::new("notify", format!("알림을 띄우지 못했어요: {e}")))
}

#[tauri::command]
fn app_quit(app: AppHandle) {
    set_full(&app, false); // 크게 본 크기가 다음 실행 크기로 저장되지 않게
    app.exit(0);
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn toggle_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let focused = w.is_focused().unwrap_or(false) && w.is_visible().unwrap_or(false);
        let mode = app.state::<AppState>().cfg().mode;
        if focused {
            if mode == "desk" {
                desk::to_bottom(&w);
            } else {
                let _ = w.hide();
            }
        } else {
            show_main(app);
        }
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "열기", true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", "새로고침", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "설정", true, None::<&str>)?;
    let connect = MenuItem::with_id(app, "connect", "캘린더 연결 설정", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &refresh, &settings, &connect, &sep, &quit])?;
    let mut tb = TrayIconBuilder::with_id("tray")
        .tooltip("캘린더 위젯")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id.as_ref() {
            "show" => show_main(app),
            "quit" => {
                set_full(app, false);
                app.exit(0)
            }
            id @ ("refresh" | "settings" | "connect") => {
                if id != "refresh" {
                    show_main(app);
                }
                let _ = app.emit("app-event", id);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tb = tb.icon(icon.clone());
    }
    tb.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION)
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _sc, ev| {
                    if ev.state() == ShortcutState::Pressed {
                        toggle_main(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            app.manage(AppState::load(dir));
            let handle = app.handle().clone();
            let st = app.state::<AppState>();
            let cfg = st.cfg();

            if let Some(w) = app.get_webview_window("main") {
                if !cfg.first_run_done {
                    // 처음 실행: 주 모니터 오른쪽 위에 놓고, 부팅 시 자동 실행을 켠다.
                    if let Ok(Some(m)) = w.primary_monitor() {
                        if let Ok(sz) = w.outer_size() {
                            let area = m.size();
                            let pos = m.position();
                            let margin = (24.0 * m.scale_factor()) as i32;
                            let x = pos.x + area.width as i32 - sz.width as i32 - margin;
                            let y = pos.y + margin;
                            let _ = w.set_position(tauri::PhysicalPosition::new(x.max(pos.x), y));
                        }
                    }
                    if !cfg!(debug_assertions) {
                        let _ = app.autolaunch().enable();
                    }
                    let _ = st.update_cfg(|c| c.first_run_done = true);
                }
                // 크게 보기 중에 꺼졌으면(작업 관리자·로그오프 등) 저장된 큰 크기 대신 원래 크기로 연다.
                if let Some((x, y, wd, ht)) = cfg.full_prev {
                    let _ = w.set_size(tauri::PhysicalSize::new(wd, ht));
                    let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
                    let _ = st.update_cfg(|c| c.full_prev = None);
                }
                desk::apply(&w, &cfg.mode);
                let _ = w.show();
                if cfg.mode == "desk" {
                    desk::to_bottom(&w);
                }
            }
            if cfg.shortcut {
                let _ = set_shortcut(&handle, true);
            }
            build_tray(&handle)?;
            desk::start_keeper(handle);
            Ok(())
        })
        .on_window_event(|window, ev| match ev {
            // 창 닫기(Alt+F4)는 트레이로 숨기기. 종료는 트레이 메뉴나 설정에서.
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            WindowEvent::Focused(false) => {
                let app = window.app_handle();
                if app.state::<AppState>().cfg().mode == "desk" {
                    if let Some(w) = app.get_webview_window(window.label()) {
                        desk::to_bottom_if_covered(&w);
                    }
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            cfg_get,
            cal_list,
            cal_create,
            cal_update,
            cal_delete,
            notion_connect,
            notion_login,
            notion_reload,
            notion_set_source,
            notion_add_color,
            notion_disconnect,
            google_set_client,
            google_connect,
            google_disconnect,
            login_cancel,
            update_check,
            update_install,
            win_set,
            win_full,
            open_url,
            notify,
            app_quit
        ])
        .run(tauri::generate_context!())
        .expect("앱을 시작하지 못했어요");
}
