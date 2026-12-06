//! 서류 만들기(④): 서류 넷의 값 칸, 미리 보기 글, 한글 파일 만들기.
//! 값은 작업 파일(`Choices.docs`)에 남는다. 서류끼리 같은 값은 한 번만 적는다(입법예고 기간 → 의안).

use std::path::{Path, PathBuf};

use ordinance_core::amend::Settings as AmendSettings;
use ordinance_core::bill::{self, BillInfo, Submitter};
use ordinance_core::date;
use ordinance_core::file::Files;
use ordinance_core::model::{Project, WorkKind};
use ordinance_core::notice::{self, COUNCIL_DAYS, Contact, Issuer, NoticeInfo, OPINION_DAYS};
use ordinance_hwpx as hwpx;
use ordinance_hwpx::part::Part;
use serde_json::{Value, json};

use crate::settings::Settings;

pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    /// text | date | lines
    pub kind: &'static str,
    /// 「나중에 매겨도 됨」(공고 번호ㆍ의안번호).
    pub later: bool,
    pub hint: &'static str,
}

const fn field(
    key: &'static str,
    label: &'static str,
    kind: &'static str,
    later: bool,
    hint: &'static str,
) -> Field {
    Field {
        key,
        label,
        kind,
        later,
        hint,
    }
}

const CONTACT: [Field; 5] = [
    field(
        "contact.dept",
        "부서",
        "text",
        false,
        "설정에서 온 값입니다. 이 작업에서만 바꿀 수 있습니다",
    ),
    field("contact.email", "전자우편", "text", false, ""),
    field("contact.address", "주소", "text", false, ""),
    field("contact.fax", "팩스", "text", false, ""),
    field("contact.phone", "전화", "text", false, ""),
];

pub const DOCS: [&str; 4] = [
    "office_notice",
    "council_notice",
    "office_bill",
    "council_bill",
];

pub fn fields(doc: &str) -> Vec<Field> {
    let mut v = match doc {
        "office_notice" => vec![
            field(
                "on.no",
                "공고 번호",
                "text",
                true,
                "예: 2026-960. 비우면 번호 자리를 비워 둡니다",
            ),
            field("on.date", "공고일", "date", false, ""),
            field(
                "on.deadline",
                "의견 마감일",
                "date",
                false,
                "비우면 공고일 다음 날부터 20일째 날(쉬는 날이면 그다음 날)",
            ),
        ],
        "council_notice" => vec![
            field("cn.no", "공고 번호", "text", true, "예: 2026-19"),
            field("cn.date", "공고일", "date", false, ""),
            field(
                "cn.deadline",
                "의견 마감일",
                "date",
                false,
                "비우면 공고일 다음 날부터 5일째 날",
            ),
            field(
                "cn.proposer",
                "대표발의 의원",
                "text",
                false,
                "군청이 낸 안이면 비웁니다",
            ),
        ],
        "office_bill" => vec![
            field("ob.no", "의안번호", "text", true, "의회 사무과가 매깁니다"),
            field("ob.date", "제출일", "date", false, ""),
            field(
                "bill.laws",
                "관계법령",
                "text",
                false,
                "예: 「노인복지법」 제4조",
            ),
            field(
                "bill.budget",
                "예산조치",
                "text",
                false,
                "예: 별도 조치 필요 없음",
            ),
            field(
                "ob.consult",
                "합의",
                "lines",
                false,
                "줄마다 하나. 예: 1) 규제심사: 해당 없음",
            ),
            field(
                "ob.from",
                "입법예고 첫날",
                "date",
                false,
                "군청 입법예고 공고일에서 옵니다",
            ),
            field(
                "ob.to",
                "입법예고 마감일",
                "date",
                false,
                "군청 입법예고 마감일에서 옵니다",
            ),
            field(
                "ob.result",
                "입법예고 결과",
                "text",
                false,
                "비우면 「의견 없음」",
            ),
        ],
        "council_bill" => vec![
            field("mb.no", "의안번호", "text", true, "의회 사무과가 매깁니다"),
            field("mb.date", "발의일", "date", false, ""),
            field(
                "mb.movers",
                "발의 의원",
                "lines",
                false,
                "줄마다 한 사람. 첫 사람이 대표발의",
            ),
            field(
                "mb.supporters",
                "찬성 의원",
                "lines",
                false,
                "줄마다 한 사람",
            ),
            field(
                "bill.laws",
                "관계법령",
                "text",
                false,
                "예: 「노인복지법」 제4조",
            ),
            field(
                "bill.budget",
                "예산조치",
                "text",
                false,
                "예: 별도 조치 필요 없음",
            ),
            field(
                "mb.from",
                "입법예고 첫날",
                "date",
                false,
                "의회 입법예고 공고일에서 옵니다",
            ),
            field(
                "mb.to",
                "입법예고 마감일",
                "date",
                false,
                "의회 입법예고 마감일에서 옵니다",
            ),
            field(
                "mb.result",
                "입법예고 결과",
                "text",
                false,
                "비우면 「의견 없음」",
            ),
        ],
        _ => vec![],
    };
    if doc.ends_with("notice") {
        v.extend(CONTACT);
    }
    v
}

