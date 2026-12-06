//! 화면 한 개의 작업 상태와 명령. Tauri 없이도 돌아간다(시험ㆍ `--serve`).
//!
//! 화면은 명령 이름과 값을 보내고, 고치는 명령은 늘 「보일 것 전부」(`view::build`)를 돌려받는다.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ordinance_core::file::{self, Files};
use ordinance_core::history::History;
use ordinance_core::import::api::ApiError;
use ordinance_core::import::xml::{ImportError, Imported};
use ordinance_core::import::{text::read_text_file, web};
use ordinance_core::model::*;
use ordinance_core::textmode::tidy_chars;
use ordinance_core::{annex_text, old_addenda, ops, rules};
use serde_json::{Value, json};

use crate::official::{self, Found};
use crate::{parts, view};

mod annex;
mod edit;
mod store;

pub(crate) const NO_WORK: &str = "열린 작업이 없습니다";

const RECENT_FILE: &str = "recent.json";
const RECENT_MAX: usize = 10;
/// 1분마다 쓰는 임시 저장(④ 6번). 저장하거나 닫으면 지운다.
const AUTOSAVE: &str = "autosave.ordinance";
const AUTOSAVE_INFO: &str = "autosave.json";

pub struct Work {
    pub hist: History,
    pub files: Files,
    pub path: Option<PathBuf>,
    saved: Project,
    /// 같은 칸을 이어 치면 되돌리기 한 번에 묶는다.
    typing: Option<String>,
    /// 한글로 열어 둔 별표ㆍ서식: (별표 ID, 꺼내 둔 파일, 꺼낸 때 고친 시각).
    pub watch: Vec<(NodeId, PathBuf, Option<SystemTime>)>,
    /// 이번에 만든 한글 파일들(「한글로 열기 / 폴더 열기」는 이것만 연다).
    pub made: Vec<PathBuf>,
    /// 별표 원본을 받지 못한 것 등 작업을 열 때 생긴 알림.
    pub notes: Vec<String>,
    /// 임시 저장에서 되살린 작업은 저장 전까지 늘 「저장 안 함」.
    force_dirty: bool,
}

impl Work {
    fn new(p: Project, files: Files, path: Option<PathBuf>) -> Self {
        // 별표 파일 칸 글은 작업을 열 때 한 번 읽어 둔다(칸 단위 개정문). 옛 작업 파일에는 없다.
        let p = annex_text::fill(&p, &files);
        Self {
            saved: p.clone(),
            hist: History::new(p),
            files,
            path,
            typing: None,
            watch: Vec::new(),
            made: Vec::new(),
            notes: Vec::new(),
            force_dirty: false,
        }
    }

    pub fn project(&self) -> &Project {
        self.hist.current()
    }

    /// 다음 입력이 앞 판과 묶이지 않게.
    pub fn clear_typing(&mut self) {
        self.typing = None;
    }

    pub fn dirty(&self) -> bool {
        self.force_dirty || self.hist.current() != &self.saved
    }
}

pub struct Session {
    pub(crate) data_dir: PathBuf,
    pub(crate) settings: crate::settings::Settings,
    /// 서류 자리에서 고른 서류.
    pub(crate) doc: String,
    /// 이름으로 받았지만 아직 작업을 시작하지 않은 조례.
    pending: Option<Imported>,
    pub work: Option<Work>,
    /// 화면이 알려 주는 오늘(`yyyyMMdd`). 이 컴퓨터 시각대를 따른다.
    pub today: String,
    /// 「참고」 탭에서 받아 둔 개정 이력.
    pub(crate) revs: Option<crate::ref_cmds::Revs>,
    pub(crate) spell: crate::spell_cmds::Spell,
    /// 「다른 시군 같은 조」 검색 결과.
    pub(crate) sim_hits: crate::similar_cmds::Hits,
}

type Res = Result<Value, String>;

pub(crate) fn arg_str<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    a.get(k)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("값 「{k}」이 없습니다"))
}

