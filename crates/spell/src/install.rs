//! 교정기 받아 깔기. 처음에는 깔려 있지 않고, 사용자가 깔겠다고 하면 Hugging Face에서 받는다(사용자 고름, 2026-11-29).
//! 받는 것은 공개 파일뿐이고 우리 글은 보내지 않는다. 판을 못 박고(아래 REVISION) 파일마다 SHA-256으로 확인한다.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::corrector::{Error, Result};

/// onelastkissforme/dadeum-gec-base, 2026-11-29에 시험한 판.
const REVISION: &str = "d2af339da05d89750c38db6331b3ddbd3b3d5219";
const BASE: &str = "https://huggingface.co/onelastkissforme/dadeum-gec-base/resolve";

/// (파일 이름, 크기, SHA-256). LICENSE와 NOTICE는 만든 사람 표시(CC BY-SA 4.0)라 함께 받는다.
pub const FILES: [(&str, u64, &str); 6] = [
    (
        "model.safetensors",
        495_589_768,
        "9565867f675e55bfdfa61a4c76b38e6499c8bb4946cd86b715699b8edbb63271",
    ),
    (
        "tokenizer.json",
        1_512_768,
        "35ee4d34e2589f5f704953f92958f99c50491ae6ed2227047cbe4fa539c753ef",
    ),
    (
        "gating.json",
        16,
        "1931b6c01aaed5605e70d6a27828163ddccb154de7ff87386bdfb2e7ba08d393",
    ),
    (
        "known_words.bin",
        5_232_804,
        "b31897be4c60351251ad466708b12c5138d1e809e5c4e1fb2fb9cfae9f0d262f",
    ),
    (
        "LICENSE",
        20_138,
        "28a9529c7d0bb4dc51f4bf5c116a3d16ef247a052f7591466768ddf563fd1cf5",
    ),
    (
        "NOTICE",
        1_216,
        "27f8cbf503b7ee9ee327b4778f9cd675630ef2e4f2d2c515cd25ee9bae4a555b",
    ),
];

/// 모두 받는 크기(바이트).
pub fn total_size() -> u64 {
    FILES.iter().map(|f| f.1).sum()
}

/// 깔려 있나: 파일이 다 있고 크기가 맞다(해시는 받을 때 확인했다).
pub fn is_installed(dir: &Path) -> bool {
    FILES
        .iter()
        .all(|(name, size, _)| std::fs::metadata(dir.join(name)).is_ok_and(|m| m.len() == *size))
}

pub fn url(name: &str) -> String {
    format!("{BASE}/{REVISION}/{name}")
}

/// 하나 받기: 임시 이름으로 받아 해시가 맞으면 제 이름으로 바꾼다. `progress`는 이 파일에서 받은 바이트.
fn fetch_one(
    dir: &Path,
    name: &str,
    size: u64,
    sha: &str,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<()> {
    let part = dir.join(format!("{name}.part"));
    let r = fetch_to(dir, &part, name, size, sha, stop, progress);
    if r.is_err() {
        // 받다 만 파일(최대 약 500MB)을 남기지 않는다.
        let _ = std::fs::remove_file(&part);
    }
    r
}

fn sha256_of(path: &Path) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Some(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn fetch_to(
    dir: &Path,
    part: &Path,
    name: &str,
    size: u64,
    sha: &str,
    stop: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<()> {
    let fail = |e: String| Error(format!("{name} 받기 실패: {e}"));
    let secs = std::time::Duration::from_secs;
    // ponytail: 본문은 통째로 2시간까지. 느린 연결에서 중간에 멈추면 그때까지 기다린다.
    let agent = ureq::Agent::config_builder()
        .timeout_connect(Some(secs(30)))
        .timeout_recv_response(Some(secs(60)))
        .timeout_recv_body(Some(secs(7200)))
        // 관공서 망의 보안 장비 인증서는 운영체제에만 등록되어 있다.
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .new_agent();
    let mut resp = agent
        .get(url(name))
        .call()
        .map_err(|e| fail(e.to_string()))?;
    let mut body = resp.body_mut().with_config().limit(size + 1).reader();
    let mut file = std::fs::File::create(part).map_err(|e| fail(e.to_string()))?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut got = 0u64;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(Error(CANCELLED.into()));
        }
        let n = body.read(&mut buf).map_err(|e| fail(e.to_string()))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| fail(e.to_string()))?;
        got += n as u64;
        progress(got);
    }
    file.flush().map_err(|e| fail(e.to_string()))?;
    // 이름을 바꾼 뒤 꺼져도 반쯤 쓴 파일이 「받은 파일」로 남지 않게 디스크에 먼저 쓴다.
    file.sync_all().map_err(|e| fail(e.to_string()))?;
    drop(file);
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != size || digest != sha {
        return Err(fail(format!(
            "받은 파일이 다릅니다(크기 {got}, 해시 {digest})"
        )));
    }
    std::fs::rename(part, dir.join(name)).map_err(|e| fail(e.to_string()))
}

