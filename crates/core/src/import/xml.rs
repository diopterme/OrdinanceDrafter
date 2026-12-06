//! Open API 본문 응답(XML) → `Project`. `docs/backend-design.md` 2.2–2.3.
//!
//! 세 종류 모두 「…내용」 글을 문서 순서대로 줄로 모아 조문 글 해석기에 넣는다(원본 F-087과 같음).
//! 감싸는 요소의 이름·중첩은 공식 안내에 없어서 기대지 않고, 항목 이름으로만 찾는다.

use std::fmt;

use roxmltree::{Document, Node as X};

use super::text::{parse_lines, split_history};
use crate::model::*;

/// 본문 글로 읽는 요소. 법령은 조문·항·호·목, 행정규칙은 조문내용, 자치법규는 조내용.
const BODY_TAGS: [&str; 6] = [
    "조문내용",
    "항내용",
    "호내용",
    "목내용",
    "조내용",
    "조문참고자료",
];
/// 이 아래는 본문이 아니다.
const NOT_BODY: [&str; 7] = [
    "부칙",
    "부칙단위",
    "별표",
    "별표단위",
    "개정문",
    "제개정이유",
    "첨부파일",
];

#[derive(Debug)]
pub enum ImportError {
    Xml(roxmltree::Error),
    /// 법령 본문이 아닌 응답(오류 안내 등). 앞부분 글을 담는다.
    NotLaw(String),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportError::Xml(e) => write!(f, "받은 내용을 읽지 못했습니다: {e}"),
            ImportError::NotLaw(head) => write!(f, "법령 본문이 아닌 답이 왔습니다: {head}"),
        }
    }
}

impl std::error::Error for ImportError {}

/// 별표 원본 파일. 불러온 뒤 따로 받아 `Files`에 넣는다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub annex_id: NodeId,
    pub url: String,
    /// 받은 그대로의 이름(확장자 없음). 디스크에 쓸 이름은 `web::download`가 다듬는다.
    pub file_name: String,
}

#[derive(Debug)]
pub struct Imported {
    pub project: Project,
    pub attachments: Vec<Attachment>,
}

/// 요청할 때 이미 아는 값(응답에 없을 수 있음).
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub serial: String,
    pub fetched_at: String,
}

/// XML에 쓸 수 없는 제어 문자를 지운다(원본 F-087 3.1).
fn clean(xml: &str) -> String {
    xml.chars().filter(|&c| !matches!(c, '\u{1}'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{FFFF}')).collect()
}

fn text_of(n: X) -> String {
    n.descendants()
        .filter(|d| d.is_text())
        .filter_map(|d| d.text())
        .collect::<String>()
        .trim()
        .to_string()
}

/// 이 요소 아래(깊이 상관없이) 처음 나오는 `name` 요소의 글.
fn field(n: X, name: &str) -> String {
    n.descendants()
        .find(|d| d.has_tag_name(name))
        .map(text_of)
        .unwrap_or_default()
}

fn first_field(n: X, names: &[&str]) -> String {
    names
        .iter()
        .map(|k| field(n, k))
        .find(|v| !v.is_empty())
        .unwrap_or_default()
}

fn under_non_body(n: X) -> bool {
    n.ancestors()
        .any(|a| NOT_BODY.iter().any(|t| a.has_tag_name(*t)))
}

fn local_kind_name(v: &str) -> String {
    match v {
        "C0001" => "조례",
        "C0002" => "규칙",
        "C0003" => "훈령",
        "C0004" => "예규",
        "C0006" => "기타",
        "C0010" => "고시",
        "C0011" => "의회규칙",
        other => other,
    }
    .to_string()
}

/// `2020. 1. 1.`, `2020.1.1`, `20200101` → `20200101`. 못 읽으면 그대로.
pub(crate) fn ymd(s: &str) -> String {
    let groups: Vec<&str> = s
        .split(|c: char| !c.is_ascii_digit())
        .filter(|g| !g.is_empty())
        .collect();
    match groups.as_slice() {
        [one] if one.len() == 8 => one.to_string(),
        [y, m, d, ..] if y.len() == 4 => format!("{y}{:0>2}{:0>2}", m, d),
        _ => s.to_string(),
    }
}

static PROMULGATION_NO: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"제\s*(\d+)\s*호").unwrap());
static DATE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"\d{4}\s*[.ㆍ]\s*\d{1,2}\s*[.ㆍ]\s*\d{1,2}").unwrap()
});

