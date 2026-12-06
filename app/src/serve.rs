//! 시험용 웹 서버: `ui/` 파일을 주고, `POST /call/<명령>`을 화면 창과 같은 `Session::call`로 넘긴다.
//! 이 컴퓨터(127.0.0.1)에서만 받는다.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::session::Session;

fn ui_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("ui")
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    }
}

fn reply(s: &mut TcpStream, code: &str, ty: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {code}\r\nContent-Type: {ty}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(body));
}

/// 명령 본문 상한. 별표 파일을 실어 보내도 이보다 작다.
const MAX_BODY: usize = 64 << 20;

fn handle(mut s: TcpStream, session: &mut Session) {
    // 시험용이라도 멈춘 연결이 서버 전체를 붙잡지 않게 한다.
    let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    let mut r = BufReader::new(s.try_clone().expect("연결 복제"));
    let mut first = String::new();
    if r.read_line(&mut first).is_err() {
        return;
    }
    let mut len = 0;
    let mut foreign = false;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).is_err() || h.trim().is_empty() {
            break;
        }
        let low = h.to_ascii_lowercase();
        if let Some(v) = low.strip_prefix("content-length:") {
            len = v.trim().parse().unwrap_or(0);
        }
        // 다른 웹페이지가 이 서버에 명령을 보내지 못하게 한다(출처ㆍ주소 확인).
        if let Some(v) = low
            .strip_prefix("origin:")
            .or_else(|| low.strip_prefix("host:"))
        {
            let v = v.trim().trim_start_matches("http://");
            foreign |= !(v.starts_with("127.0.0.1:") || v.starts_with("localhost:"));
        }
    }
    if foreign {
        reply(&mut s, "403 Forbidden", "text/plain", b"");
        return;
    }
    if len > MAX_BODY {
        reply(&mut s, "413 Payload Too Large", "text/plain", b"");
        return;
    }
    let mut body = vec![0; len];
    if r.read_exact(&mut body).is_err() {
        return;
    }
    let mut parts = first.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    if method == "POST"
        && let Some(cmd) = target.strip_prefix("/call/")
    {
        let args: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let out = match session.call(cmd, &args) {
            Ok(v) => json!({ "ok": v }),
            Err(e) => json!({ "err": e }),
        };
        reply(
            &mut s,
            "200 OK",
            "application/json",
            out.to_string().as_bytes(),
        );
        return;
    }
    let rel = target
        .split('?')
        .next()
        .unwrap_or("/")
        .trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    if rel.split(['/', '\\']).any(|x| x == "..") {
        reply(&mut s, "403 Forbidden", "text/plain", b"");
        return;
    }
    let path = ui_dir().join(rel);
    match std::fs::read(&path) {
        Ok(b) => reply(&mut s, "200 OK", content_type(&path), &b),
        Err(_) => reply(&mut s, "404 Not Found", "text/plain", b""),
    }
}

pub fn run(port: u16) {
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("포트를 열지 못했습니다");
    let data = std::env::temp_dir().join("ordinance-app-serve");
    let mut session = Session::new(data);
    println!("http://127.0.0.1:{port}/");
    for s in listener.incoming().flatten() {
        handle(s, &mut session);
    }
}
