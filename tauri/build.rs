fn main() {
    // 로그인 정보를 빌드할 때 넣으므로, 값이 바뀌면 다시 빌드한다.
    for k in ["NCW_GOOGLE_CLIENT_ID", "NCW_GOOGLE_CLIENT_SECRET", "NCW_NOTION_CLIENT_ID", "NCW_AUTH_BASE"] {
        println!("cargo:rerun-if-env-changed={k}");
    }
    tauri_build::build()
}