pub fn doc_word(doc: &str) -> &'static str {
    match doc {
        "office_notice" => "입법예고문",
        "council_notice" => "의회 입법예고문",
        "office_bill" => "조례안 의안(제출)",
        _ => "조례안 의안(발의)",
    }
}

/// 값과 어디서 왔는지: "" 이 작업에서 적음, "settings" 설정, "auto" 다른 서류에서.
pub fn value(p: &Project, s: &Settings, key: &str) -> (String, &'static str) {
    let own = p.choices.docs.get(key).cloned().unwrap_or_default();
    // 연락처는 작업을 시작할 때 설정 값으로 채우므로, 작업에서 비운 칸은 빈 채로 둔다.
    let kept_contact = key.starts_with("contact.") && p.choices.docs.contains_key(key);
    if !own.is_empty() || kept_contact {
        let from_settings = key
            .strip_prefix("contact.")
            .is_some_and(|k| setting(s, k) == own);
        return (own, if from_settings { "settings" } else { "" });
    }
    let get = |k: &str| p.choices.docs.get(k).cloned().unwrap_or_default();
    let auto = match key {
        k if k.starts_with("contact.") => return (setting(s, &k["contact.".len()..]), "settings"),
        "ob.from" => get("on.date"),
        "ob.to" => non_empty(get("on.deadline"))
            .or_else(|| date::deadline_in(&get("on.date"), OPINION_DAYS))
            .unwrap_or_default(),
        "mb.from" => get("cn.date"),
        "mb.to" => non_empty(get("cn.deadline"))
            .or_else(|| date::deadline_in(&get("cn.date"), COUNCIL_DAYS))
            .unwrap_or_default(),
        _ => String::new(),
    };
    let src = if auto.is_empty() { "" } else { "auto" };
    (auto, src)
}

fn non_empty(s: String) -> Option<String> {
    (!s.trim().is_empty()).then_some(s)
}

fn setting(s: &Settings, k: &str) -> String {
    match k {
        "dept" => s.dept.clone(),
        "email" => s.email.clone(),
        "address" => s.address.clone(),
        "fax" => s.fax.clone(),
        "phone" => s.phone.clone(),
        _ => String::new(),
    }
}

fn trimmed_value(p: &Project, s: &Settings, key: &str) -> String {
    value(p, s, key).0.trim().to_string()
}

