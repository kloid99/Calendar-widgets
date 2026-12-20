//! Notion 공식 API (내부 통합 토큰) 연동.
//! 통합에 공유된 데이터베이스(데이터 소스)의 페이지 하나를 일정 하나로 본다.
//! 제목 속성 = 일정 제목, 고른 날짜 속성 = 일정 기간.

use crate::oauth;
use crate::state::{add_days_ymd, AppErr, AppState, NotionSource, Res};
use reqwest::Method;
use serde_json::{json, Value};

const BASE: &str = "https://api.notion.com/v1";
const VERSION: &str = "2025-09-03";
pub const ACCOUNT: &str = "notion";
pub const SCHEMA: u8 = 3;
/// 앱이 색 저장용으로 만드는 텍스트 속성 이름.
pub const COLOR_PROP: &str = "위젯 색";

/// 로그인으로 받은 토큰은 만료될 수 있어서, 인증 오류(401)가 나면 갱신 토큰으로 한 번 갱신하고 다시 시도한다.
async fn api(st: &AppState, token: &str, method: Method, path: &str, body: Option<Value>) -> Res<Value> {
    match api_once(st, token, method.clone(), path, body.clone()).await {
        Err(e) if e.code == "notion_auth" => match refresh_tokens(st, token).await {
            Some(fresh) => api_once(st, &fresh, method, path, body).await,
            None => Err(e),
        },
        r => r,
    }
}

async fn api_once(st: &AppState, token: &str, method: Method, path: &str, body: Option<Value>) -> Res<Value> {
    let mut rb = st
        .http
        .request(method, format!("{BASE}{path}"))
        .bearer_auth(token)
        .header("Notion-Version", VERSION);
    if let Some(b) = body {
        rb = rb.json(&b);
    }
    let offline = |_| AppErr::new("offline", "Notion에 연결할 수 없어요. 인터넷 연결을 확인해 주세요.");
    let retry = rb.try_clone();
    let mut r = rb.send().await.map_err(offline)?;
    // 요청 제한(429)은 처리되지 않은 요청이라, 안내받은 시간(최대 5초)만 기다려 한 번 다시 보낸다.
    if r.status().as_u16() == 429 {
        if let Some(again) = retry {
            let wait = r.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).unwrap_or(1);
            tokio::time::sleep(std::time::Duration::from_secs(wait.min(5))).await;
            r = again.send().await.map_err(offline)?;
        }
    }
    let status = r.status().as_u16();
    let j: Value = r.json().await.unwrap_or(Value::Null);
    if (200..300).contains(&status) {
        return Ok(j);
    }
    let msg = j["message"].as_str().unwrap_or("").to_string();
    Err(match status {
        401 => AppErr::new("notion_auth", "Notion 로그인이 만료됐거나 토큰이 올바르지 않아요. 연결 설정에서 다시 로그인해 주세요."),
        429 => AppErr::new("rate_limited", "Notion 요청이 많아 잠시 쉬는 중이에요."),
        403 | 404 => AppErr::new("notion_access", format!("Notion이 이 데이터베이스에 접근하지 못했어요. 통합이 연결돼 있는지 확인해 주세요. ({msg})")),
        _ => AppErr::new("tool_error", format!("Notion이 거절했어요: {msg}")),
    })
}

fn plain(rich: &Value) -> String {
    rich.as_array()
        .map(|a| a.iter().filter_map(|t| t["plain_text"].as_str()).collect::<String>())
        .unwrap_or_default()
}

fn save_tokens(st: &AppState, j: &Value) -> Res<()> {
    let access = j["access_token"].as_str().unwrap_or_default();
    if access.is_empty() {
        return Err(AppErr::new("notion_setup", "Notion이 토큰을 주지 않았어요. 다시 로그인해 주세요."));
    }
    st.set_secret("notion_token", Some(access))?;
    if let Some(r) = j["refresh_token"].as_str().filter(|r| !r.is_empty()) {
        st.set_secret("notion_refresh", Some(r))?;
    }
    Ok(())
}