fn arg_id(a: &Value) -> Result<NodeId, String> {
    a.get("id")
        .and_then(Value::as_u64)
        .map(|v| v as NodeId)
        .ok_or_else(|| "고를 칸이 없습니다".into())
}

fn work_kind(s: &str) -> Result<WorkKind, String> {
    match s {
        "Partial" => Ok(WorkKind::Partial),
        "Full" => Ok(WorkKind::Full),
        "Repeal" => Ok(WorkKind::Repeal),
        "Enactment" => Ok(WorkKind::Enactment),
        _ => Err(format!("모르는 작업 종류: {s}")),
    }
}

pub fn kind_of(s: &str) -> Option<Kind> {
    Some(match s {
        "Pyeon" => Kind::Pyeon,
        "Jang" => Kind::Jang,
        "Jeol" => Kind::Jeol,
        "Gwan" => Kind::Gwan,
        "Jo" => Kind::Jo,
        "Hang" => Kind::Hang,
        "Ho" => Kind::Ho,
        "Mok" => Kind::Mok,
        "Sub1" => Kind::Sub1,
        "Sub2" => Kind::Sub2,
        "Sub3" => Kind::Sub3,
        "Sub4" => Kind::Sub4,
        "Text" => Kind::Text,
        _ => return None,
    })
}

/// 「…규칙」이면 규칙, 그 밖은 조례.
fn local_kind(title: &str) -> LawKind {
    LawKind::Local(
        if title.trim_end().ends_with("규칙") {
            "규칙"
        } else {
            "조례"
        }
        .into(),
    )
}

fn new_project(
    work: WorkKind,
    law_kind: LawKind,
    name: &str,
    current: Doc,
    next_id: NodeId,
) -> Project {
    Project::new(
        work,
        law_kind,
        name.into(),
        current.clone(),
        current,
        next_id,
    )
}

/// 텍스트 파일 글. UTF-8(앞 BOM 포함)만 받는다.
fn decode_text(bytes: &[u8]) -> Result<String, String> {
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8(b.to_vec()).map_err(|_| "글자 모양이 UTF-8이 아닌 텍스트 파일입니다. 메모장에서 「UTF-8」로 다시 저장해 넣어 주세요".into())
}

/// 새 조례(제정): 빈 조 하나로 시작한다.
fn enactment(name: &str) -> Project {
    let doc = Doc {
        title: name.into(),
        ..Default::default()
    };
    let p = new_project(WorkKind::Enactment, local_kind(name), name, doc, 1);
    let (p, _) = ops::insert_at(&p, None, 0, Kind::Jo).expect("최상위 조");
    p
}

impl Session {
    pub fn new(data_dir: PathBuf) -> Self {
        let settings = crate::settings::Settings::load(&data_dir);
        let doc = if settings.affil == "council" {
            "council_notice"
        } else {
            "office_notice"
        }
        .to_string();
        Self {
            data_dir,
            settings,
            doc,
            pending: None,
            work: None,
            today: String::new(),
            revs: None,
            spell: Default::default(),
            sim_hits: None,
        }
    }

    pub fn call(&mut self, cmd: &str, a: &Value) -> Res {
        self.run(cmd, a).map_err(|e| plain_error(&e))
    }

