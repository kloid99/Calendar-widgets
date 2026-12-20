//! 로그인(OAuth) 공통 부분: 앱에 내장하는 공개 값, 임시 로컬 주소로 돌아온 코드 받기.
//! 시크릿은 코드에 적지 않는다. 구글 클라이언트 값은 빌드할 때 환경변수로 넣고,
//! 노션 시크릿은 앱에 아예 없다(서버에만 있다).

use crate::state::{AppErr, Res};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::RngCore;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const fn built(v: Option<&'static str>) -> &'static str {
    match v {
        Some(s) => s,
        None => "",
    }
}
/// 빌드할 때 NCW_* 환경변수로 넣는 값. 비어 있으면 그 로그인은 "고급 설정"으로만 쓸 수 있다.
pub const GOOGLE_ID: &str = built(option_env!("NCW_GOOGLE_CLIENT_ID"));
pub const GOOGLE_SECRET: &str = built(option_env!("NCW_GOOGLE_CLIENT_SECRET"));
pub const NOTION_ID: &str = built(option_env!("NCW_NOTION_CLIENT_ID"));
/// 노션 로그인 중계 서버 주소. 예: https://example.com (끝에 / 없이)
pub const AUTH_BASE: &str = built(option_env!("NCW_AUTH_BASE"));

pub fn google_builtin() -> bool {
    !GOOGLE_ID.is_empty() && !GOOGLE_SECRET.is_empty()
}
pub fn notion_builtin() -> bool {
    !NOTION_ID.is_empty() && AUTH_BASE.starts_with("https://")
}

/// 지금 유효한 로그인 시도 번호. 취소하거나 새로 시작하면 늘어나서, 이전 대기는 모두 끝난다.
static ATTEMPT: AtomicU64 = AtomicU64::new(0);
pub fn cancel_login() {
    ATTEMPT.fetch_add(1, Ordering::SeqCst);
}
pub fn new_attempt() -> u64 {
    ATTEMPT.fetch_add(1, Ordering::SeqCst) + 1
}

pub fn rand_b64(n: usize) -> String {
    let mut b = vec![0u8; n];
    rand::thread_rng().fill_bytes(&mut b);
    URL_SAFE_NO_PAD.encode(b)
}

/// Notion 로그인의 state. 서버(callback.js)는 앞의 포트를 보고 이 PC의 앱으로 돌려보낸다.
pub fn notion_state(port: u16) -> String {
    format!("{port}.{}", rand_b64(16))
}

/// 임시 로컬 주소로 돌아온 요청에서 코드를 꺼낸다. `who`는 "Google"/"Notion", `tag`는 오류 코드.
pub fn wait_for_code(listener: TcpListener, attempt: u64, state: &str, who: &str, tag: &str) -> Res<String> {
    listener.set_nonblocking(true).ok();
    let deadline = Instant::now() + Duration::from_secs(300);
    while Instant::now() < deadline {
        if ATTEMPT.load(Ordering::SeqCst) != attempt {
            return Err(AppErr::new(tag, format!("{who} 로그인을 취소했어요.")));
        }
        let (mut sock, _) = match listener.accept() {
            Ok(x) => x,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(150));
                continue;
            }
        };
        sock.set_nonblocking(false).ok();
        sock.set_read_timeout(Some(Duration::from_secs(5))).ok();
        let mut buf = vec![0u8; 8192];
        let n = sock.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]).to_string();
        let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
        let u = url::Url::parse(&format!("http://127.0.0.1{path}")).ok();
        let get = |k: &str| u.as_ref().and_then(|u| u.query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.to_string()));
        let (code, err, got_state) = (get("code"), get("error"), get("state"));
        if code.is_none() && err.is_none() {
            let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            continue;
        }
        // state가 맞지 않는 요청은 이 로그인에서 온 것이 아니므로 무시하고 계속 기다린다.
        if got_state.as_deref() != Some(state) {
            let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            continue;
        }
        let good = code.is_some();
        let msg = if good { format!("{who}에 로그인했어요. 이 창을 닫고 위젯으로 돌아가세요.") } else { "로그인을 마치지 못했어요. 위젯에서 다시 시도해 주세요.".to_string() };
        let html = format!("<!doctype html><meta charset=utf-8><title>캘린더 위젯</title><body style=\"font:16px system-ui;padding:40px\">{msg}</body>");
        let _ = sock.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}", html.len()).as_bytes());
        if good {
            return Ok(code.unwrap());
        }
        return Err(AppErr::new(tag, match err.as_deref() {
            Some("access_denied") => format!("{who} 로그인을 취소했어요."),
            // 쿼리의 error 문구는 그대로 화면에 띄우지 않는다.
            _ => format!("{who} 로그인을 마치지 못했어요. 다시 시도해 주세요."),
        }));
    }
    Err(AppErr::new(tag, "로그인을 5분 안에 마치지 않아 취소했어요."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;

    fn hit(port: u16, path: &str) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap();
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
    }

    #[test]
    fn code_is_returned_only_with_matching_state() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let id = new_attempt();
        let h = std::thread::spawn(move || wait_for_code(l, id, "good", "Notion", "notion_setup"));
        hit(port, "/favicon.ico"); // 코드 없는 요청은 무시한다
        hit(port, "/?code=abc&state=good");
        assert_eq!(h.join().unwrap().unwrap(), "abc");

        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let id = new_attempt();
        let h = std::thread::spawn(move || wait_for_code(l, id, "good", "Notion", "notion_setup"));
        hit(port, "/?code=abc&state=evil"); // state가 틀린 요청은 무시하고 계속 기다린다
        hit(port, "/?error=x&state=evil");
        hit(port, "/?code=def&state=good");
        assert_eq!(h.join().unwrap().unwrap(), "def");

        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let id = new_attempt();
        let h = std::thread::spawn(move || wait_for_code(l, id, "good", "Notion", "notion_setup"));
        hit(port, "/?error=access_denied&state=good");
        assert!(h.join().unwrap().unwrap_err().message.contains("취소"));

        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let old = new_attempt();
        new_attempt(); // 바로 새 로그인을 시작해도 이전 대기는 끝난다
        assert!(wait_for_code(l, old, "good", "Notion", "notion_setup").unwrap_err().message.contains("취소"));
    }

    #[test]
    fn notion_state_matches_server_format() {
        // server/api/notion/callback.js 의 형식: "<포트>.<난수 16~64자>"
        let state = notion_state(54321);
        let (port, rest) = state.split_once('.').unwrap();
        assert!(port.len() >= 4 && port.len() <= 5 && port.chars().all(|c| c.is_ascii_digit()));
        assert!(rest.len() >= 16 && rest.len() <= 64 && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    }
}