/// 갱신 토큰으로 새 토큰을 받아 저장하고 새 액세스 토큰을 돌려준다. 갱신할 수 없으면 None.
/// `used`는 방금 거절당한 토큰이다. 다른 요청이 이미 갱신했다면 그 값을 그대로 쓴다.
async fn refresh_tokens(st: &AppState, used: &str) -> Option<String> {
    if !oauth::notion_builtin() || st.secret("notion_refresh").is_empty() {
        return None;
    }
    let _g = st.notion_lock.lock().await;
    let cur = st.secret("notion_token");
    if !cur.is_empty() && cur != used {
        return Some(cur);
    }
    let rt = st.secret("notion_refresh");
    let r = st
        .http
        .post(format!("{}/api/notion/refresh", oauth::AUTH_BASE))
        .json(&json!({ "refresh_token": rt }))
        .send()
        .await
        .ok()?;
    if !r.status().is_success() {
        return None;
    }
    let j: Value = r.json().await.ok()?;
    save_tokens(st, &j).ok()?;
    j["access_token"].as_str().map(String::from)
}

/// 브라우저로 Notion 로그인을 하고, 돌아온 코드를 중계 서버에서 토큰으로 바꿔 저장한다.
pub async fn login(st: &AppState, open: impl Fn(&str) -> Result<(), String>) -> Res<()> {
    let setup = |m: &str| AppErr::new("notion_setup", m.to_string());
    if !oauth::notion_builtin() {
        return Err(setup("이 앱에는 Notion 로그인 정보가 들어 있지 않아요. 연결 설정의 고급 설정에서 통합 토큰을 넣어 주세요."));
    }
    let attempt = oauth::new_attempt();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| setup(&format!("로그인 창을 준비하지 못했어요: {e}")))?;
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    // 서버는 state의 앞부분(포트)을 보고 이 PC의 앱으로 돌려보낸다.
    let state = oauth::notion_state(port);
    let redirect = format!("{}/api/notion/callback", oauth::AUTH_BASE);
    let auth = url::Url::parse_with_params(
        "https://api.notion.com/v1/oauth/authorize",
        &[("client_id", oauth::NOTION_ID), ("redirect_uri", redirect.as_str()), ("response_type", "code"), ("owner", "user"), ("state", state.as_str())],
    )
    .map_err(|e| setup(&e.to_string()))?;
    open(auth.as_str()).map_err(|e| setup(&format!("브라우저를 열지 못했어요: {e}")))?;
    let s2 = state.clone();
    let code = tauri::async_runtime::spawn_blocking(move || oauth::wait_for_code(listener, attempt, &s2, "Notion", "notion_setup"))
        .await
        .map_err(|_| setup("로그인을 기다리다 문제가 생겼어요."))??;
    let r = st
        .http
        .post(format!("{}/api/notion/token", oauth::AUTH_BASE))
        .json(&json!({ "code": code }))
        .send()
        .await
        .map_err(|_| AppErr::new("offline", "로그인 서버에 연결할 수 없어요. 인터넷 연결을 확인해 주세요."))?;
    let ok = r.status().is_success();
    let j: Value = r.json().await.unwrap_or(Value::Null);
    if !ok {
        let m = j["error"].as_str().unwrap_or("알 수 없는 오류");
        return Err(setup(&format!("Notion 로그인을 마치지 못했어요: {m}")));
    }
    save_tokens(st, &j)
}

/// 토큰이 맞는지 확인한다.
pub async fn check_token(st: &AppState, token: &str) -> Res<()> {
    api(st, token, Method::GET, "/users/me", None).await.map(|_| ())
}

fn source_from(v: &Value) -> Option<NotionSource> {
    let id = v["id"].as_str()?.to_string();
    let props = v["properties"].as_object()?;
    let mut title_prop = String::new();
    let mut date_props = vec![];
    for (k, p) in props {
        match p["type"].as_str() {
            Some("title") => title_prop = k.clone(),
            Some("date") => date_props.push(k.clone()),
            _ => {}
        }
    }
    date_props.sort();
    // 이름이 맞는 '텍스트' 속성이 있으면 장소·메모로 쓴다. 앞에 적은 이름이 우선.
    let text_prop = |names: &[&str]| {
        names
            .iter()
            .find_map(|n| props.iter().find(|(k, p)| p["type"] == "rich_text" && k.trim().eq_ignore_ascii_case(n)).map(|(k, _)| k.clone()))
            .unwrap_or_default()
    };
    let loc_prop = text_prop(&["장소", "위치", "Location", "Place"]);
    let memo_prop = text_prop(&["메모", "설명", "Memo", "Notes", "Note", "Description"]);
    let color_prop = text_prop(&[COLOR_PROP, "위젯색", "Widget Color"]); // 다른 용도의 '색' 열을 덮어쓰지 않게 앱 전용 이름만
    let (done_prop, status_prop, done_names, todo_name) = done_from(props);
    let mut name = plain(&v["title"]);
    if name.is_empty() {
        name = "(제목 없는 데이터베이스)".into();
    }
    Some(NotionSource { id, name, enabled: false, title_prop, date_prop: String::new(), date_props, loc_prop, memo_prop, color_prop, done_prop, status_prop, done_names, todo_name, schema: SCHEMA })
}