fn lines(t: &str) -> Vec<String> {
    t.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

fn notice_info(p: &Project, s: &Settings, doc: &str) -> NoticeInfo {
    let k = if doc == "office_notice" { "on" } else { "cn" };
    let contact = Contact {
        dept: trimmed_value(p, s, "contact.dept"),
        email: trimmed_value(p, s, "contact.email"),
        address: trimmed_value(p, s, "contact.address"),
        fax: trimmed_value(p, s, "contact.fax"),
        phone: trimmed_value(p, s, "contact.phone"),
    };
    let (issuer, extra_basis) = if k == "on" {
        (Issuer::Head, s.basis_office.clone())
    } else {
        (
            Issuer::Council {
                proposer: trimmed_value(p, s, "cn.proposer"),
            },
            s.basis_council.clone(),
        )
    };
    NoticeInfo {
        local: s.local.trim().to_string(),
        notice_no: trimmed_value(p, s, &format!("{k}.no")),
        date: trimmed_value(p, s, &format!("{k}.date")),
        deadline: trimmed_value(p, s, &format!("{k}.deadline")),
        extra_basis,
        contact,
        issuer,
    }
}

fn bill_info(p: &Project, s: &Settings, doc: &str) -> BillInfo {
    let k = if doc == "office_bill" { "ob" } else { "mb" };
    let by = if k == "ob" {
        Submitter::Head
    } else {
        Submitter::Member {
            movers: lines(&trimmed_value(p, s, "mb.movers")),
            supporters: lines(&trimmed_value(p, s, "mb.supporters")),
        }
    };
    BillInfo {
        local: s.local.trim().to_string(),
        bill_no: trimmed_value(p, s, &format!("{k}.no")),
        date: trimmed_value(p, s, &format!("{k}.date")),
        by,
        laws: trimmed_value(p, s, "bill.laws"),
        budget: trimmed_value(p, s, "bill.budget"),
        consult: if k == "ob" {
            trimmed_value(p, s, "ob.consult")
        } else {
            String::new()
        },
        notice_from: trimmed_value(p, s, &format!("{k}.from")),
        notice_to: trimmed_value(p, s, &format!("{k}.to")),
        notice_result: trimmed_value(p, s, &format!("{k}.result")),
    }
}

/// 꼭 채울 곳. 서류 칸은 모두 비워도 만든다(빈 자리는 빈칸으로 둔다). 지역은 군수ㆍ의회 이름에 들어가 설정에서 받는다.
/// 비워도 서류가 맞는 칸: 비우면 저절로 채우거나(마감일ㆍ결과) 군청 안이면 비우는 칸.
const BLANK_OK: [&str; 5] = [
    "on.deadline",
    "cn.deadline",
    "cn.proposer",
    "ob.result",
    "mb.result",
];

/// 서류를 만들기 전에 보일 빈 곳(④ 4번). 공고 번호ㆍ의안번호는 「나중에 매겨도 됨」.
pub fn empties(p: &Project, s: &Settings, doc: &str) -> Vec<Value> {
    let mut out = Vec::new();
    if s.local.trim().is_empty() {
        out.push(json!({ "key": "settings.local", "label": "지역(설정)", "later": false }));
    }
    if p.proposal.reason.trim().is_empty() {
        out.push(json!({ "key": "reason", "label": "제안이유", "later": false }));
    }
    for f in fields(doc) {
        if !BLANK_OK.contains(&f.key) && value(p, s, f.key).0.trim().is_empty() {
            out.push(json!({ "key": f.key, "label": f.label, "later": f.later }));
        }
    }
    out
}

fn preview(p: &Project, s: &Settings, doc: &str) -> Value {
    let a = AmendSettings::default();
    if doc.ends_with("notice") {
        let t = notice::generate(p, &a, &notice_info(p, s, doc));
        json!({ "number": t.number, "title": t.title, "proposer": t.proposer, "intro": t.intro, "items": t.items, "date": t.date, "signer": t.signer, "warnings": t.warnings })
    } else {
        let t = bill::generate(p, &a, &bill_info(p, s, doc));
        json!({ "title": t.title, "proposer": t.proposer, "billNo": t.bill_no, "box": t.box_lines, "items": t.items, "warnings": t.warnings })
    }
}

/// 서류 자리 전부: 카드 넷 + 고른 서류의 값 칸과 미리 보기.
pub fn view(p: &Project, s: &Settings, doc: &str) -> Value {
    let cards: Vec<Value> = DOCS
        .iter()
        .map(|d| {
            let missing = empties(p, s, d).iter().filter(|e| e["later"] == false).count();
            json!({ "doc": d, "word": doc_word(d), "missing": missing, "made": p.choices.docs.get(&format!("made.{d}")) })
        })
        .collect();
    let fs: Vec<Value> = fields(doc)
        .iter()
        .map(|x| {
            let (val, src) = value(p, s, x.key);
            json!({ "key": x.key, "label": x.label, "kind": x.kind, "later": x.later, "hint": x.hint, "value": val, "src": src })
        })
        .collect();
    json!({ "doc": doc, "cards": cards, "fields": fs, "preview": preview(p, s, doc), "names": s.names(), "local": s.local, "affil": s.affil })
}

pub fn set(p: &Project, key: &str, val: &str) -> Project {
    let mut out = p.clone();
    out.choices.docs.insert(key.to_string(), val.to_string());
    out
}

/// 새 작업: 부서ㆍ연락처를 설정 값으로 채운다. 작업에서 고친 값은 그 작업에만.
pub fn seed(p: &Project, s: &Settings) -> Project {
    let mut out = p.clone();
    for f in CONTACT {
        out.choices
            .docs
            .entry(f.key.to_string())
            .or_insert_with(|| setting(s, f.key.strip_prefix("contact.").unwrap_or(f.key)));
    }
    out
}

pub fn default_name(p: &Project, doc: &str, today: &str) -> String {
    file_name(p, doc_word(doc), today)
}

pub const PARTS: [&str; 3] = ["amend", "table", "text"];

fn part_word(p: &Project, what: &str) -> &'static str {
    match what {
        "table" => "신구조문대비표",
        "text" => "전문",
        _ => match p.meta.work_kind {
            WorkKind::Enactment => "조례안",
            WorkKind::Repeal => "폐지조례안",
            _ => "개정문",
        },
    }
}