/// 부칙 머리. 법령 `부칙 <제12345호, 2020. 1. 1.>`, 조례 텍스트 `부  칙(2013.12.26. 조례 제1966호)`.
/// 번호도 날짜도 없으면(「부칙」만) None.
pub(crate) fn addendum_header(line: &str) -> Option<AddendumHeader> {
    let t: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    // 머리는 괄호로 시작한다. 「부칙 이 법은 2025. 1. 1.부터 …」 같은 본문 글을 머리로 먹지 않게.
    if !["부칙<", "부칙(", "부칙〈", "부칙＜", "附則<", "附則("]
        .iter()
        .any(|h| t.starts_with(h))
    {
        return None;
    }
    let no = PROMULGATION_NO
        .captures(line)
        .map(|c| format!("제{}호", &c[1]))
        .unwrap_or_default();
    let date = DATE.find(line).map(|m| ymd(m.as_str())).unwrap_or_default();
    (!no.is_empty() || !date.is_empty()).then_some(AddendumHeader {
        promulgation_no: no,
        promulgation_date: date,
    })
}

/// 부칙 머리의 닫는 괄호 뒤 글.
fn after_header(line: &str) -> &str {
    // `addendum_header`가 받는 여는 괄호와 같은 것들.
    let Some((at, open)) = line
        .char_indices()
        .find(|&(_, c)| matches!(c, '<' | '(' | '〈' | '＜'))
    else {
        return "";
    };
    let close = match open {
        '<' => '>',
        '〈' => '〉',
        '＜' => '＞',
        _ => ')',
    };
    line[at..]
        .find(close)
        .map_or("", |e| line[at + e + close.len_utf8()..].trim())
}

fn read_addenda(root: X, next_id: &mut NodeId) -> Vec<Addendum> {
    root.descendants()
        .filter(|d| d.has_tag_name("부칙내용"))
        .map(|d| {
            let text = text_of(d);
            let mut lines: Vec<&str> = text.lines().collect();
            let parent = d.parent_element().unwrap_or(d);
            let header = lines
                .iter()
                .position(|l| !l.trim().is_empty())
                .and_then(|i| {
                    let h = addendum_header(lines[i]);
                    if h.is_some() {
                        // 자치법규는 머리 뒤에 본문이 이어서 온다: 「부  칙 (2024.12.16. 조례 제3495호) 이 조례는 …」.
                        match after_header(lines[i]) {
                            "" => {
                                lines.remove(i);
                            }
                            rest => lines[i] = rest,
                        }
                    }
                    h
                });
            let header = header.unwrap_or_else(|| AddendumHeader {
                promulgation_no: field(parent, "부칙공포번호"),
                promulgation_date: ymd(&field(parent, "부칙공포일자")),
            });
            let id = *next_id;
            *next_id += 1;
            Addendum {
                id,
                header: Some(header),
                body: parse_lines(lines, next_id),
            }
        })
        .collect()
}

fn absolute(url: &str) -> String {
    if url.starts_with('/') {
        format!("https://www.law.go.kr{url}")
    } else if let Some(rest) = url.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        url.to_string()
    }
}