    fn run(&mut self, cmd: &str, a: &Value) -> Res {
        match cmd {
            "home" => {
                if let Some(t) = a.get("today").and_then(Value::as_str) {
                    self.today = t.to_string();
                }
                let recover = (self.work.is_none() && self.data_dir.join(AUTOSAVE).exists())
                    .then(|| self.autosave_info());
                Ok(
                    json!({ "version": env!("CARGO_PKG_VERSION"), "recent": self.recent_list(), "working": self.work.is_some(), "settings": self.settings.json(), "needSetup": self.settings.local.trim().is_empty(), "recover": recover }),
                )
            }
            "fetch" => match a.get("seq").and_then(Value::as_str) {
                Some(seq) => self.fetch_seq(seq),
                None => self.fetch(arg_str(a, "name")?),
            },
            "import_text" => self.import_text(Path::new(arg_str(a, "path")?)),
            "begin" => self.begin(work_kind(arg_str(a, "work")?)?),
            "new" => {
                let name = arg_str(a, "name")?.trim();
                if name.is_empty() {
                    return Err("조례 이름을 적어 주세요".into());
                }
                let p = crate::docs::seed(&enactment(name), &self.settings);
                self.work = Some(Work::new(p, Files::new(), None));
                self.view()
            }
            "open" => self.open(Path::new(arg_str(a, "path")?)),
            "close" => {
                self.work = None;
                self.drop_autosave();
                Ok(Value::Null)
            }
            "autosave" => self.autosave(),
            "recover" => self.recover(),
            "discard_recover" => {
                self.drop_autosave();
                Ok(Value::Null)
            }
            "replace_all" => self.replace_all(a),
            "view" => self.view(),
            _ => match self
                .docs_call(cmd, a)
                .or_else(|| self.text_call(cmd, a))
                .or_else(|| self.check_call(cmd, a))
                .or_else(|| self.ref_call(cmd, a))
                .or_else(|| self.spell_call(cmd, a))
                .or_else(|| self.similar_call(cmd, a))
            {
                Some(r) => r,
                None => self.edit(cmd, a),
            },
        }
    }

    fn work(&mut self) -> Result<&mut Work, String> {
        self.work.as_mut().ok_or_else(|| NO_WORK.into())
    }

    pub fn view(&mut self) -> Res {
        let today = self.today.clone();
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        Ok(view::build(w, &today, &self.settings, &self.doc))
    }

    fn fetch(&mut self, name: &str) -> Res {
        let name = name.trim();
        if name.is_empty() {
            return Err("조례 이름을 적어 주세요".into());
        }
        // 인증키가 있으면 공식 창구 먼저. 못 받으면 알림을 달고 검색 화면으로.
        let mut note = None;
        if let Some(c) = official::client(&self.settings.oc, &self.data_dir) {
            match official::find(&c, name) {
                Ok(Found::One(got)) => return Ok(self.hold_via(*got, "official", None)),
                Ok(Found::List(total, hits)) => return Ok(hit_list(total, &hits)),
                Ok(Found::None) => {}
                Err(e) => note = Some(official::fallback_note(&e)),
            }
        }
        // 이름이 꼭 맞으면 바로 받고, 아니면 검색 목록을 보여 고르게 한다.
        match web::fetch(name, &self.today) {
            Ok(got) => return Ok(self.hold_via(got, "page", note)),
            Err(ApiError::Import(ImportError::NotLaw(_))) => {}
            Err(e) => return Err(e.to_string()),
        }
        let (mut total, mut hits) = web::search(name).map_err(|e| e.to_string())?;
        // 「경상북도 봉화군 …」처럼 조례 이름에 없는 시ㆍ도 이름을 앞에 붙였으면 떼고 한 번 더.
        if let (true, Some((_, rest))) = (hits.is_empty(), name.split_once(' ')) {
            (total, hits) = web::search(rest).map_err(|e| e.to_string())?;
        }
        match hits.as_slice() {
            [] => Err(format!(
                "찾은 조례ㆍ규칙이 없습니다: 「{name}」. 낱말을 줄이거나 텍스트 파일로 넣어 주세요"
            )),
            [one] => self.fetch_seq(&one.seq),
            _ => Ok(hit_list(total, &hits)),
        }
    }

    fn fetch_seq(&mut self, seq: &str) -> Res {
        let mut note = None;
        if let Some(c) = official::client(&self.settings.oc, &self.data_dir)
            && seq.bytes().all(|b| b.is_ascii_digit())
        {
            match official::by_seq(&c, seq) {
                Ok(got) => return Ok(self.hold_via(got, "official", None)),
                Err(e) => note = Some(official::fallback_note(&e)),
            }
        }
        let got = web::fetch_seq(seq, &self.today).map_err(|e| e.to_string())?;
        Ok(self.hold_via(got, "page", note))
    }

