//! 설정(평문 JSON)과 비밀값(토큰 등)을 앱 설정 폴더에 저장한다.
//! 비밀값은 Windows DPAPI로 암호화돼서 이 PC의 이 사용자 계정에서만 풀 수 있다.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

#[derive(Debug, Clone, Serialize)]
pub struct AppErr {
    pub code: String,
    pub message: String,
}
impl AppErr {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        AppErr { code: code.into(), message: message.into() }
    }
}
pub type Res<T> = Result<T, AppErr>;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct NotionSource {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub title_prop: String,
    pub date_prop: String,
    pub date_props: Vec<String>,
    /// 장소·메모로 쓰는 텍스트 속성. 없으면 빈 문자열.
    pub loc_prop: String,
    pub memo_prop: String,
    /// 일정 색을 적어 두는 텍스트 속성('위젯 색' 등). 없으면 빈 문자열이고, 그 DB의 색은 이 PC에만 저장된다.
    pub color_prop: String,
    /// 완료 표시에 쓰는 체크박스 속성과 상태 속성. 둘 다 있으면 함께 맞춘다. 없으면 빈 문자열.
    pub done_prop: String,
    pub status_prop: String,
    /// 상태 속성의 '완료' 묶음 이름들, 그리고 '할 일' 묶음의 첫 이름.
    pub done_names: Vec<String>,
    pub todo_name: String,
    /// 저장해 둔 속성 정보의 형식 번호. 낮으면 데이터베이스를 한 번 다시 읽는다.
    pub schema: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    /// "desk" | "normal" | "top"
    pub mode: String,
    pub shortcut: bool,
    pub first_run_done: bool,
    /// 크게 보기 중이면 되돌릴 위치·크기 (x, y, 너비, 높이). 비정상 종료 뒤 시작할 때 복구한다.
    pub full_prev: Option<(i32, i32, u32, u32)>,
    pub notion_sources: Vec<NotionSource>,
    pub google_client_id: String,
    pub google_email: String,
}
impl Default for Config {
    fn default() -> Self {
        Config {
            mode: "desk".into(),
            shortcut: true,
            first_run_done: false,
            notion_sources: vec![],
            google_client_id: String::new(),
            full_prev: None,
            google_email: String::new(),
        }
    }
}

pub struct AppState {
    pub dir: PathBuf,
    pub cfg: Mutex<Config>,
    secrets: Mutex<HashMap<String, String>>,
    pub google_token: Mutex<Option<(String, Instant)>>,
    /// 노션 토큰 갱신을 한 번에 하나만 하게 한다 (갱신하면 이전 갱신 토큰이 무효가 되므로).
    pub notion_lock: tokio::sync::Mutex<()>,
    pub http: reqwest::Client,
}

impl AppState {
    pub fn load(dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&dir);
        let cfg = fs::read_to_string(dir.join("config.json"))
            .ok()
            // 메모장 등으로 고치면 BOM이 붙을 수 있어서 떼고 읽는다.
            .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default();
        let secrets = fs::read(dir.join("secrets.bin"))
            .ok()
            .and_then(|b| dpapi::unprotect(&b))
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let http = reqwest::Client::builder()
            .user_agent(concat!("CalendarWidget/", env!("CARGO_PKG_VERSION")))
            .timeout(std::time::Duration::from_secs(25))
            .build()
            .expect("http client");
        AppState {
            dir,
            cfg: Mutex::new(cfg),
            secrets: Mutex::new(secrets),
            google_token: Mutex::new(None),
            notion_lock: tokio::sync::Mutex::new(()),
            http,
        }
    }

    pub fn cfg(&self) -> Config {
        self.cfg.lock().unwrap().clone()
    }

    pub fn update_cfg<F: FnOnce(&mut Config)>(&self, f: F) -> Res<()> {
        // 파일 쓰기까지 같은 잠금 안에서 해야 오래된 복사본이 나중에 덮어쓰지 않는다.
        let mut c = self.cfg.lock().unwrap();
        f(&mut c);
        let json = serde_json::to_string_pretty(&*c).unwrap_or_default();
        write_atomic(&self.dir.join("config.json"), json.as_bytes())
    }

    pub fn secret(&self, k: &str) -> String {
        self.secrets.lock().unwrap().get(k).cloned().unwrap_or_default()
    }

    pub fn set_secret(&self, k: &str, v: Option<&str>) -> Res<()> {
        // 파일 쓰기까지 잠금을 유지한다(오래된 비밀값이 나중에 덮어쓰는 것을 막는다).
        let mut s = self.secrets.lock().unwrap();
        match v {
            Some(v) if !v.is_empty() => {
                s.insert(k.into(), v.into());
            }
            _ => {
                s.remove(k);
            }
        }
        let bytes = serde_json::to_vec(&*s).unwrap_or_default();
        let enc = dpapi::protect(&bytes)
            .ok_or_else(|| AppErr::new("storage", "토큰을 안전하게 저장하지 못했어요."))?;
        write_atomic(&self.dir.join("secrets.bin"), &enc)
    }
}