pub fn part_name(p: &Project, what: &str, today: &str) -> String {
    file_name(p, part_word(p, what), today)
}

fn file_name(p: &Project, word: &str, today: &str) -> String {
    let law = [&p.revised.title, &p.meta.law_name]
        .into_iter()
        .find(|t| !t.is_empty())
        .cloned()
        .unwrap_or_default();
    let day = if today.len() == 8 && today.bytes().all(|b| b.is_ascii_digit()) {
        format!("{}-{}-{}", &today[..4], &today[4..6], &today[6..])
    } else {
        today.to_string()
    };
    ordinance_core::file::safe_file_name(&format!("{word}_{law}_{day}.hwpx"))
}

/// 결과 칸ㆍ고치는 칸에서 한 부분만 한글 파일로. 돌려주는 것: 알림.
pub fn make_part(
    p: &Project,
    s: &Settings,
    what: &str,
    path: &Path,
    today: &str,
) -> Result<Vec<String>, String> {
    let part = match what {
        "amend" => Part::Amend,
        "table" => Part::Table,
        "text" => Part::Text,
        _ => return Err(format!("모르는 내보내기: {what}")),
    };
    let (blocks, mut notes) = hwpx::part::blocks(p, &AmendSettings::default(), today, part);
    if blocks.is_empty() {
        return Err(if part == Part::Text {
            "고치는 칸에 조문이 없습니다".into()
        } else {
            "아직 고친 곳이 없습니다".into()
        });
    }
    let out = hwpx::part::make(blocks, Some(s.body_font.clone()))
        .map_err(|e| format!("한글 파일을 만들지 못했습니다: {e}"))?;
    notes.extend(out.notices);
    std::fs::write(path, &out.bytes).map_err(|e| format!("파일을 쓰지 못했습니다: {e}"))?;
    Ok(notes)
}