/// 완료 표시에 쓸 속성을 고른다.
/// 체크박스(이름이 맞는 것, 없으면 상태 속성이 없을 때 하나뿐인 것)와 상태 속성을 각각 찾는다.
/// 돌려주는 값: (체크박스, 상태, 완료 이름들, 할 일 이름)
fn done_from(props: &serde_json::Map<String, Value>) -> (String, String, Vec<String>, String) {
    let of = |kind: &str| props.iter().filter(|(_, p)| p["type"] == kind).collect::<Vec<_>>();
    let checks = of("checkbox");
    let mut check = ["완료", "완료 여부", "완료여부", "Done", "Complete", "Completed", "체크"]
        .iter()
        .find_map(|n| checks.iter().find(|(k, _)| k.trim().eq_ignore_ascii_case(n)))
        .map(|(k, _)| (*k).clone())
        .unwrap_or_default();
    let states = of("status");
    let state = states
        .iter()
        .find(|(k, _)| ["상태", "Status"].iter().any(|n| k.trim().eq_ignore_ascii_case(n)))
        .or(if states.len() == 1 { states.first() } else { None });
    let (mut status, mut done, mut todo) = (String::new(), vec![], String::new());
    if let Some((k, p)) = state {
        // 묶음 이름은 "To-do" / "to_do"처럼 표기가 달라도 같은 것으로 본다.
        let plain_name = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
        let group = |name: &str| -> Vec<String> {
            let ids = p["status"]["groups"]
                .as_array()
                .and_then(|g| g.iter().find(|g| plain_name(g["name"].as_str().unwrap_or_default()) == name))
                .map(|g| g["option_ids"].clone())
                .unwrap_or_default();
            p["status"]["options"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|o| ids.as_array().map(|a| a.contains(&o["id"])).unwrap_or(false))
                .filter_map(|o| o["name"].as_str().map(String::from))
                .collect()
        };
        let complete = group("complete");
        if let (false, Some(first_todo)) = (complete.is_empty(), group("todo").into_iter().next()) {
            (status, done, todo) = ((*k).clone(), complete, first_todo);
        }
    }
    if check.is_empty() && status.is_empty() && checks.len() == 1 {
        check = checks[0].0.clone();
    }
    (check, status, done, todo)
}

/// 체크박스가 켜졌거나 상태가 완료면 끝난 일이다.
fn done_of(page: &Value, src: &NotionSource) -> Value {
    if src.done_prop.is_empty() && src.status_prop.is_empty() {
        return Value::Null;
    }
    let props = &page["properties"];
    let checked = !src.done_prop.is_empty() && props[&src.done_prop]["checkbox"].as_bool() == Some(true);
    let finished = !src.status_prop.is_empty()
        && props[&src.status_prop]["status"]["name"].as_str().map(|n| src.done_names.iter().any(|d| d == n)).unwrap_or(false);
    json!(checked || finished)
}

