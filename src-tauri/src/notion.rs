//! Notion 공식 API (내부 통합 토큰) 연동.
//! 통합에 공유된 데이터베이스(데이터 소스)의 페이지 하나를 일정 하나로 본다.
//! 제목 속성 = 일정 제목, 고른 날짜 속성 = 일정 기간.

use crate::state::{add_days_ymd, AppErr, AppState, NotionSource, Res};
use reqwest::Method;
use serde_json::{json, Value};

const BASE: &str = "https://api.notion.com/v1";
const VERSION: &str = "2025-09-03";
pub const ACCOUNT: &str = "notion";

async fn api(st: &AppState, token: &str, method: Method, path: &str, body: Option<Value>) -> Res<Value> {
    let mut rb = st
        .http
        .request(method, format!("{BASE}{path}"))
        .bearer_auth(token)
        .header("Notion-Version", VERSION);
    if let Some(b) = body {
        rb = rb.json(&b);
    }
    let r = rb
        .send()
        .await
        .map_err(|_| AppErr::new("offline", "Notion에 연결할 수 없어요. 인터넷 연결을 확인해 주세요."))?;
    let status = r.status().as_u16();
    let j: Value = r.json().await.unwrap_or(Value::Null);
    if (200..300).contains(&status) {
        return Ok(j);
    }
    let msg = j["message"].as_str().unwrap_or("").to_string();
    Err(match status {
        401 => AppErr::new("notion_auth", "Notion 토큰이 올바르지 않거나 만료됐어요. 연결 설정에서 다시 넣어 주세요."),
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
    let mut name = plain(&v["title"]);
    if name.is_empty() {
        name = "(제목 없는 데이터베이스)".into();
    }
    Some(NotionSource { id, name, enabled: false, title_prop, date_prop: String::new(), date_props })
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
                    Err(_) => continue,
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
        json!({"type": "DATE", "start": {"date": &start[..10]}, "end": {"date": add_days_ymd(e, 1)}})
    };
    let summary = plain(&page["properties"][&src.title_prop]["title"]);
    Some(json!({
        "eventId": page["id"],
        "summary": summary,
        "period": period,
        "isRecurring": false,
        "isMeeting": false,
        "webUrl": page["url"],
        "location": Value::Null,
        "description": Value::Null,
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
        for _ in 0..10 {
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
        cals.push(json!({"calendarId": src.id, "name": src.name, "isReadOnly": false, "events": events}));
    }
    Ok((
        json!({"accountId": ACCOUNT, "providerName": "notion", "email": "Notion", "capabilities": {"writeEvents": true}, "calendars": cals}),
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
        let has_offset = s.len() > 19 && (s.ends_with('Z') || s[19..].contains('+') || s[19..].contains('-'));
        let mut v = json!({"start": s, "end": if e != s { json!(e) } else { Value::Null }});
        if !has_offset {
            v["time_zone"] = json!(tz);
        }
        v
    }
}

fn props(src: &NotionSource, summary: Option<&str>, period: Option<&Value>, tz: &str) -> Value {
    let mut p = json!({});
    if let Some(s) = summary {
        p[&src.title_prop] = json!({"title": [{"text": {"content": s}}]});
    }
    if let Some(pr) = period {
        p[&src.date_prop] = json!({"date": date_value(pr, tz)});
    }
    p
}

pub async fn create(st: &AppState, token: &str, ev: &Value, tz: &str) -> Res<()> {
    let src = source(st, ev["calendar"]["calendarId"].as_str().unwrap_or_default())?;
    let body = json!({
        "parent": {"type": "data_source_id", "data_source_id": src.id},
        "properties": props(&src, ev["summary"].as_str(), Some(&ev["period"]), tz)
    });
    api(st, token, Method::POST, "/pages", Some(body)).await.map(|_| ())
}

pub async fn update(st: &AppState, token: &str, u: &Value, tz: &str) -> Res<()> {
    let src = source(st, u["event"]["calendar"]["calendarId"].as_str().unwrap_or_default())?;
    let id = u["event"]["eventId"].as_str().unwrap_or_default();
    let up = &u["update"];
    let period = if up["period"].is_object() { Some(&up["period"]) } else { None };
    let body = json!({"properties": props(&src, up["summary"].as_str(), period, tz)});
    api(st, token, Method::PATCH, &format!("/pages/{id}"), Some(body)).await.map(|_| ())
}

pub async fn delete(st: &AppState, token: &str, ev: &Value) -> Res<()> {
    let id = ev["eventId"].as_str().unwrap_or_default();
    api(st, token, Method::PATCH, &format!("/pages/{id}"), Some(json!({"in_trash": true}))).await.map(|_| ())
}