/// 받다가 `stop`이 켜지면 돌려주는 말.
pub const CANCELLED: &str = "받기를 취소했습니다";

/// 깔기. 이미 있고 해시가 맞는 파일은 건너뛴다. `progress(받은 바이트, 모두)`. `stop`이 켜지면 받다 만 파일을 지우고 멈춘다.
pub fn install(dir: &Path, stop: &AtomicBool, progress: &mut dyn FnMut(u64, u64)) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(|e| Error(format!("폴더를 만들지 못했습니다: {e}")))?;
    let total = total_size();
    let mut done = 0u64;
    for (name, size, sha) in FILES {
        if sha256_of(&dir.join(name)).as_deref() == Some(sha) {
            done += size;
            progress(done, total);
            continue;
        }
        fetch_one(dir, name, size, sha, stop, &mut |got| {
            progress(done + got, total)
        })?;
        done += size;
    }
    Ok(())
}

/// 지우기(설정에서 「교정기 지우기」).
pub fn uninstall(dir: &Path) -> Result<()> {
    for (name, _, _) in FILES {
        for p in [dir.join(name), dir.join(format!("{name}.part"))] {
            if p.exists() {
                std::fs::remove_file(&p)
                    .map_err(|e| Error(format!("{name}를 지우지 못했습니다: {e}")))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_urls() {
        assert_eq!(
            total_size(),
            495_589_768 + 1_512_768 + 16 + 5_232_804 + 20_138 + 1_216
        );
        assert_eq!(
            url("gating.json"),
            "https://huggingface.co/onelastkissforme/dadeum-gec-base/resolve/d2af339da05d89750c38db6331b3ddbd3b3d5219/gating.json"
        );
        assert!(!is_installed(Path::new("/없는/폴더")));
    }

    /// 실제로 작은 파일 하나만 받아 해시까지 확인. `cargo test -p ordinance-spell live_fetch_small -- --ignored`
    #[test]
    #[ignore]
    fn live_fetch_small() {
        let dir = std::env::temp_dir().join("ordinance-spell-test");
        std::fs::create_dir_all(&dir).unwrap();
        let (name, size, sha) = FILES[2];
        let mut last = 0;
        let go = AtomicBool::new(false);
        fetch_one(&dir, name, size, sha, &go, &mut |g| last = g).unwrap();
        assert_eq!(last, 16);
        assert_eq!(
            std::fs::read_to_string(dir.join(name)).unwrap().trim_end(),
            "{\"margin\": 0.5}"
        );
        assert!(
            fetch_one(&dir, name, size, &"0".repeat(64), &go, &mut |_| {}).is_err(),
            "해시가 다르면 버린다"
        );
        assert!(!dir.join("gating.json.part").exists());
        // 취소하면 받다 만 파일을 남기지 않는다.
        let (big, big_size, big_sha) = FILES[1];
        let stop = AtomicBool::new(false);
        let r = fetch_one(&dir, big, big_size, big_sha, &stop, &mut |g| {
            stop.store(g > 0, Ordering::Relaxed)
        });
        assert_eq!(r.err().map(|e| e.0).as_deref(), Some(CANCELLED));
        assert!(!dir.join("tokenizer.json.part").exists() && !dir.join("tokenizer.json").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