fn read_annexes(root: X, next_id: &mut NodeId) -> (Vec<Annex>, Vec<Attachment>) {
    let mut annexes = Vec::new();
    let mut files = Vec::new();
    let units = root
        .descendants()
        .filter(|d| d.is_element() && d.children().any(|c| c.has_tag_name("별표번호")));
    for u in units {
        let id = *next_id;
        *next_id += 1;
        let kind = super::web::annex_kind(&field(u, "별표구분"));
        let number = Num::new(
            field(u, "별표번호").parse().unwrap_or(0),
            field(u, "별표가지번호").parse().unwrap_or(0),
        );
        let raw_title = field(u, "별표제목");
        let link = first_field(u, &["별표서식파일링크", "별표서식PDF파일링크"]);
        let attached = field(u, "별표첨부파일명");
        // 자치법규는 「별표첨부파일명」에 내려받기 주소가 온다(2026-11-27 실제 답). 파일 이름은 검색 화면처럼 제목 그대로.
        let (url, file_name) = if link.is_empty() && attached.starts_with("http") {
            (attached, raw_title.clone())
        } else {
            (
                link,
                first_field(u, &["별표HWP파일명", "별표첨부파일명", "별표PDF파일명"]),
            )
        };
        if !url.is_empty() {
            files.push(Attachment {
                annex_id: id,
                url: absolute(&url),
                file_name,
            });
        }
        // 「[별지 제1호 서식] 신청서」는 머리를 떼고 「신청서」.
        let title = super::web::annex_of(&raw_title)
            .map(|(_, _, t)| t)
            .unwrap_or_else(|| split_history(&raw_title).0.to_string());
        annexes.push(Annex {
            id,
            kind,
            number,
            title,
            text: field(u, "별표내용"),
            file: None,
            deleted: false,
            content: None,
        });
    }
    (annexes, files)
}