/// 한글 파일 만들기. 본 파일과 별지 서식 파일들을 같은 폴더에 쓴다. 돌려주는 것: 쓴 파일들, 알림.
pub fn make(
    p: &Project,
    s: &Settings,
    files: &Files,
    doc: &str,
    path: &Path,
    today: &str,
) -> Result<(Vec<PathBuf>, Vec<String>), String> {
    let a = AmendSettings::default();
    let (fills, mut notes, template) = if doc.ends_with("notice") {
        let (f, w) = hwpx::ordinance::fills(p, &a, &notice_info(p, s, doc), today);
        (f, w, hwpx::ordinance::template())
    } else {
        let (f, w) = hwpx::bill::fills(p, &a, &bill_info(p, s, doc), today);
        (f, w, hwpx::bill::template())
    };
    let template = template.map_err(|e| format!("서식을 만들지 못했습니다: {e}"))?;
    let fills = hwpx::Fills {
        body_font: Some(s.body_font.clone()),
        ..fills
    };
    let out =
        hwpx::fill(&template, &fills).map_err(|e| format!("한글 파일을 만들지 못했습니다: {e}"))?;
    notes.extend(out.notices);
    std::fs::write(path, &out.bytes).map_err(|e| format!("파일을 쓰지 못했습니다: {e}"))?;
    let mut written = vec![path.to_path_buf()];
    let dir = path.parent().unwrap_or(Path::new("."));
    let (forms, w) = hwpx::ordinance::form_files(p, &a, files);
    notes.extend(w);
    for (name, bytes) in forms {
        let fp = write_beside(dir, &name, &bytes)
            .map_err(|e| format!("별지 서식 파일을 쓰지 못했습니다: {e}"))?;
        if fp.file_name() != Some(name.as_ref()) {
            notes.push(format!(
                "「{name}」이 이미 있고 내용이 달라 「{}」로 썼습니다",
                fp.file_name().unwrap_or_default().to_string_lossy()
            ));
        }
        written.push(fp);
    }
    Ok((written, notes))
}

