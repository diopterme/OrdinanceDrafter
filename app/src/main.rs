//! 조례안 생성기 화면. `ordinance-app --serve [포트]`는 창 없이 같은 처리를 웹 서버로 띄운다(헤드리스 Chrome 시험용).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod check_cmds;
mod doc_cmds;
mod docs;
mod official;
mod parts;
mod ref_cmds;
mod serve;
mod session;
mod settings;
mod similar_cmds;
mod spell_cmds;
mod text_cmds;
mod view;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

static ASKED: AtomicBool = AtomicBool::new(false);

use serde_json::Value;
use session::Session;
use tauri::{Emitter, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;

// 받기ㆍ서류 만들기가 몇 초 걸려도 창이 멈추지 않게 화면 스레드 밖에서 돈다. 차례는 Mutex가 지킨다.
// 명령 하나가 멈춰(panic) 잠금이 망가져도 작업은 그대로 쓴다: 작업은 고칠 때마다 새 판을 쌓으니
// 반쯤 고친 상태가 남지 않고, 망가진 잠금으로 모든 명령을 막으면 저장하지 않은 작업을 잃는다.
#[tauri::command(async)]
fn call(state: State<'_, Mutex<Session>>, cmd: String, args: Value) -> Result<Value, String> {
    state
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .call(&cmd, &args)
}

/// 파일 고르기 창. `kind`: open(작업 파일), text(텍스트 파일), annex(별표 한글 파일), save(작업 파일 저장), hwpx(만들 한글 파일).
#[tauri::command(async)]
fn pick(
    app: tauri::AppHandle,
    kind: String,
    name: Option<String>,
    dir: Option<String>,
) -> Option<String> {
    let d = app.dialog().file();
    let picked = match kind.as_str() {
        "text" => d.add_filter("텍스트 파일", &["txt"]).blocking_pick_file(),
        "annex" => d
            .add_filter("한글 파일ㆍPDF", &["hwpx", "hwp", "pdf"])
            .blocking_pick_file(),
        "hwpx" => {
            let d = d
                .add_filter("한글 파일", &["hwpx"])
                .set_file_name(name.unwrap_or_default());
            let d = match dir.filter(|x| std::path::Path::new(x).is_dir()) {
                Some(x) => d.set_directory(x),
                None => d,
            };
            d.blocking_save_file()
        }
        "save" => d
            .add_filter("작업 파일", &["ordinance"])
            .set_file_name(name.unwrap_or_default())
            .blocking_save_file(),
        // 이름을 바꾸기 전에 저장한 `.lawdraft`도 연다.
        _ => d
            .add_filter("작업 파일", &["ordinance", "lawdraft"])
            .blocking_pick_file(),
    }?;
    let path = picked.into_path().ok()?;
    Some(path.to_string_lossy().into_owned())
}

/// 창을 바로 닫는다. 저장할지는 화면이 먼저 묻는다(`quitApp`).
#[tauri::command]
fn quit(window: tauri::Window) {
    let _ = window.destroy();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--serve") {
        let port = args.get(2).and_then(|p| p.parse().ok()).unwrap_or(8765);
        serve::run(port);
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            app.manage(Mutex::new(Session::new(dir)));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // 화면에 아직 안 보낸 입력이 있을 수 있어 먼저 화면에 묻는다. 화면이 답하지 못해
                // 다시 닫기를 누르면, 고침이 없을 때는 그냥 닫는다.
                let state = window.state::<Mutex<Session>>();
                let dirty = state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .work
                    .as_ref()
                    .is_some_and(|w| w.dirty());
                if dirty || !ASKED.swap(true, Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.emit("close-requested", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![call, pick, quit])
        .run(tauri::generate_context!())
        .expect("화면을 띄우지 못했습니다");
}