    /// via: official(공식 창구) | page(검색 화면). note: 공식 창구로 못 받은 까닭.
    fn hold_via(&mut self, got: Imported, via: &str, note: Option<String>) -> Value {
        let mut out = preview(&got);
        out["via"] = json!(via);
        if let Some(n) = note {
            out["note"] = json!(n);
        }
        self.pending = Some(got);
        out
    }

    fn import_text(&mut self, path: &Path) -> Res {
        let bytes = std::fs::read(path).map_err(|e| format!("파일을 읽지 못했습니다: {e}"))?;
        let src = decode_text(&bytes)?;
        let mut next = 1;
        let doc = read_text_file(&src, &mut next);
        if doc.body.is_empty() {
            return Err("파일에서 조문을 찾지 못했습니다. 자치법규정보시스템 「저장 → 텍스트」로 받은 파일인지 확인해 주세요".into());
        }
        let title = doc.title.clone();
        let p = new_project(WorkKind::Partial, local_kind(&title), &title, doc, next);
        let got = Imported {
            project: p,
            attachments: Vec::new(),
        };
        let out = preview(&got);
        self.pending = Some(got);
        Ok(out)
    }

    fn begin(&mut self, kind: WorkKind) -> Res {
        let got = self
            .pending
            .take()
            .ok_or("먼저 조례를 찾거나 텍스트 파일을 넣어 주세요")?;
        let mut p = got.project;
        p.meta.work_kind = kind;
        p.current = ordinance_core::textmode::law_marks(&p.current);
        p.revised = ordinance_core::textmode::law_marks(&p.revised);
        let mut files = Files::new();
        let mut notes = Vec::new();
        for at in &got.attachments {
            match web::download(at) {
                Ok((name, bytes)) => {
                    let name = format!("{}_{}", at.annex_id, name);
                    for a in p
                        .current
                        .annexes
                        .iter_mut()
                        .chain(p.revised.annexes.iter_mut())
                        .filter(|a| a.id == at.annex_id)
                    {
                        a.file = Some(name.clone());
                    }
                    files.insert(name, bytes);
                }
                Err(e) => notes.push(format!(
                    "「{}」 원본 파일을 받지 못했습니다: {e}",
                    at.file_name
                )),
            }
        }
        let p = crate::docs::seed(&p, &self.settings);
        let mut w = Work::new(p, files, None);
        w.notes = notes;
        self.work = Some(w);
        self.view()
    }

    fn open(&mut self, path: &Path) -> Res {
        let (p, files) = file::open(path).map_err(|e| e.to_string())?;
        self.work = Some(Work::new(p, files, Some(path.to_path_buf())));
        self.remember(path);
        self.view()
    }

