//! Google 캘린더 API 연동.
//! 로그인은 설치형 앱용 OAuth(루프백 주소 + PKCE)로, 사용자가 만든 '데스크톱 앱' 클라이언트를 쓴다.

use crate::oauth::{self, rand_b64};
use crate::state::{AppErr, AppState, Res};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::Method;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::net::TcpListener;
use std::time::{Duration, Instant};


pub const ACCOUNT: &str = "google";
const API: &str = "https://www.googleapis.com/calendar/v3";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const SCOPES: &str = "https://www.googleapis.com/auth/calendar.calendarlist.readonly https://www.googleapis.com/auth/calendar.events";

fn expired() -> AppErr {
    AppErr::new("google_auth", "Google 로그인이 만료됐어요. 연결 설정에서 다시 로그인해 주세요.")
}
fn offline() -> AppErr {
    AppErr::new("offline", "Google에 연결할 수 없어요. 인터넷 연결을 확인해 주세요.")
}

pub fn connected(st: &AppState) -> bool {
    !st.secret("google_refresh").is_empty()
}

/// 쓸 클라이언트 값. 사용자가 고급 설정에 넣은 값이 있으면 그것을, 없으면 앱에 내장된 값을 쓴다.
fn creds(st: &AppState) -> (String, String) {
    let id = st.cfg().google_client_id;
    let secret = st.secret("google_secret");
    if !id.is_empty() && !secret.is_empty() {
        (id, secret)
    } else {
        (oauth::GOOGLE_ID.to_string(), oauth::GOOGLE_SECRET.to_string())
    }
}

