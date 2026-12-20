fn main() {
    // 로그인 정보를 빌드할 때 넣으므로, 값이 바뀌면 다시 빌드한다.
    for k in ["NCW_GOOGLE_CLIENT_ID", "NCW_GOOGLE_CLIENT_SECRET", "NCW_NOTION_CLIENT_ID", "NCW_AUTH_BASE"] {
        println!("cargo:rerun-if-env-changed={k}");
    }
    // 커스텀 명령을 열거하면 capabilities 에서 허용한 명령만 화면이 부를 수 있다.
    // 명령을 추가하면 여기와 capabilities/default.json 에 함께 넣는다.
    let commands: &[&str] = &[
        "cfg_get",
        "cal_list",
        "cal_create",
        "cal_update",
        "cal_delete",
        "notion_connect",
        "notion_login",
        "notion_reload",
        "notion_set_source",
        "notion_add_color",
        "notion_disconnect",
        "google_set_client",
        "google_connect",
        "google_disconnect",
        "login_cancel",
        "update_check",
        "update_install",
        "win_set",
        "win_full",
        "open_url",
        "notify",
        "app_quit",
    ];
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(commands)))
        .expect("tauri 빌드 설정에 실패했어요");
}