/// 본문 응답 하나를 현행 문서로 읽는다. 개정안은 현행 복사본, 작업 종류는 일부개정으로 시작한다.
pub fn read_body(xml: &str, known: &Known) -> Result<Imported, ImportError> {
    let cleaned = clean(xml);
    let doc = Document::parse(&cleaned).map_err(ImportError::Xml)?;
    let root = doc.root_element();
    let (target, law_kind, title) = match root.tag_name().name() {
        "법령" => (
            ApiTarget::Eflaw,
            LawKind::Statute(field(root, "법종구분")),
            first_field(root, &["법령명_한글", "법령명한글", "법령명_한자"]),
        ),
        "AdmRulService" | "AmdRulService" => (
            ApiTarget::Admrul,
            LawKind::AdminRule(field(root, "행정규칙종류")),
            field(root, "행정규칙명"),
        ),
        "LawService" => (
            ApiTarget::Ordin,
            LawKind::Local(local_kind_name(&field(root, "자치법규종류"))),
            field(root, "자치법규명"),
        ),
        _ => {
            return Err(ImportError::NotLaw(
                text_of(root).chars().take(80).collect(),
            ));
        }
    };
    let (title, _) = split_history(&title);

    let mut next_id: NodeId = 1;
    let body_texts: Vec<String> = root
        .descendants()
        .filter(|d| BODY_TAGS.iter().any(|t| d.has_tag_name(*t)) && !under_non_body(*d))
        .map(text_of)
        .collect();
    let body = parse_lines(body_texts.iter().map(String::as_str), &mut next_id);
    let addenda = read_addenda(root, &mut next_id);
    let (annexes, attachments) = read_annexes(root, &mut next_id);

    let source = Source {
        target,
        law_id: first_field(root, &["법령ID", "행정규칙ID", "자치법규ID"]),
        serial: if known.serial.is_empty() {
            first_field(
                root,
                &["법령일련번호", "행정규칙일련번호", "자치법규일련번호"],
            )
        } else {
            known.serial.clone()
        },
        effective_date: field(root, "시행일자"),
        promulgation_no: first_field(root, &["공포번호", "발령번호"]),
        promulgation_date: first_field(root, &["공포일자", "발령일자"]),
        fetched_at: known.fetched_at.clone(),
    };
    let current = Doc {
        title: title.clone(),
        body,
        addenda,
        annexes,
    };
    let mut project = Project::new(
        WorkKind::Partial,
        law_kind,
        title,
        current.clone(),
        current,
        next_id,
    );
    project.meta.source = Some(source);
    Ok(Imported {
        project,
        attachments,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_after_full_width_header() {
        assert_eq!(
            after_header("부  칙 〈2024.12.16. 조례 제3495호〉 이 조례는 공포한 날부터 시행한다."),
            "이 조례는 공포한 날부터 시행한다."
        );
        assert_eq!(
            after_header("부  칙 ＜2024.12.16. 조례 제3495호＞ 이 조례는 공포한 날부터 시행한다."),
            "이 조례는 공포한 날부터 시행한다."
        );
        assert_eq!(
            after_header("부  칙 (2024.12.16. 조례 제3495호) 이 조례는 공포한 날부터 시행한다."),
            "이 조례는 공포한 날부터 시행한다."
        );
    }

    const EFLAW: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<법령 법령키="0099992025010112345">
  <기본정보>
    <법령ID>009999</법령ID>
    <공포일자>20250101</공포일자>
    <공포번호>12345</공포번호>
    <법종구분 법종구분코드="A0002">법률</법종구분>
    <법령명_한글><![CDATA[공유자전거법]]></법령명_한글>
    <시행일자>20250701</시행일자>
  </기본정보>
  <조문>
    <조문단위 조문키="0001000">
      <조문번호>1</조문번호><조문여부>전문</조문여부>
      <조문내용><![CDATA[제1장 총칙]]></조문내용>
    </조문단위>
    <조문단위 조문키="0001001">
      <조문번호>1</조문번호><조문여부>조문</조문여부><조문제목>목적</조문제목>
      <조문내용><![CDATA[제1조(목적) 이 법은 공유자전거를 활성화함을 목적으로 한다.]]></조문내용>
    </조문단위>
    <조문단위 조문키="0002001">
      <조문번호>2</조문번호><조문여부>조문</조문여부><조문제목>신고</조문제목>
      <조문내용><![CDATA[제2조(신고)]]></조문내용>
      <항><항번호>①</항번호><항내용><![CDATA[① 사업자는 시장에게 신고하여야 한다. <개정 2024. 1. 2.>]]></항내용>
        <호><호번호>1.</호번호><호내용><![CDATA[1. 상호]]></호내용></호>
      </항>
      <항><항번호>②</항번호><항내용><![CDATA[② 삭제 <2023. 5. 5.>]]></항내용></항>
      <조문참고자료><![CDATA[[본조신설 2020. 3. 3.]]]></조문참고자료>
    </조문단위>
  </조문>
  <부칙>
    <부칙단위 부칙키="1">
      <부칙공포일자>20250101</부칙공포일자><부칙공포번호>12345</부칙공포번호>
      <부칙내용><![CDATA[부칙 <제12345호, 2025. 1. 1.>
이 법은 공포 후 6개월이 경과한 날부터 시행한다.]]></부칙내용>
    </부칙단위>
  </부칙>
  <별표>
    <별표단위 별표키="1">
      <별표번호>0001</별표번호><별표가지번호>02</별표가지번호><별표구분>별표</별표구분>
      <별표제목><![CDATA[과태료의 부과기준(제5조 관련) <개정 2024. 1. 2.>]]></별표제목>
      <별표서식파일링크>/LSW/flDownload.do?flSeq=1</별표서식파일링크>
      <별표HWP파일명>별표1의2.hwp</별표HWP파일명>
      <별표내용><![CDATA[┌─┐]]></별표내용>
    </별표단위>
  </별표>
</법령>"#;

    #[test]
    fn eflaw_body() {
        let r = read_body(
            EFLAW,
            &Known {
                serial: "777".into(),
                fetched_at: "t".into(),
            },
        )
        .unwrap();
        let p = &r.project;
        assert_eq!(p.meta.law_name, "공유자전거법");
        assert_eq!(p.meta.law_kind, LawKind::Statute("법률".into()));
        let s = p.meta.source.as_ref().unwrap();
        assert_eq!(
            (
                s.law_id.as_str(),
                s.serial.as_str(),
                s.effective_date.as_str()
            ),
            ("009999", "777", "20250701")
        );
        let jang = &p.current.body[0];
        assert_eq!(
            (jang.kind.clone(), jang.title.as_deref()),
            (Kind::Jang, Some("총칙"))
        );
        let jo2 = &jang.children[1];
        assert_eq!(jo2.title.as_deref(), Some("신고"));
        assert_eq!(jo2.history, vec!["[본조신설 2020. 3. 3.]"]);
        assert_eq!(jo2.children[0].text, "사업자는 시장에게 신고하여야 한다.");
        assert_eq!(jo2.children[0].children[0].text, "상호");
        assert!(jo2.children[1].deleted);
        assert_eq!(p.current.addenda.len(), 1);
        let ad = &p.current.addenda[0];
        assert_eq!(ad.header.as_ref().unwrap().promulgation_date, "20250101");
        assert_eq!(
            ad.body[0].text,
            "이 법은 공포 후 6개월이 경과한 날부터 시행한다."
        );
        let annex = &p.current.annexes[0];
        assert_eq!(
            (annex.number, annex.title.as_str()),
            (Num::new(1, 2), "과태료의 부과기준(제5조 관련)")
        );
        assert_eq!(
            r.attachments[0].url,
            "https://www.law.go.kr/LSW/flDownload.do?flSeq=1"
        );
        assert_eq!(p.revised, p.current);
        // ID는 겹치지 않고 next_id보다 작다
        let mut ids = Vec::new();
        walk(&p.current.body, &mut |n, _| ids.push(n.id));
        ids.extend(p.current.addenda.iter().map(|a| a.id));
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
        assert!(ids.iter().all(|&i| i < p.next_id));
    }

    #[test]
    fn admrul_and_ordin_plain_text() {
        let adm = "<AdmRulService><행정규칙명>시험 고시</행정규칙명><행정규칙종류>고시</행정규칙종류>\
            <조문내용>제1장 총칙</조문내용><조문내용>제1조(목적) ① 이 고시는 시험한다.\n② 둘째 항이다.</조문내용></AdmRulService>";
        let p = read_body(adm, &Known::default()).unwrap().project;
        assert_eq!(p.meta.law_kind, LawKind::AdminRule("고시".into()));
        assert_eq!(p.current.body[0].children[0].children.len(), 2);

        let ord = "<LawService><자치법규명>시험 조례</자치법규명><자치법규종류>C0001</자치법규종류>\
            <조문><조><조문번호>1</조문번호><조문여부>Y</조문여부><조제목>목적</조제목><조내용>제1조(목적) 이 조례는 시험한다.</조내용></조></조문></LawService>";
        let p = read_body(ord, &Known::default()).unwrap().project;
        assert_eq!(p.meta.law_kind, LawKind::Local("조례".into()));
        assert_eq!(p.current.body[0].children[0].text, "이 조례는 시험한다.");
    }

    #[test]
    fn error_answer_is_reported() {
        let r = read_body(
            "<Response><message>사용자 정보 검증에 실패하였습니다.</message></Response>",
            &Known::default(),
        );
        assert!(matches!(r, Err(ImportError::NotLaw(m)) if m.contains("검증")));
        assert!(read_body("<html><body>오류", &Known::default()).is_err());
    }

    #[test]
    fn date_forms() {
        assert_eq!(ymd("2020. 1. 1."), "20200101");
        assert_eq!(ymd("20200101"), "20200101");
        assert_eq!(ymd("2020.12.31"), "20201231");
    }
}