/// 옆 파일은 덮어쓰지 않는다(사용자가 고쳐 둔 서식을 잃지 않게). 같은 내용이 있으면 그대로 두고,
/// 다른 내용이 있으면 「이름 (2).hwpx」처럼 빈 이름을 찾아 쓴다.
fn write_beside(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write;
    let p = Path::new(name);
    let stem = p.file_stem().unwrap_or_default().to_string_lossy();
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for n in 1.. {
        let fp = if n == 1 {
            dir.join(name)
        } else {
            dir.join(format!("{stem} ({n}){ext}"))
        };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&fp)
        {
            Ok(mut f) => {
                f.write_all(bytes)?;
                return Ok(fp);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if std::fs::read(&fp)? == bytes {
                    return Ok(fp);
                }
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!("끝없는 번호")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ordinance_core::import::text::parse_lines;
    use ordinance_core::model::*;

    fn project() -> Project {
        let mut next = 1;
        let body = parse_lines(
            "제1조(목적) 목적이다.\n제2조(지원) 군수는 지원할 수 있다.".lines(),
            &mut next,
        );
        let doc = Doc {
            title: "○○군 시험 조례".into(),
            body,
            ..Default::default()
        };
        Project {
            proposal: Proposal {
                reason: "지원 근거를 바꾸려는 것임.".into(),
                main_points: "가. 지원(안 제2조)".into(),
            },
            ..Project::new(
                WorkKind::Partial,
                LawKind::Local("조례".into()),
                doc.title.clone(),
                doc.clone(),
                doc,
                next,
            )
        }
    }

    #[test]
    fn beside_files_are_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("ordinance-beside-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("서식.hwpx"), b"user edit").unwrap();
        // 내용이 다르면 새 이름, 같으면 그 파일 그대로
        assert_eq!(
            write_beside(&dir, "서식.hwpx", b"new").unwrap(),
            dir.join("서식 (2).hwpx")
        );
        assert_eq!(
            write_beside(&dir, "서식.hwpx", b"user edit").unwrap(),
            dir.join("서식.hwpx")
        );
        assert_eq!(
            write_beside(&dir, "서식.hwpx", b"new").unwrap(),
            dir.join("서식 (2).hwpx")
        );
        assert_eq!(std::fs::read(dir.join("서식.hwpx")).unwrap(), b"user edit");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn bill_period_comes_from_notice_and_contact_from_settings() {
        let s = Settings {
            local: "○○군".into(),
            ..Default::default()
        };
        let p = seed(&set(&project(), "on.date", "20261008"), &s);
        assert_eq!(value(&p, &s, "ob.from"), ("20261008".into(), "auto"));
        assert_eq!(
            value(&p, &s, "ob.to").0,
            notice::deadline("20261008").unwrap()
        );
        assert_eq!(value(&p, &s, "contact.dept"), ("○○과".into(), "settings"));
        let p = set(&p, "contact.dept", "복지과");
        assert_eq!(value(&p, &s, "contact.dept"), ("복지과".into(), ""));
    }

    fn keys(e: &[Value]) -> Vec<String> {
        e.iter()
            .map(|x| x["key"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn empties_list_every_blank_field_before_making() {
        let s = Settings {
            local: "○○군".into(),
            dept: "○○과".into(),
            email: "a@b.c".into(),
            address: "주소".into(),
            fax: "1".into(),
            phone: "2".into(),
            ..Default::default()
        };
        let p = seed(&project(), &s);
        let e = empties(&p, &s, "office_notice");
        assert_eq!(
            keys(&e),
            ["on.no", "on.date"],
            "마감일은 비우면 저절로 채움"
        );
        assert_eq!(e[0]["later"], true);
        let p = set(&set(&p, "on.no", "2026-1"), "on.date", "20261008");
        assert!(empties(&p, &s, "office_notice").is_empty());
        // 의안 기간은 공고에서 오므로 묻지 않는다.
        let e = keys(&empties(&p, &s, "office_bill"));
        assert!(
            !e.contains(&"ob.from".to_string()) && !e.contains(&"ob.result".to_string()),
            "{e:?}"
        );
        assert!(
            e.contains(&"ob.date".to_string()) && e.contains(&"bill.laws".to_string()),
            "{e:?}"
        );
        assert!(keys(&empties(&p, &s, "council_bill")).contains(&"mb.movers".to_string()));
        let mut no_reason = p.clone();
        no_reason.proposal.reason.clear();
        assert_eq!(
            keys(&empties(&no_reason, &Settings::default(), "office_notice"))[..2],
            ["settings.local", "reason"]
        );
    }

    #[test]
    fn part_names_follow_work_kind() {
        let p = project();
        assert!(part_name(&p, "amend", "20261128").starts_with("개정문_○○군 시험 조례_2026-11-28"));
        assert!(part_name(&p, "table", "20261128").starts_with("신구조문대비표_"));
        assert!(
            make_part(
                &p,
                &Settings::default(),
                "amend",
                &std::env::temp_dir().join("x.hwpx"),
                "20261128"
            )
            .is_err(),
            "고친 곳 없음"
        );
    }

    #[test]
    fn makes_notice_file_that_opens_as_hwpx() {
        let s = Settings {
            local: "○○군".into(),
            ..Default::default()
        };
        let p = set(&seed(&project(), &s), "on.date", "20261008");
        let p = ops_edit(&p);
        let dir = std::env::temp_dir().join(format!("ordinance-docs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(default_name(&p, "office_notice", "20261127"));
        let (written, _) = make(&p, &s, &Files::new(), "office_notice", &path, "20261127").unwrap();
        let bytes = std::fs::read(&written[0]).unwrap();
        let text: String = hwpx::package::read(&bytes)
            .unwrap()
            .iter()
            .filter(|e| e.name.starts_with("Contents/section"))
            .map(|e| String::from_utf8_lossy(&e.data).into_owned())
            .collect();
        assert!(
            text.contains("○○군 공고 제2026-     호"),
            "번호를 비운 공고"
        );
        assert!(text.contains("지원하여야 한다"));
    }

    fn ops_edit(p: &Project) -> Project {
        let id = p.revised.body[1].children[0].id;
        ordinance_core::ops::set_text(p, id, "군수는 지원하여야 한다.").unwrap()
    }
}