/// 브라우저 로그인을 띄우고, 루프백 주소로 돌아온 코드를 토큰으로 바꾼다.
pub async fn connect(st: &AppState, open: impl Fn(&str) -> Result<(), String>) -> Res<()> {
    let (client_id, secret) = creds(st);
    if client_id.is_empty() || secret.is_empty() {
        return Err(AppErr::new("google_setup", "이 앱에는 Google 로그인 정보가 들어 있지 않아요. 연결 설정의 고급 설정에서 클라이언트 ID와 보안 비밀을 넣어 주세요."));
    }
    let attempt = oauth::new_attempt();
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| AppErr::new("google_setup", format!("로그인 창을 준비하지 못했어요: {e}")))?;
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let redirect = format!("http://127.0.0.1:{port}");
    let verifier = rand_b64(48);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = rand_b64(16);
    let auth = url::Url::parse_with_params(
        "https://accounts.google.com/o/oauth2/v2/auth",
        &[
            ("client_id", client_id.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("response_type", "code"),
            ("scope", SCOPES),
            ("code_challenge", challenge.as_str()),
            ("code_challenge_method", "S256"),
            ("access_type", "offline"),
            ("prompt", "consent"),
            ("state", state.as_str()),
        ],
    )
    .map_err(|e| AppErr::new("google_setup", e.to_string()))?;
    open(auth.as_str()).map_err(|e| AppErr::new("google_setup", format!("브라우저를 열지 못했어요: {e}")))?;

    let st_clone = state.clone();
    let code = tauri::async_runtime::spawn_blocking(move || oauth::wait_for_code(listener, attempt, &st_clone, "Google", "google_setup"))
        .await
        .map_err(|_| AppErr::new("google_setup", "로그인을 기다리다 문제가 생겼어요."))??;

    let r = st
        .http
        .post(TOKEN_URL)
        .form(&[
            ("code", code.as_str()),
            ("client_id", client_id.as_str()),
            ("client_secret", secret.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("grant_type", "authorization_code"),
            ("code_verifier", verifier.as_str()),
        ])
        .send()
        .await
        .map_err(|_| offline())?;
    let ok = r.status().is_success();
    let j: Value = r.json().await.unwrap_or(Value::Null);
    if !ok {
        let m = j["error_description"].as_str().or(j["error"].as_str()).unwrap_or("알 수 없는 오류");
        return Err(AppErr::new("google_setup", format!("Google이 로그인을 거절했어요: {m}")));
    }
    let refresh = j["refresh_token"].as_str().unwrap_or_default();
    if refresh.is_empty() {
        return Err(AppErr::new("google_setup", "Google이 갱신 토큰을 주지 않았어요. 다시 로그인해 주세요."));
    }
    st.set_secret("google_refresh", Some(refresh))?;
    if let (Some(a), Some(exp)) = (j["access_token"].as_str(), j["expires_in"].as_u64()) {
        *st.google_token.lock().unwrap() = Some((a.to_string(), Instant::now() + Duration::from_secs(exp.saturating_sub(60))));
    }
    // 캘린더 목록에서 primary 캘린더의 id가 곧 계정 이메일이다.
    let email = api_q(st, Method::GET, "/users/me/calendarList", &[("minAccessRole", "owner")], None)
        .await
        .ok()
        .and_then(|v| v["items"].as_array().and_then(|a| a.iter().find(|c| c["primary"].as_bool() == Some(true)).and_then(|c| c["id"].as_str().map(String::from))))
        .unwrap_or_default();
    st.update_cfg(|c| c.google_email = email)?;
    Ok(())
}

pub async fn disconnect(st: &AppState) -> Res<()> {
    let refresh = st.secret("google_refresh");
    if !refresh.is_empty() {
        // 토큰 폐기는 실패해도 괜찮다 (로컬에서는 어차피 지운다).
        let _ = st.http.post("https://oauth2.googleapis.com/revoke").form(&[("token", refresh.as_str())]).send().await;
    }
    st.set_secret("google_refresh", None)?;
    *st.google_token.lock().unwrap() = None;
    st.update_cfg(|c| c.google_email.clear())
}

async fn access_token(st: &AppState) -> Res<String> {
    if let Some((t, exp)) = st.google_token.lock().unwrap().clone() {
        if Instant::now() < exp {
            return Ok(t);
        }
    }
    let refresh = st.secret("google_refresh");
    if refresh.is_empty() {
        return Err(expired());
    }
    let (client_id, secret) = creds(st);
    let r = st
        .http
        .post(TOKEN_URL)
        .form(&[
            ("client_id", client_id.as_str()),
            ("client_secret", secret.as_str()),
            ("refresh_token", refresh.as_str()),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await
        .map_err(|_| offline())?;
    let ok = r.status().is_success();
    let j: Value = r.json().await.unwrap_or(Value::Null);
    if !ok {
        return Err(if j["error"] == "invalid_grant" || j["error"] == "invalid_client" || j["error"] == "unauthorized_client" {
            expired()
        } else {
            AppErr::new("tool_error", format!("Google 토큰을 갱신하지 못했어요: {}", j["error"].as_str().unwrap_or("")))
        });
    }
    let t = j["access_token"].as_str().unwrap_or_default().to_string();
    let exp = j["expires_in"].as_u64().unwrap_or(3600);
    *st.google_token.lock().unwrap() = Some((t.clone(), Instant::now() + Duration::from_secs(exp.saturating_sub(60))));
    Ok(t)
}

async fn api(st: &AppState, method: Method, path: &str, body: Option<Value>) -> Res<Value> {
    api_q(st, method, path, &[], body).await
}

async fn api_q(st: &AppState, method: Method, path: &str, query: &[(&str, &str)], body: Option<Value>) -> Res<Value> {
    let token = access_token(st).await?;
    let mut rb = st.http.request(method, format!("{API}{path}")).bearer_auth(token).query(query);
    if let Some(b) = body {
        rb = rb.json(&b);
    }
    let r = rb.send().await.map_err(|_| offline())?;
    let status = r.status().as_u16();
    let j: Value = r.json().await.unwrap_or(Value::Null);
    if (200..300).contains(&status) {
        return Ok(j);
    }
    if status == 401 {
        *st.google_token.lock().unwrap() = None;
        return Err(expired());
    }
    let m = j["error"]["message"].as_str().unwrap_or("").to_string();
    Err(match status {
        429 => AppErr::new("rate_limited", "Google 요청이 많아 잠시 쉬는 중이에요."),
        _ => AppErr::new("tool_error", format!("Google이 거절했어요: {m}")),
    })
}

fn enc(s: &str) -> String {
    urlencoding::encode(s).into_owned()
}

/// 위젯에서 고른 일정 색을 담는 개인 속성 이름. 같은 캘린더를 보는 다른 기기에서도 읽힌다.
const COLOR_KEY: &str = "widgetColor";

/// "#rrggbb" 꼴만 색으로 받는다.
pub fn valid_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// 색 바꾸기 요청: 문자열이면 그 색, null이면 지움. 키가 없으면 None(안 건드림).
fn color_patch(v: &Value) -> Option<Value> {
    match v.get("color") {
        Some(Value::String(h)) if valid_hex(h) => Some(json!({"private": {COLOR_KEY: h.to_lowercase()}})),
        Some(Value::Null) => Some(json!({"private": {COLOR_KEY: null}})),
        _ => None,
    }
}

fn to_event(e: &Value) -> Option<Value> {
    if e["status"] == "cancelled" {
        return None;
    }
    let period = if let Some(d) = e["start"]["date"].as_str() {
        json!({"type": "DATE", "start": {"date": d}, "end": {"date": e["end"]["date"].as_str().unwrap_or(d)}})
    } else {
        let s = e["start"]["dateTime"].as_str()?;
        json!({"type": "DATE_TIME", "start": {"dateTime": s}, "end": {"dateTime": e["end"]["dateTime"].as_str().unwrap_or(s)}})
    };
    Some(json!({
        "eventId": e["id"],
        "summary": e["summary"].as_str().unwrap_or(""),
        "period": period,
        "isRecurring": e["recurringEventId"].is_string(),
        "recurringEventId": e["recurringEventId"],
        "color": e["extendedProperties"]["private"][COLOR_KEY].as_str().filter(|h| valid_hex(h)).map(|h| h.to_lowercase()),
        "isMeeting": e["attendees"].as_array().map(|a| !a.is_empty()).unwrap_or(false),
        "webUrl": e["htmlLink"],
        "location": e["location"].as_str().unwrap_or(""),
        "description": e["description"].as_str().unwrap_or(""),
    }))
}

pub async fn list(st: &AppState, time_min: &str, time_max: &str) -> Res<(Value, Vec<String>)> {
    let cl = api_q(st, Method::GET, "/users/me/calendarList", &[("minAccessRole", "reader"), ("maxResults", "250")], None).await?;
    let mut cals = vec![];
    let mut warns = vec![];
    for c in cl["items"].as_array().cloned().unwrap_or_default() {
        if c["deleted"].as_bool() == Some(true) {
            continue;
        }
        let id = c["id"].as_str().unwrap_or_default().to_string();
        let name = c["summaryOverride"].as_str().or(c["summary"].as_str()).unwrap_or(&id).to_string();
        let ro = !matches!(c["accessRole"].as_str(), Some("owner") | Some("writer"));
        let mut events = vec![];
        let mut page: Option<String> = None;
        let mut failed = false;
        for _ in 0..10 {
            let mut q = vec![("timeMin", time_min), ("timeMax", time_max), ("singleEvents", "true"), ("maxResults", "2500")];
            if let Some(p) = &page {
                q.push(("pageToken", p.as_str()));
            }
            match api_q(st, Method::GET, &format!("/calendars/{}/events", enc(&id)), &q, None).await {
                Ok(j) => {
                    events.extend(j["items"].as_array().into_iter().flatten().filter_map(to_event));
                    page = j["nextPageToken"].as_str().map(String::from);
                    if page.is_none() {
                        break;
                    }
                }
                Err(e) if e.code == "google_auth" || e.code == "offline" => return Err(e),
                Err(_) => {
                    failed = true;
                    break;
                }
            }
        }
        if failed {
            warns.push(format!("Google '{name}'을(를) 불러오지 못했어요."));
            continue;
        }
        if page.is_some() {
            warns.push(format!("Google '{name}'은(는) 일정이 많아 일부만 불러왔어요."));
        }
        cals.push(json!({"calendarId": id, "name": name, "isReadOnly": ro, "color": c["backgroundColor"], "events": events}));
    }
    let email = st.cfg().google_email;
    Ok((json!({"accountId": ACCOUNT, "providerName": "google", "email": email, "calendars": cals}), warns))
}

fn when(period: &Value, tz: &str) -> (Value, Value) {
    if period["type"] == "DATE" {
        (json!({"date": period["start"]["date"]}), json!({"date": period["end"]["date"]}))
    } else {
        let z = period["start"]["timeZone"].as_str().unwrap_or(tz);
        (
            json!({"dateTime": period["start"]["dateTime"], "timeZone": z}),
            json!({"dateTime": period["end"]["dateTime"], "timeZone": z}),
        )
    }
}

/// PATCH는 안 보낸 값을 남겨 두므로, 종일↔시간을 바꿀 때 반대쪽 값을 null로 지워야 한다.
fn patch_when(period: &Value, tz: &str) -> (Value, Value) {
    let (mut s, mut e) = when(period, tz);
    for v in [&mut s, &mut e] {
        if period["type"] == "DATE" {
            v["dateTime"] = Value::Null;
            v["timeZone"] = Value::Null;
        } else {
            v["date"] = Value::Null;
        }
    }
    (s, e)
}

pub async fn create(st: &AppState, ev: &Value, tz: &str) -> Res<String> {
    let cid = ev["calendar"]["calendarId"].as_str().unwrap_or_default();
    let (s, e) = when(&ev["period"], tz);
    let mut body = json!({"summary": ev["summary"], "start": s, "end": e});
    for k in ["location", "description"] {
        if ev[k].is_string() {
            body[k] = ev[k].clone();
        }
    }
    if ev["recurrence"].is_array() {
        body["recurrence"] = ev["recurrence"].clone();
    }
    if let Some(Value::String(h)) = ev.get("color").filter(|v| v.as_str().map(valid_hex).unwrap_or(false)) {
        body["extendedProperties"] = json!({"private": {COLOR_KEY: h.to_lowercase()}});
    }
    api(st, Method::POST, &format!("/calendars/{}/events", enc(cid)), Some(body)).await.map(|r| r["id"].as_str().unwrap_or_default().to_string())
}

pub async fn update(st: &AppState, u: &Value, tz: &str) -> Res<()> {
    let cid = u["event"]["calendar"]["calendarId"].as_str().unwrap_or_default();
    let eid = u["event"]["eventId"].as_str().unwrap_or_default();
    let up = &u["update"];
    let mut body = json!({});
    if up["summary"].is_string() {
        body["summary"] = up["summary"].clone();
    }
    if up["period"].is_object() {
        let (s, e) = patch_when(&up["period"], tz);
        body["start"] = s;
        body["end"] = e;
    }
    for k in ["location", "description"] {
        if up[k].is_string() {
            body[k] = up[k].clone();
        }
    }
    let color_only = body.as_object().map(|o| o.is_empty()).unwrap_or(false);
    if let Some(c) = color_patch(up) {
        body["extendedProperties"] = c;
    }
    // 색만 바꿀 때는 참석자에게 알림 메일이 가지 않게 한다 (개인 속성이라 참석자에게는 보이지도 않음).
    let q: &[(&str, &str)] = if color_only { &[("sendUpdates", "none")] } else { &[] };
    api_q(st, Method::PATCH, &format!("/calendars/{}/events/{}", enc(cid), enc(eid)), q, Some(body)).await.map(|_| ())
}

pub async fn delete(st: &AppState, ev: &Value) -> Res<()> {
    let cid = ev["calendar"]["calendarId"].as_str().unwrap_or_default();
    let eid = ev["eventId"].as_str().unwrap_or_default();
    api(st, Method::DELETE, &format!("/calendars/{}/events/{}", enc(cid), enc(eid)), None).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_is_read_and_patched() {
        let e = to_event(&json!({"id": "a_20261216", "recurringEventId": "a", "start": {"date": "2026-12-16"}, "end": {"date": "2026-12-17"},
            "extendedProperties": {"private": {"widgetColor": "#D44C47"}}})).unwrap();
        assert_eq!(e["color"], "#d44c47");
        assert_eq!(e["recurringEventId"], "a");
        let e = to_event(&json!({"id": "b", "start": {"date": "2026-12-16"}, "extendedProperties": {"private": {"widgetColor": "red"}}})).unwrap();
        assert!(e["color"].is_null());
        assert_eq!(color_patch(&json!({"color": "#2383E2"})), Some(json!({"private": {"widgetColor": "#2383e2"}})));
        assert_eq!(color_patch(&json!({"color": null})), Some(json!({"private": {"widgetColor": null}})));
        assert_eq!(color_patch(&json!({"color": "nope"})), None);
        assert_eq!(color_patch(&json!({"summary": "x"})), None);
    }

    #[test]
    fn patch_clears_the_other_kind_of_time() {
        let (s, _) = patch_when(&json!({"type": "DATE", "start": {"date": "2026-12-15"}, "end": {"date": "2026-12-16"}}), "Asia/Seoul");
        assert_eq!(s, json!({"date": "2026-12-15", "dateTime": null, "timeZone": null}));
        let (s, _) = patch_when(&json!({"type": "DATE_TIME", "start": {"dateTime": "2026-12-15T09:00:00"}, "end": {"dateTime": "2026-12-15T10:00:00"}}), "Asia/Seoul");
        assert_eq!(s, json!({"date": null, "dateTime": "2026-12-15T09:00:00", "timeZone": "Asia/Seoul"}));
    }
}