    fn save(&mut self, path: Option<&str>) -> Res {
        let w = self.work()?;
        let path = match path {
            Some(p) => PathBuf::from(p),
            None => w.path.clone().ok_or("저장할 곳을 골라 주세요")?,
        };
        let p = w.project();
        let used: std::collections::HashSet<&String> = p
            .current
            .annexes
            .iter()
            .chain(p.revised.annexes.iter())
            .filter_map(|a| a.file.as_ref())
            .collect();
        let files: Files = w
            .files
            .iter()
            .filter(|(k, _)| used.contains(k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        file::save(&path, w.project(), &files).map_err(|e| e.to_string())?;
        w.saved = w.project().clone();
        w.path = Some(path.clone());
        w.typing = None;
        w.force_dirty = false;
        self.drop_autosave();
        self.remember(&path);
        self.view()
    }
}

/// 이 컴퓨터에서 그 파일을 여는 프로그램으로 연다.
pub(crate) fn open_external(path: &Path) -> Result<(), String> {
    let mut c = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg(path);
        c
    } else if cfg!(windows) {
        // cmd를 거치지 않는다(이름 속 기호가 명령으로 읽히지 않게).
        let mut c = std::process::Command::new("explorer");
        c.arg(path);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    c.spawn()
        .map(|_| ())
        .map_err(|e| format!("파일을 열지 못했습니다: {e}"))
}

fn hit_list(total: usize, hits: &[web::Hit]) -> Value {
    json!({
        "total": total,
        "hits": hits.iter().map(|h| json!({ "seq": h.seq, "area": h.area, "title": h.title, "kind": h.kind, "number": h.number, "date": h.date })).collect::<Vec<_>>(),
    })
}

fn preview(got: &Imported) -> Value {
    let p = &got.project;
    let jo = {
        let mut n = 0;
        walk(&p.current.body, &mut |x, _| {
            n += (x.kind == Kind::Jo) as usize
        });
        n
    };
    let src = p.meta.source.as_ref();
    json!({
        "title": p.current.title,
        "effective": src.map(|s| s.effective_date.clone()).unwrap_or_default(),
        "promulgation": src.map(|s| s.promulgation_no.clone()).unwrap_or_default(),
        "jo": jo,
        "annexes": p.current.annexes.len(),
        "fromWeb": src.is_some(),
        "lawKind": match &p.meta.law_kind { LawKind::Local(k) => k.as_str(), _ => "" },
    })
}

/// 운영체제ㆍ인터넷이 돌려준 영어 기술 글을 담당자가 알아볼 말로 바꾼다. 모르는 글은 그대로 둔다.
fn plain_error(e: &str) -> String {
    // 3: 윈도우에서 폴더까지 없을 때.
    const NO_FILE: [&str; 3] = ["os error 2)", "os error 3)", "No such file"];
    const DENIED: [&str; 2] = ["os error 13)", "Permission denied"];
    const OFFLINE: [&str; 8] = [
        "Connection refused",
        "timed out",
        "Network is unreachable",
        "failed to lookup",
        "dns error",
        "os error 8)",
        "os error 51)",
        "os error 60)",
    ];
    let has = |list: &[&str]| list.iter().any(|x| e.contains(x));
    if has(&NO_FILE) {
        "파일을 찾지 못했습니다. 파일이 그 자리에 있는지 확인해 주세요".into()
    } else if has(&DENIED) {
        "파일을 열 권한이 없습니다. 다른 폴더에 복사한 뒤 넣어 주세요".into()
    } else if has(&OFFLINE) {
        "인터넷에 연결하지 못했습니다. 인터넷이 되는지 확인하거나, 처음 화면의 「텍스트 파일 넣기」로 넣어 주세요".into()
    } else {
        e.to_string()
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn os_errors_become_plain_words() {
        assert!(
            plain_error("No such file or directory (os error 2)")
                .starts_with("파일을 찾지 못했습니다")
        );
        assert!(
            plain_error("io: Connection refused (os error 61)")
                .starts_with("인터넷에 연결하지 못했습니다")
        );
        assert_eq!(plain_error("열린 작업이 없습니다"), "열린 작업이 없습니다");
        let mut s = Session::new(std::env::temp_dir().join("od-plain-error-test"));
        let e = s
            .call("import_text", &json!({ "path": "/없는/파일.txt" }))
            .unwrap_err();
        assert!(e.starts_with("파일을 찾지 못했습니다"), "{e}");
    }
    use super::annex::fresh_name;
    use super::*;

    fn session_with(src: &str) -> Session {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("ordinance-app-test-{}-{n}", std::process::id()));
        let mut s = Session::new(dir.clone());
        s.today = "20261127".into();
        let path = dir.join("t.txt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, src).unwrap();
        s.call("import_text", &json!({ "path": path })).unwrap();
        s.call("begin", &json!({ "work": "Partial" })).unwrap();
        s
    }

    const SRC: &str = "○○군 시험 조례\n제1조(목적) 이 조례는 시험을 목적으로 한다.\n제2조(지원) ① 군수는 지원할 수 있다.\n② 지원 대상은 다음 각 호와 같다.\n1. 노인\n2. 아동\n부칙\n이 조례는 공포한 날부터 시행한다.";

    fn first_hang(s: &Session, jo: usize) -> NodeId {
        s.work.as_ref().unwrap().project().revised.body[jo].children[0].id
    }

    /// 칸에 붙여 넣은 비슷한 글자(키보드 가운뎃점, 전각 괄호)는 법령 글자로 들어가고 한글 파일에도 그렇게 나온다.
    #[test]
    fn typed_look_alike_characters_are_tidied() {
        let mut s = session_with(SRC);
        let id = first_hang(&s, 1);
        s.call(
            "set_text",
            &json!({ "id": id, "text": "군수는 보건·복지（노인）를 지원할 수 있다." }),
        )
        .unwrap();
        let p = s.work.as_ref().unwrap().project().clone();
        assert_eq!(
            find(&p.revised.body, id).unwrap().text,
            "군수는 보건ㆍ복지(노인)를 지원할 수 있다."
        );
        let (blocks, _) = ordinance_hwpx::part::blocks(
            &p,
            &ordinance_core::amend::Settings::default(),
            "20261129",
            ordinance_hwpx::part::Part::Amend,
        );
        let out = ordinance_hwpx::part::make(blocks, None).unwrap();
        let xml: String = ordinance_hwpx::package::read(&out.bytes)
            .unwrap()
            .iter()
            .filter(|e| e.name.starts_with("Contents/section"))
            .map(|e| String::from_utf8_lossy(&e.data).into_owned())
            .collect();
        assert!(xml.contains("보건ㆍ복지(노인)"), "한글 파일 글");
    }

    /// 글 모드에 빈 글이나 조 없는 글을 넣으면 거절하고 본문은 그대로다(모든 조가 삭제 자리로 바뀌지 않게).
    #[test]
    fn text_apply_without_jo_is_refused() {
        let mut s = session_with(SRC);
        let before = s.work.as_ref().unwrap().project().clone();
        for bad in ["", "   ", "아무 조도 없는 글이다."] {
            assert!(
                s.call("text_apply", &json!({ "text": bad })).is_err(),
                "{bad:?}"
            );
            assert_eq!(s.work.as_ref().unwrap().project(), &before);
        }
    }

    /// 장이 있는 조례에서 「맨 앞에 조 넣기」는 제1장 안 첫 조 앞에 넣는다(장 제목보다 앞에 두면 개정문으로 나타낼 수 없다).
    #[test]
    fn insert_first_goes_inside_first_jang() {
        let mut s = session_with(
            "○○군 시험 조례\n제1장 총칙\n제1조(목적) 목적이다.\n제2장 보칙\n제2조(위임) 위임한다.",
        );
        s.call("insert_first", &json!({})).unwrap();
        let p = s.work.as_ref().unwrap().project();
        assert_eq!(p.revised.body.len(), 2);
        assert_eq!(p.revised.body[0].kind, Kind::Jang);
        assert_eq!(p.revised.body[0].children.len(), 2);
        assert!(
            p.current.body[0]
                .children
                .iter()
                .all(|c| c.id != p.revised.body[0].children[0].id)
        );
    }

    #[test]
    fn typing_same_field_is_one_undo_step() {
        let mut s = session_with(SRC);
        let id = first_hang(&s, 0);
        for t in [
            "이 조례는 시",
            "이 조례는 시험과",
            "이 조례는 시험과 연습을 목적으로 한다.",
        ] {
            s.call("set_text", &json!({ "id": id, "text": t })).unwrap();
        }
        let v = s.call("view", &json!({})).unwrap();
        assert!(
            v["amend"]["plain"]
                .as_str()
                .unwrap()
                .contains("“시험”을 “시험과 연습”으로"),
            "{}",
            v["amend"]["plain"]
        );
        s.call("undo", &json!({})).unwrap();
        let p = s.work.as_ref().unwrap().project();
        assert_eq!(p.revised, p.current);
    }

    #[test]
    fn insert_ho_under_selected_ho_goes_after_it() {
        let mut s = session_with(SRC);
        let ho1 = s.work.as_ref().unwrap().project().revised.body[1].children[1].children[0].id;
        let v = s
            .call("insert", &json!({ "id": ho1, "kind": "Ho" }))
            .unwrap();
        let new = v["focus"].as_u64().unwrap() as NodeId;
        let hang2 = &s.work.as_ref().unwrap().project().revised.body[1].children[1];
        assert_eq!(hang2.children[1].id, new);
        let line = v["blocks"][1]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["id"] == new)
            .unwrap();
        // 일부개정에서 사이에 넣으면 가지번호.
        assert_eq!(line["label"], "1의2.");
        assert_eq!(line["status"], "new");
    }

    /// 엔터로 넣으면 가지번호 대신 새 번호를 받고 뒤 번호가 밀린다(사용자 결정 2026-11-28).
    #[test]
    fn enter_insert_takes_next_number_and_pushes_rest() {
        let mut s = session_with(SRC);
        let ho1 = s.work.as_ref().unwrap().project().revised.body[1].children[1].children[0].id;
        let v = s
            .call("insert", &json!({ "id": ho1, "kind": "Ho", "shift": true }))
            .unwrap();
        let labels: Vec<&str> = v["blocks"][1]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|l| l["kind"] == "Ho")
            .map(|l| l["label"].as_str().unwrap())
            .collect();
        assert_eq!(labels, ["1.", "2.", "3."]);
        assert!(
            v["amend"]["plain"].as_str().unwrap().contains(
                "제2조제2항제2호를 제3호로 하고, 같은 항에 제2호를 다음과 같이 신설한다."
            )
        );
        let id = first_hang(&s, 0);
        let v = s
            .call("insert", &json!({ "id": id, "kind": "Jo", "shift": true }))
            .unwrap();
        let jos: Vec<&str> = v["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["lines"][0]["label"].as_str().unwrap())
            .collect();
        assert_eq!(jos, ["제1조", "제2조", "제3조"]);
    }

    #[test]
    fn insert_jo_from_inside_hang_goes_after_its_jo() {
        let mut s = session_with(SRC);
        let id = first_hang(&s, 0);
        let v = s
            .call("insert", &json!({ "id": id, "kind": "Jo" }))
            .unwrap();
        let blocks = v["blocks"].as_array().unwrap();
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[1]["lines"][0]["label"], "제1조의2");
    }

    #[test]
    fn save_then_open_keeps_work_and_recent_list() {
        let mut s = session_with(SRC);
        let id = first_hang(&s, 0);
        s.call("set_text", &json!({ "id": id, "text": "바꾼 글이다." }))
            .unwrap();
        assert_eq!(s.call("view", &json!({})).unwrap()["meta"]["dirty"], true);
        let path = s.data_dir.join("작업.ordinance");
        let v = s.call("save", &json!({ "path": path })).unwrap();
        assert_eq!(v["meta"]["dirty"], false);
        let mut t = Session::new(s.data_dir.clone());
        let home = t.call("home", &json!({ "today": "20261127" })).unwrap();
        assert_eq!(home["recent"][0]["name"], "작업");
        t.call("open", &json!({ "path": path })).unwrap();
        assert_eq!(
            t.work.as_ref().unwrap().project(),
            s.work.as_ref().unwrap().project()
        );
    }

    #[test]
    fn refused_edit_says_why_and_changes_nothing() {
        let mut s = session_with(SRC);
        let jo1 = s.work.as_ref().unwrap().project().revised.body[0].id;
        assert_eq!(
            s.call("up", &json!({ "id": jo1 })).unwrap_err(),
            "더 옮길 자리가 없습니다"
        );
        assert_eq!(
            s.call("view", &json!({})).unwrap()["meta"]["canUndo"],
            false
        );
    }

    #[test]
    fn crash_recovery_reopens_unsaved_work() {
        let mut s = session_with(SRC);
        let id = first_hang(&s, 0);
        s.call("set_text", &json!({ "id": id, "text": "고친 글이다." }))
            .unwrap();
        s.call("autosave", &json!({})).unwrap();
        let mut t = Session::new(s.data_dir.clone());
        let home = t.call("home", &json!({ "today": "20261127" })).unwrap();
        assert!(home["recover"].is_object());
        let v = t.call("recover", &json!({})).unwrap();
        assert_eq!(v["meta"]["dirty"], true);
        assert_eq!(
            t.work.as_ref().unwrap().project(),
            s.work.as_ref().unwrap().project()
        );
        t.call("close", &json!({})).unwrap();
        assert!(t.call("home", &json!({})).unwrap()["recover"].is_null());
    }

    #[test]
    fn replace_all_with_bulk_makes_one_sentence() {
        let mut s = session_with(SRC);
        let v = s
            .call(
                "replace_all",
                &json!({ "from": "지원", "to": "보조", "bulk": true }),
            )
            .unwrap();
        assert_eq!(v["said"][0], "3곳을 바꿨습니다", "제2조 제목과 두 항");
        let plain = v["amend"]["plain"].as_str().unwrap();
        assert!(plain.contains("“지원”을 각각 “보조”로 한다"), "{plain}");
        s.call("undo", &json!({})).unwrap();
        assert!(s.work.as_ref().unwrap().project().choices.bulk.is_empty());
    }

    #[test]
    fn new_annex_file_names_never_overwrite() {
        let mut files = Files::new();
        files.insert("7_0.hwpx".into(), vec![1]);
        files.insert("7_2.hwpx".into(), vec![2]);
        assert_eq!(fresh_name(&files, "7", "hwpx"), "7_1.hwpx");
        files.insert("7_1.hwpx".into(), vec![3]);
        assert_eq!(fresh_name(&files, "7", "hwpx"), "7_3.hwpx");
    }

    #[test]
    fn annex_with_foreign_file_type_is_not_opened() {
        let mut s = session_with(SRC);
        let w = s.work.as_mut().unwrap();
        let (p, id) = ops::add_annex(
            w.project(),
            AnnexKind::Seosik,
            Num::new(1, 0),
            "x",
            Some("x.bat".into()),
        );
        w.files.insert("x.bat".into(), b"echo".to_vec());
        w.hist.push(p);
        assert!(
            s.call("annex_open", &json!({ "id": id }))
                .unwrap_err()
                .contains("한글 파일")
        );
    }

    /// 현행 별표 파일의 한 칸만 고친 파일로 바꾸면 그 칸만 고치는 문장(견본 별표, 칸 글 「복무확인서 1부」→「2부」).
    #[test]
    fn replacing_annex_with_one_cell_changed() {
        let dir = std::env::temp_dir().join(format!("annex-cell-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cur = std::fs::read("tests/data/annex.hwpx").unwrap();
        let rev = {
            use ordinance_hwpx::package;
            let mut entries = package::read(&cur).unwrap();
            let x = package::text(&entries, "Contents/section0.xml")
                .unwrap()
                .replacen("복무확인서 1부", "복무확인서 2부", 1);
            package::set_text(&mut entries, "Contents/section0.xml", x);
            package::write(&entries).unwrap()
        };
        let path = dir.join("고침.hwpx");
        std::fs::write(&path, rev).unwrap();
        let mut s = session_with(SRC);
        let w = s.work.as_mut().unwrap();
        let (mut p, id) = ops::add_annex(
            w.project(),
            AnnexKind::Byeolpyo,
            Num::new(1, 0),
            "구비서류",
            Some("a.hwpx".into()),
        );
        p.current.annexes = p.revised.annexes.clone();
        w.files.insert("a.hwpx".into(), cur);
        w.hist.push(annex_text::fill(&p, &w.files));
        let v = s
            .call(
                "annex_replace",
                &json!({ "id": id, "path": path.to_string_lossy() }),
            )
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            v["amend"]["plain"]
                .as_str()
                .unwrap()
                .contains("별표 1 중 “복무확인서 1부”를 “복무확인서 2부”로 한다."),
            "{}",
            v["amend"]["plain"]
        );
    }

    #[test]
    fn non_utf8_text_file_is_refused_plainly() {
        assert!(
            decode_text(&[0xC1, 0xB6, 0xB7, 0xCA])
                .unwrap_err()
                .contains("UTF-8")
        );
    }
}
