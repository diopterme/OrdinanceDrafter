//! 작업 파일 `.ordinance`. `docs/backend-design.md` 7절.
//!
//! zip 안에 `project.json`과 `files/`(별표 원본, 본문 그림).

use std::collections::BTreeMap;
use std::fmt;
use std::io::{Read, Write};
use std::path::Path;

use zip::write::SimpleFileOptions;

use crate::model::{FORMAT_VERSION, Project};

/// 작업 파일 안 `files/` 아래 경로 → 내용.
pub type Files = BTreeMap<String, Vec<u8>>;

const PROJECT_JSON: &str = "project.json";
const FILES_DIR: &str = "files/";

#[derive(Debug)]
pub enum FileError {
    Io(std::io::Error),
    Zip(zip::result::ZipError),
    Json(serde_json::Error),
    MissingProject,
    TooNew(u32),
    BadPath(String),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FileError::Io(e) => write!(f, "파일을 읽거나 쓰지 못했습니다: {e}"),
            FileError::Zip(e) => write!(f, "작업 파일 모양이 잘못되었습니다: {e}"),
            FileError::Json(e) => write!(f, "작업 내용을 읽지 못했습니다: {e}"),
            FileError::MissingProject => write!(f, "작업 파일 안에 작업 내용이 없습니다"),
            FileError::TooNew(v) => write!(f, "더 새 판 프로그램으로 저장한 파일입니다(형식 {v})"),
            FileError::BadPath(p) => write!(f, "작업 파일 안 경로가 잘못되었습니다: {p}"),
        }
    }
}

impl std::error::Error for FileError {}

impl From<std::io::Error> for FileError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<zip::result::ZipError> for FileError {
    fn from(e: zip::result::ZipError) -> Self {
        Self::Zip(e)
    }
}
impl From<serde_json::Error> for FileError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains('\\')
        && name.split('/').all(|s| !s.is_empty() && s != "..")
}

/// 조례 제목ㆍ받은 별표 이름 같은 글로 디스크에 쓸 파일 이름 하나를 만든다.
/// Windows가 막는 글자(`/ \ : * ? " < > |`, 제어 문자)는 `_`로, 끝 점ㆍ빈칸은 떼고(「..」도 여기서 빈다),
/// 예약된 이름(CON, NUL, COM1 …)은 앞에 `_`를 붙인다. 폴더 밖을 가리키는 이름은 나올 수 없다.
pub fn safe_file_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_end_matches(['.', ' ']);
    if s.is_empty() {
        return "_".into();
    }
    let stem = s.split('.').next().unwrap_or(s).to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        format!("_{s}")
    } else {
        s.to_string()
    }
}

/// 옆에 임시 파일로 다 쓴 뒤 이름을 바꾼다. 쓰다 멈춰도 원래 파일이 남는다.
pub fn save(path: &Path, project: &Project, files: &Files) -> Result<(), FileError> {
    let tmp = path.with_extension("ordinance.tmp");
    let result = (|| {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&tmp)?);
        let opts =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(PROJECT_JSON, opts)?;
        zip.write_all(&serde_json::to_vec_pretty(project)?)?;
        for (name, bytes) in files {
            if !safe_name(name) {
                return Err(FileError::BadPath(name.clone()));
            }
            zip.start_file(format!("{FILES_DIR}{name}"), opts)?;
            zip.write_all(bytes)?;
        }
        zip.finish()?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return result;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn open(path: &Path) -> Result<(Project, Files), FileError> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?)?;
    let mut project = None;
    let mut files = Files::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        if name == PROJECT_JSON {
            project = Some(serde_json::from_slice::<Project>(&bytes)?);
        } else if let Some(rest) = name.strip_prefix(FILES_DIR) {
            if !safe_name(rest) {
                return Err(FileError::BadPath(name));
            }
            files.insert(rest.to_string(), bytes);
        }
    }
    let project = project.ok_or(FileError::MissingProject)?;
    if project.format_version > FORMAT_VERSION {
        return Err(FileError::TooNew(project.format_version));
    }
    Ok((project, files))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    #[test]
    fn safe_file_name_cannot_escape_or_break_on_windows() {
        assert_eq!(
            safe_file_name("○○군 조례 일부개정조례안 [별지 제1호서식]"),
            "○○군 조례 일부개정조례안 [별지 제1호서식]"
        );
        assert_eq!(
            safe_file_name(r#"a/b\c:d*e?f"g<h>i|j"#),
            "a_b_c_d_e_f_g_h_i_j"
        );
        assert_eq!(safe_file_name("..\\..\\x.hwp"), ".._.._x.hwp");
        assert_eq!(safe_file_name(".."), "_");
        assert_eq!(safe_file_name("이름. "), "이름");
        assert_eq!(safe_file_name("탭\t줄\n"), "탭_줄_");
        assert_eq!(safe_file_name("con.hwpx"), "_con.hwpx");
        assert_eq!(safe_file_name("COM1"), "_COM1");
        assert_eq!(safe_file_name("COMPANY.hwpx"), "COMPANY.hwpx");
    }

    fn sample() -> Project {
        let mut hang = Node::new(2, Kind::Hang);
        hang.text = "이 법은 시험을 목적으로 한다.".into();
        let mut jo = Node::new(1, Kind::Jo);
        jo.number = Some(Num::new(1, 0));
        jo.title = Some("목적".into());
        jo.children = vec![hang];
        let doc = Doc {
            title: "시험법".into(),
            body: vec![jo],
            ..Default::default()
        };
        Project {
            proposal: Proposal {
                reason: "이유".into(),
                main_points: "가. 내용".into(),
            },
            ..Project::new(
                WorkKind::Partial,
                LawKind::Statute("법률".into()),
                "시험법".into(),
                doc.clone(),
                doc,
                3,
            )
        }
    }

    fn tmpdir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ordinance-test-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn save_open_roundtrip() {
        let path = tmpdir("rt").join("a.ordinance");
        let mut files = Files::new();
        files.insert("별표1.hwpx".into(), vec![1, 2, 3]);
        save(&path, &sample(), &files).unwrap();
        let (p, f) = open(&path).unwrap();
        assert_eq!(p, sample());
        assert_eq!(f, files);
        assert!(!path.with_extension("ordinance.tmp").exists());
    }

    #[test]
    fn rejects_bad_paths_and_newer_format() {
        let dir = tmpdir("bad");
        let mut files = Files::new();
        files.insert("../x".into(), vec![]);
        assert!(matches!(
            save(&dir.join("b.ordinance"), &sample(), &files),
            Err(FileError::BadPath(_))
        ));
        assert!(!dir.join("b.ordinance").exists());

        let mut newer = sample();
        newer.format_version = FORMAT_VERSION + 1;
        let path = dir.join("c.ordinance");
        save(&path, &newer, &Files::new()).unwrap();
        assert!(matches!(open(&path), Err(FileError::TooNew(_))));
    }
}