/// 통합에 공유된 데이터 소스 목록을 새로 읽고, 예전에 고른 설정을 이어 붙인다.
pub async fn reload_sources(st: &AppState, token: &str) -> Res<Vec<NotionSource>> {
    let mut found = vec![];
    let mut cursor: Option<String> = None;
    for _ in 0..10 {
        let mut body = json!({"filter": {"property": "object", "value": "data_source"}, "page_size": 100});
        if let Some(c) = &cursor {
            body["start_cursor"] = json!(c);
        }
        let j = api(st, token, Method::POST, "/search", Some(body)).await?;
        for r in j["results"].as_array().cloned().unwrap_or_default() {
            let full = if r["properties"].is_object() {
                r
            } else {
                let id = r["id"].as_str().unwrap_or_default();
                match api(st, token, Method::GET, &format!("/data_sources/{id}"), None).await {
                    Ok(v) => v,
                    // 일부만 읽힌 목록을 저장하면 켜 둔 설정이 지워지므로, 하나라도 실패하면 저장 없이 오류로 끝낸다.
                    Err(_) => {
                        return Err(AppErr::new(
                            "offline",
                            "데이터베이스 정보를 모두 읽지 못했어요. 잠시 후 다시 불러와 주세요.",
                        ))
                    }
                }
            };
            if let Some(s) = source_from(&full) {
                found.push(s);
            }
        }
        if j["has_more"].as_bool() != Some(true) {
            break;
        }
        cursor = j["next_cursor"].as_str().map(String::from);
    }
    let old = st.cfg().notion_sources;
    for s in found.iter_mut() {
        if let Some(o) = old.iter().find(|o| o.id == s.id) {
            s.enabled = o.enabled;
            if s.date_props.contains(&o.date_prop) {
                s.date_prop = o.date_prop.clone();
            }
        } else {
            // 처음 보는 데이터베이스는 날짜 속성이 있으면 켠다.
            s.enabled = !s.date_props.is_empty();
        }
        if s.date_prop.is_empty() {
            s.date_prop = s.date_props.first().cloned().unwrap_or_default();
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

fn valid_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// 색 속성에 적힌 "#rrggbb". 속성이 없거나 비었거나 이상한 값이면 null.
fn color_of(page: &Value, src: &NotionSource) -> Value {
    if src.color_prop.is_empty() {
        return Value::Null;
    }
    let t = plain(&page["properties"][&src.color_prop]["rich_text"]);
    let t = t.trim();
    if valid_hex(t) {
        json!(t.to_lowercase())
    } else {
        Value::Null
    }
}

fn to_event(page: &Value, src: &NotionSource) -> Option<Value> {
    let d = &page["properties"][&src.date_prop]["date"];
    let start = d["start"].as_str()?;
    let end = d["end"].as_str();
    let has_time = start.len() > 10;
    let period = if has_time {
        let e = match end {
            Some(e) if e.len() > 10 => e,
            _ => start,
        };
        json!({"type": "DATE_TIME", "start": {"dateTime": start}, "end": {"dateTime": e}})
    } else {
        // Notion의 날짜 범위 끝은 그날을 포함하지만, 화면은 '끝 다음 날'을 기대한다.
        let e = end.unwrap_or(start);
        json!({"type": "DATE", "start": {"date": start.get(..10).unwrap_or(start)}, "end": {"date": add_days_ymd(e, 1)}})
    };
    let summary = plain(&page["properties"][&src.title_prop]["title"]);
    let text = |name: &str| if name.is_empty() { Value::Null } else { json!(plain(&page["properties"][name]["rich_text"])) };
    Some(json!({
        "eventId": page["id"],
        "summary": summary,
        "period": period,
        "isRecurring": false,
        "isMeeting": false,
        "webUrl": page["url"],
        "location": text(&src.loc_prop),
        "description": text(&src.memo_prop),
        "done": done_of(page, src),
        "color": color_of(page, src),
    }))
}

/// 켠 데이터 소스들에서 기간 안의 일정을 읽어 화면이 쓰는 계정 모양으로 돌려준다.
/// 데이터 소스 하나가 실패하면 그 이름을 경고에 담고 나머지는 계속 보여 준다.
pub async fn list(st: &AppState, token: &str, time_min: &str, time_max: &str) -> Res<(Value, Vec<String>)> {
    let from = add_days_ymd(time_min, -62); // 여러 날에 걸친 일정을 놓치지 않게 넉넉히
    let to = time_max.get(0..10).unwrap_or(time_max).to_string();
    let mut cals = vec![];
    let mut warns = vec![];
    let sources: Vec<NotionSource> = st.cfg().notion_sources.into_iter().filter(|s| s.enabled && !s.date_prop.is_empty()).collect();
    for src in &sources {
        let mut events = vec![];
        let mut cursor: Option<String> = None;
        let mut failed = None;
        let mut truncated = false;
        for page_no in 0..10 {
            let mut body = json!({
                "filter": {"and": [
                    {"property": src.date_prop, "date": {"on_or_after": from}},
                    {"property": src.date_prop, "date": {"on_or_before": to}}
                ]},
                "page_size": 100
            });
            if let Some(c) = &cursor {
                body["start_cursor"] = json!(c);
            }
            match api(st, token, Method::POST, &format!("/data_sources/{}/query", src.id), Some(body)).await {
                Ok(j) => {
                    for p in j["results"].as_array().cloned().unwrap_or_default() {
                        if p["in_trash"].as_bool() == Some(true) || p["archived"].as_bool() == Some(true) {
                            continue;
                        }
                        if let Some(e) = to_event(&p, src) {
                            events.push(e);
                        }
                    }
                    if j["has_more"].as_bool() != Some(true) {
                        break;
                    }
                    truncated = page_no == 9;
                    cursor = j["next_cursor"].as_str().map(String::from);
                }
                Err(e) => {
                    failed = Some(e);
                    break;
                }
            }
        }
        if let Some(e) = failed {
            if e.code == "notion_auth" || e.code == "offline" {
                return Err(e);
            }
            warns.push(format!("Notion '{}'을(를) 불러오지 못했어요.", src.name));
            continue;
        }
        if truncated {
            warns.push(format!("Notion '{}'은(는) 일정이 많아 일부만 불러왔어요.", src.name));
        }
        cals.push(json!({
            "calendarId": src.id, "name": src.name, "isReadOnly": false, "events": events,
            "hasLocation": !src.loc_prop.is_empty(), "hasDone": !src.done_prop.is_empty() || !src.status_prop.is_empty(), "hasDescription": !src.memo_prop.is_empty(),
            "hasColor": !src.color_prop.is_empty()
        }));
    }
    Ok((
        json!({"accountId": ACCOUNT, "providerName": "notion", "email": "", "capabilities": {"writeEvents": true}, "calendars": cals}),
        warns,
    ))
}

fn source(st: &AppState, calendar_id: &str) -> Res<NotionSource> {
    st.cfg()
        .notion_sources
        .into_iter()
        .find(|s| s.id == calendar_id)
        .ok_or_else(|| AppErr::new("tool_error", "이 Notion 데이터베이스를 찾지 못했어요. 연결 설정을 확인해 주세요."))
}

fn date_value(period: &Value, tz: &str) -> Value {
    if period["type"] == "DATE" {
        let s = period["start"]["date"].as_str().unwrap_or_default();
        let e_excl = period["end"]["date"].as_str().unwrap_or(s);
        let e = add_days_ymd(e_excl, -1);
        if e.as_str() > s {
            json!({"start": s, "end": e})
        } else {
            json!({"start": s, "end": null})
        }
    } else {
        let s = period["start"]["dateTime"].as_str().unwrap_or_default();
        let e = period["end"]["dateTime"].as_str().unwrap_or(s);
        let tz = period["start"]["timeZone"].as_str().unwrap_or(tz);
        // 시간대 표시가 없는 시각이면 time_zone을 같이 보낸다.
        let has_offset = s.len() > 19 && (s.ends_with('Z') || s.get(19..).is_some_and(|t| t.contains('+') || t.contains('-')));
        let mut v = json!({"start": s, "end": if e != s { json!(e) } else { Value::Null }});
        if !has_offset {
            v["time_zone"] = json!(tz);
        }
        v
    }
}

/// Notion 텍스트 조각 하나는 2000자까지라서 나눠 담는다. 빈 문자열이면 내용을 지운다.
fn rich_text(s: &str) -> Value {
    let chars: Vec<char> = s.chars().collect();
    Value::Array(chars.chunks(2000).map(|c| json!({"text": {"content": c.iter().collect::<String>()}})).collect())
}

/// `ev`는 화면이 보낸 일정(또는 바뀐 항목만 담긴 update)이다.
fn props(src: &NotionSource, ev: &Value, tz: &str) -> Value {
    let summary = ev["summary"].as_str();
    let period = ev.get("period").filter(|p| p.is_object());
    let mut p = json!({});
    for (key, prop) in [("location", &src.loc_prop), ("description", &src.memo_prop)] {
        if let (Some(text), false) = (ev[key].as_str(), prop.is_empty()) {
            p[prop] = json!({"rich_text": rich_text(text)});
        }
    }
    if !src.color_prop.is_empty() {
        match ev.get("color") {
            Some(Value::String(h)) if valid_hex(h) => p[&src.color_prop] = json!({"rich_text": rich_text(&h.to_lowercase())}),
            Some(Value::Null) => p[&src.color_prop] = json!({"rich_text": []}),
            _ => {}
        }
    }
    if let Some(done) = ev["done"].as_bool() {
        if !src.done_prop.is_empty() {
            p[&src.done_prop] = json!({"checkbox": done});
        }
        if !src.status_prop.is_empty() {
            let name = if done { src.done_names.first().cloned().unwrap_or_default() } else { src.todo_name.clone() };
            p[&src.status_prop] = json!({"status": {"name": name}});
        }
    }
    if let Some(s) = summary {
        p[&src.title_prop] = json!({"title": [{"text": {"content": s}}]});
    }
    if let Some(pr) = period {
        p[&src.date_prop] = json!({"date": date_value(pr, tz)});
    }
    p
}

pub async fn create(st: &AppState, token: &str, ev: &Value, tz: &str) -> Res<String> {
    let src = source(st, ev["calendar"]["calendarId"].as_str().unwrap_or_default())?;
    let body = json!({
        "parent": {"type": "data_source_id", "data_source_id": src.id},
        "properties": props(&src, ev, tz)
    });
    api(st, token, Method::POST, "/pages", Some(body)).await.map(|r| r["id"].as_str().unwrap_or_default().to_string())
}

/// 주소에 붙이기 전에 Notion 페이지 id 형식(16진수 32자, 하이픈 허용)인지 확인한다.
/// 이상한 값(예: "../")으로 다른 Notion 주소를 부르지 못하게 한다.
fn page_id(id: &str) -> Res<&str> {
    let hex = id.chars().filter(|c| *c != '-').count();
    if hex == 32 && id.len() <= 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        Ok(id)
    } else {
        Err(AppErr::new("bad_input", "일정 id가 올바르지 않아요."))
    }
}

pub async fn update(st: &AppState, token: &str, u: &Value, tz: &str) -> Res<()> {
    let src = source(st, u["event"]["calendar"]["calendarId"].as_str().unwrap_or_default())?;
    let id = page_id(u["event"]["eventId"].as_str().unwrap_or_default())?;
    let body = json!({"properties": props(&src, &u["update"], tz)});
    api(st, token, Method::PATCH, &format!("/pages/{id}"), Some(body)).await.map(|_| ())
}

/// 데이터베이스에 색 저장용 텍스트 속성('위젯 색')을 만든다. 이미 있으면 아무것도 하지 않는다.
/// 사용자가 연결 설정에서 버튼을 눌렀을 때만 부른다.
pub async fn add_color_prop(st: &AppState, token: &str, source_id: &str) -> Res<()> {
    let id = page_id(source_id)?;
    let cur = api(st, token, Method::GET, &format!("/data_sources/{id}"), None).await?;
    if source_from(&cur).map(|s| !s.color_prop.is_empty()).unwrap_or(false) {
        return Ok(());
    }
    let body = json!({"properties": {COLOR_PROP: {"rich_text": {}}}});
    api(st, token, Method::PATCH, &format!("/data_sources/{id}"), Some(body)).await.map(|_| ()).map_err(|e| {
        if e.code == "notion_access" {
            AppErr::new("notion_access", "Notion이 속성을 만들도록 허락하지 않았어요. 데이터베이스 편집 권한이 있는지, 연결이 '콘텐츠 수정'을 할 수 있는지 확인해 주세요.")
        } else {
            e
        }
    })
}

pub async fn delete(st: &AppState, token: &str, ev: &Value) -> Res<()> {
    let id = page_id(ev["eventId"].as_str().unwrap_or_default())?;
    api(st, token, Method::PATCH, &format!("/pages/{id}"), Some(json!({"in_trash": true}))).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_id_accepts_only_notion_ids() {
        assert!(page_id("1d2f3a4b5c6d7e8f9a0b1c2d3e4f5a6b").is_ok());
        assert!(page_id("1d2f3a4b-5c6d-7e8f-9a0b-1c2d3e4f5a6b").is_ok());
        assert!(page_id("").is_err());
        assert!(page_id("../databases/1d2f3a4b5c6d7e8f9a0b1c2d3e4f5a6b").is_err());
        assert!(page_id("1d2f3a4b5c6d7e8f9a0b1c2d3e4f5a6b?x=1").is_err());
    }

    #[test]
    fn location_and_memo_go_to_text_properties() {
        let src = source_from(&json!({"id": "x", "title": [], "properties": {
            "이름": {"type": "title"}, "날짜": {"type": "date"},
            "장소": {"type": "rich_text"}, "Notes": {"type": "rich_text"}
        }}))
        .unwrap();
        let p = props(&src, &json!({"location": "카페", "description": ""}), "Asia/Seoul");
        assert_eq!(p["장소"]["rich_text"][0]["text"]["content"], "카페");
        assert_eq!(p["Notes"]["rich_text"], json!([]));
        assert_eq!(rich_text(&"가".repeat(4500)).as_array().unwrap().len(), 3);
    }

    #[test]
    fn color_reads_and_writes_text_property() {
        let src = source_from(&json!({"id": "x", "title": [], "properties": {
            "이름": {"type": "title"}, "날짜": {"type": "date"}, "위젯 색": {"type": "rich_text"}
        }}))
        .unwrap();
        assert_eq!(src.color_prop, "위젯 색");
        let page = |t: &str| json!({"properties": {"위젯 색": {"rich_text": [{"plain_text": t}]}}});
        assert_eq!(color_of(&page(" #D44C47 "), &src), json!("#d44c47"));
        assert_eq!(color_of(&page("빨강"), &src), Value::Null);
        assert_eq!(props(&src, &json!({"color": "#2383E2"}), "Asia/Seoul")["위젯 색"]["rich_text"][0]["text"]["content"], "#2383e2");
        assert_eq!(props(&src, &json!({"color": null}), "Asia/Seoul")["위젯 색"]["rich_text"], json!([]));
        assert!(props(&src, &json!({"summary": "a"}), "Asia/Seoul").get("위젯 색").is_none());
        // 선택(select) 속성이나, 앱 전용 이름이 아닌 '색' 텍스트 열은 쓰지 않는다
        let sel = source_from(&json!({"id": "x", "title": [], "properties": {"이름": {"type": "title"}, "위젯 색": {"type": "select"}, "색": {"type": "rich_text"}}})).unwrap();
        assert!(sel.color_prop.is_empty());
    }

    #[test]
    fn done_uses_checkbox_or_status() {
        let base = |extra: Value| {
            let mut p = json!({"이름": {"type": "title"}, "날짜": {"type": "date"}});
            for (k, v) in extra.as_object().unwrap() {
                p[k] = v.clone();
            }
            source_from(&json!({"id": "x", "title": [], "properties": p})).unwrap()
        };
        let c = base(json!({"완료": {"type": "checkbox"}, "중요": {"type": "checkbox"}}));
        assert_eq!(props(&c, &json!({"done": true}), "Asia/Seoul")["완료"], json!({"checkbox": true}));
        assert_eq!(done_of(&json!({"properties": {"완료": {"checkbox": true}}}), &c), json!(true));
        let s = base(json!({"상태": {"type": "status", "status": {
            "options": [{"id": "a", "name": "시작 전"}, {"id": "b", "name": "끝"}],
            "groups": [{"name": "to_do", "option_ids": ["a"]}, {"name": "Complete", "option_ids": ["b"]}]
        }}}));
        assert_eq!(props(&s, &json!({"done": true}), "Asia/Seoul")["상태"]["status"]["name"], "끝");
        assert_eq!(props(&s, &json!({"done": false}), "Asia/Seoul")["상태"]["status"]["name"], "시작 전");
        assert_eq!(done_of(&json!({"properties": {"상태": {"status": {"name": "끝"}}}}), &s), json!(true));
        let none = base(json!({"A": {"type": "checkbox"}, "B": {"type": "checkbox"}}));
        assert!(none.done_prop.is_empty());
        // 체크박스와 상태가 둘 다 있으면: 어느 쪽이든 완료면 완료, 바꿀 때는 둘 다
        let both = base(json!({"완료": {"type": "checkbox"}, "상태": {"type": "status", "status": {
            "options": [{"id": "a", "name": "예정"}, {"id": "b", "name": "완료"}],
            "groups": [{"name": "To-do", "option_ids": ["a"]}, {"name": "Complete", "option_ids": ["b"]}]
        }}}));
        let page = json!({"properties": {"완료": {"checkbox": false}, "상태": {"status": {"name": "완료"}}}});
        assert_eq!(done_of(&page, &both), json!(true));
        let off = props(&both, &json!({"done": false}), "Asia/Seoul");
        assert_eq!(off["완료"], json!({"checkbox": false}));
        assert_eq!(off["상태"]["status"]["name"], "예정");
    }
}