fn write_atomic(path: &PathBuf, data: &[u8]) -> Res<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)
        .and_then(|_| fs::rename(&tmp, path))
        .map_err(|e| AppErr::new("storage", format!("설정을 저장하지 못했어요: {e}")))
}

#[cfg(windows)]
mod dpapi {
    use std::ptr::{null, null_mut};

    #[repr(C)]
    struct Blob {
        cb: u32,
        pb: *mut u8,
    }
    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(i: *const Blob, d: *const u16, e: *const Blob, r: *mut core::ffi::c_void, p: *mut core::ffi::c_void, f: u32, o: *mut Blob) -> i32;
        fn CryptUnprotectData(i: *const Blob, d: *mut *mut u16, e: *const Blob, r: *mut core::ffi::c_void, p: *mut core::ffi::c_void, f: u32, o: *mut Blob) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    }
    const UI_FORBIDDEN: u32 = 0x1;

    fn take(out: Blob) -> Vec<u8> {
        let v = unsafe { std::slice::from_raw_parts(out.pb, out.cb as usize).to_vec() };
        unsafe { LocalFree(out.pb as _) };
        v
    }
    pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
        let input = Blob { cb: data.len() as u32, pb: data.as_ptr() as *mut u8 };
        let mut out = Blob { cb: 0, pb: null_mut() };
        let ok = unsafe { CryptProtectData(&input, null(), null(), null_mut(), null_mut(), UI_FORBIDDEN, &mut out) };
        (ok != 0).then(|| take(out))
    }
    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        let input = Blob { cb: data.len() as u32, pb: data.as_ptr() as *mut u8 };
        let mut out = Blob { cb: 0, pb: null_mut() };
        let ok = unsafe { CryptUnprotectData(&input, null_mut(), null(), null_mut(), null_mut(), UI_FORBIDDEN, &mut out) };
        (ok != 0).then(|| take(out))
    }
}

#[cfg(not(windows))]
mod dpapi {
    // 다른 OS 빌드용 자리표시자: 아직 Windows만 지원하므로 저장을 거부한다.
    pub fn protect(_: &[u8]) -> Option<Vec<u8>> { None }
    pub fn unprotect(_: &[u8]) -> Option<Vec<u8>> { None }
}

pub fn add_days_ymd(s: &str, n: i64) -> String {
    // 'YYYY-MM-DD' 에 n일을 더한다 (율리우스 일수로 계산해서 시간대 영향 없음)
    // 형식이 틀려도 패닉하지 않게(panic=abort라 앱이 꺼진다) 모자란 칸은 기본값으로 채운다.
    let mut it = s.get(0..10).unwrap_or("1970-01-01").split('-').map(|x| x.parse::<i64>().unwrap_or(1));
    let (y, m, d) = (it.next().unwrap_or(1970), it.next().unwrap_or(1), it.next().unwrap_or(1));
    let a = (14 - m) / 12;
    let yy = y + 4800 - a;
    let mm = m + 12 * a - 3;
    let jdn = d + (153 * mm + 2) / 5 + 365 * yy + yy / 4 - yy / 100 + yy / 400 - 32045 + n;
    let a = jdn + 32044;
    let b = (4 * a + 3) / 146097;
    let c = a - 146097 * b / 4;
    let d2 = (4 * c + 3) / 1461;
    let e = c - 1461 * d2 / 4;
    let m2 = (5 * e + 2) / 153;
    let day = e - (153 * m2 + 2) / 5 + 1;
    let month = m2 + 3 - 12 * (m2 / 10);
    let year = 100 * b + d2 - 4800 + m2 / 10;
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::add_days_ymd;
    #[test]
    fn days() {
        assert_eq!(add_days_ymd("2026-12-31", 1), "2027-01-01");
        assert_eq!(add_days_ymd("2024-03-01", -1), "2024-02-29");
        assert_eq!(add_days_ymd("2026-12-14T09:00:00+09:00", -31), "2026-11-13");
        // 형식이 틀려도 패닉하지 않는다.
        let _ = add_days_ymd("2026/12/01", 1);
        let _ = add_days_ymd("한글한글한글한글", 1);
    }
}
