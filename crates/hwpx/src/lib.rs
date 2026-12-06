//! 한글 파일(HWPX) 내보내기. `docs/hwpx-output.md`.
//!
//! 서식 파일의 빈칸(`{{이름}}`, 누름틀)을 찾아 채운다. 손대지 않은 부품은 바이트 그대로 둔다.

pub mod bill;
pub mod blank;
pub mod header;
pub mod law;
pub mod ordinance;
pub mod package;
pub mod part;
pub mod section;
mod shapes;

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use header::{Header, chars, paras};
use ordinance_core::layout;
use ordinance_core::model::Kind;
use package::Entry;
use section::escape;
use shapes::{KNOWN, Shapes};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    NotHwpx,
    Encrypted,
    Broken(String),
    /// 서식 검사에서 막힌 것들.
    Template(Vec<String>),
    /// 다 만든 뒤 스스로 확인에서 걸린 것들. 파일은 남기지 않는다.
    SelfCheck(Vec<String>),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotHwpx => write!(f, "한글 파일(HWPX)이 아닙니다"),
            Error::Encrypted => write!(f, "암호가 걸린 파일이라 열 수 없습니다"),
            Error::Broken(e) => write!(f, "파일이 깨져 있습니다: {e}"),
            Error::Template(v) => write!(f, "서식을 쓸 수 없습니다: {}", v.join(" / ")),
            Error::SelfCheck(v) => {
                write!(f, "만든 파일 확인에서 문제가 나왔습니다: {}", v.join(" / "))
            }
        }
    }
}

impl std::error::Error for Error {}

/// 글자 모양.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Look {
    Normal,
    Underline,
    /// 16pt 굵게(제목)
    Title,
    /// 14pt 굵게(부칙 제목)
    SubTitle,
    /// 개정문ㆍ부칙 본문. 글꼴을 `Fills::body_font`로 따로 고를 수 있다(없으면 보통 글자).
    Body,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub look: Look,
}

impl Run {
    pub fn plain(t: impl Into<String>) -> Self {
        Self {
            text: t.into(),
            look: Look::Normal,
        }
    }
}

/// 스타일 이름 없음 = 빈칸이 있던 문단의 모양을 쓴다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Para {
    pub style: Option<String>,
    pub center: bool,
    pub page_break: bool,
    pub runs: Vec<Run>,
}

impl Para {
    /// 왼쪽 맞춤, 쪽 나눔 없는 문단.
    pub fn new(style: Option<&str>, runs: Vec<Run>) -> Self {
        Self {
            style: style.map(Into::into),
            center: false,
            page_break: false,
            runs,
        }
    }

    /// 표 머리 칸 글(가운데).
    pub(crate) fn head_cell(runs: Vec<Run>) -> Self {
        Self {
            center: true,
            ..Self::new(Some("제명_표"), runs)
        }
    }

    /// 빈 표 칸.
    pub(crate) fn empty_cell() -> Self {
        Self::new(Some("주석_표"), vec![])
    }

    pub fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Para(Para),
    /// 2칸 표. 첫 행은 머리 행(쪽마다 반복).
    Table {
        head: [String; 2],
        rows: Vec<[Vec<Para>; 2]>,
    },
    /// 머리 행과 빈 행 하나인 적는 칸 표(의견서). `ratios`는 칸 너비 비율, `height`는 빈 행 높이(HWPUNIT).
    Form {
        head: Vec<String>,
        ratios: Vec<u32>,
        height: u32,
    },
    /// 한 행 상자 표(의안 머리). 칸마다 문단들.
    Box {
        cells: Vec<Vec<Para>>,
        ratios: Vec<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fill {
    Text(String),
    Blocks(Vec<Block>),
}

#[derive(Clone, Debug, Default)]
pub struct Fills {
    pub map: BTreeMap<String, Fill>,
    /// 서식에 꼭 있어야 하는 빈칸.
    pub required: Vec<String>,
    /// `Look::Body` 글자의 글꼴(기존 법령안편집기는 「신명조」). None이면 문단 스타일 글꼴 그대로.
    pub body_font: Option<String>,
}

#[derive(Debug)]
pub struct Output {
    pub bytes: Vec<u8>,
    /// 사람에게 알릴 것(빠진 스타일을 넣음, 모르는 빈칸 등).
    pub notices: Vec<String>,
}

/// 원본 양식 숫자로 정한 문단 모양(`docs/hwpx-output.md` 4.2–4.3). intent는 HWPUNIT.
pub fn style_shape(name: &str) -> (i32, u32, bool) {
    let (base, table) = match name.strip_suffix("_표") {
        Some(b) => (b, true),
        None => (name, false),
    };
    let kind = match base {
        "조" => Some(Kind::Jo),
        "항" => Some(Kind::Hang),
        "호" => Some(Kind::Ho),
        "목" => Some(Kind::Mok),
        "세호" => Some(Kind::Sub1),
        "세목" => Some(Kind::Sub2),
        "세세호" => Some(Kind::Sub3),
        "세세목" => Some(Kind::Sub4),
        _ => None,
    };
    let intent = -(kind.map_or(0, |k| layout::hang(&k)) as i32);
    let center = matches!(base, "편장절관" | "제명");
    let spacing = if table { TABLE_SPACING } else { BODY_SPACING };
    (intent, spacing, center)
}

/// 줄 간격(%): 표 안, 본문.
const TABLE_SPACING: u32 = 180;
const BODY_SPACING: u32 = 230;
/// 새로 넣는 표 ID. 서식에 이미 있는 표 ID와 겹치지 않게 큰 수부터.
const FIRST_TABLE_ID: u32 = 1_900_000_000;

fn section_names(entries: &[Entry]) -> Vec<String> {
    let mut v: Vec<String> = entries
        .iter()
        .map(|e| e.name.clone())
        .filter(|n| n.starts_with("Contents/section") && n.ends_with(".xml"))
        .collect();
    v.sort_by_key(|n| {
        n.trim_start_matches("Contents/section")
            .trim_end_matches(".xml")
            .parse::<u32>()
            .unwrap_or(0)
    });
    v
}

/// 서식 검사(4.5절). 막을 것은 Err, 알릴 것은 notices에.
pub fn check(template: &[u8], fills: &Fills) -> Result<Vec<String>, Error> {
    let entries = package::read(template)?;
    let mut errors = Vec::new();
    let mut notices = Vec::new();
    let mut seen = Vec::new();
    for name in section_names(&entries) {
        let xml = section::fields_to_marks(&package::text(&entries, &name).ok_or(Error::NotHwpx)?);
        for (s, e) in section::innermost_paragraphs(&xml) {
            let p = &xml[s..e];
            if section::has_open_mark(p) {
                notices.push(format!(
                    "「{{{{」만 있고 「}}}}」가 없는 곳이 있습니다: {}",
                    section::joined_text(p).chars().take(30).collect::<String>()
                ));
            }
            for m in section::marks_in(p) {
                if !KNOWN.contains(&m.as_str()) {
                    notices.push(format!(
                        "모르는 빈칸 이름 「{m}」(오타인지 확인하세요). 글자는 그대로 둡니다"
                    ));
                    continue;
                }
                if matches!(fills.map.get(&m), Some(Fill::Blocks(_)))
                    && section::sole_mark(p).as_deref() != Some(m.as_str())
                {
                    errors.push(format!(
                        "「{m}」 빈칸은 한 문단에 혼자 있어야 합니다: {}",
                        section::joined_text(p).chars().take(40).collect::<String>()
                    ));
                }
                seen.push(m);
            }
        }
    }
    for r in &fills.required {
        if !seen.contains(r) {
            errors.push(format!("서식에 「{{{{{r}}}}}」 빈칸이 없습니다"));
        }
    }
    if errors.is_empty() {
        Ok(notices)
    } else {
        Err(Error::Template(errors))
    }
}

/// 서식에 채워 새 HWPX를 만든다.
pub fn fill(template: &[u8], fills: &Fills) -> Result<Output, Error> {
    let mut notices = check(template, fills)?;
    let mut entries = package::read(template)?;
    let original = entries.clone();
    let header_xml = package::text(&entries, "Contents/header.xml").ok_or(Error::NotHwpx)?;
    let mut sh = Shapes::new(header_xml);
    sh.body_font = fills.body_font.clone().filter(|f| !f.trim().is_empty());
    let mut tid = FIRST_TABLE_ID;
    let mut expected: Vec<String> = Vec::new();
    for name in section_names(&entries) {
        let xml = section::fields_to_marks(&package::text(&entries, &name).unwrap());
        let out = fill_section(&mut sh, &xml, fills, &mut tid, &mut expected);
        package::set_text(&mut entries, &name, out);
    }
    if !sh.added_styles.is_empty() {
        notices.push(format!(
            "서식에 「{}」 등 {}개 문단 모양이 없어 공식 서식의 모양을 넣었습니다",
            sh.added_styles[0],
            sh.added_styles.len()
        ));
    }
    notices.append(&mut sh.notices);
    package::set_text(&mut entries, "Contents/header.xml", sh.header.xml.clone());
    drop_preview(&mut entries);
    let bytes = package::write(&entries)?;
    self_check(&original, &bytes, &expected)?;
    Ok(Output { bytes, notices })
}

/// 구역 하나의 빈칸을 채운다. 넣은 글은 `expected`에 모은다(자동 확인용).
fn fill_section(
    sh: &mut Shapes,
    xml: &str,
    fills: &Fills,
    tid: &mut u32,
    expected: &mut Vec<String>,
) -> String {
    let width = section::text_width(xml);
    let mut out = String::with_capacity(xml.len() * 2);
    let mut last = 0;
    for (s, e) in section::innermost_paragraphs(xml) {
        let p = &xml[s..e];
        out.push_str(&xml[last..s]);
        last = e;
        let blocks = section::sole_mark(p).and_then(|m| match fills.map.get(&m) {
            Some(Fill::Blocks(b)) => Some(b),
            _ => None,
        });
        let Some(blocks) = blocks else {
            let (np, _) = section::replace_text_marks(p, &|m| match fills.map.get(m) {
                Some(Fill::Text(t)) => Some(t.clone()),
                _ => None,
            });
            out.push_str(&np);
            continue;
        };
        // 구역 설정 등을 품은 문단은 글만 지우고 남긴 뒤 그 뒤에 넣는다.
        if section::has_controls(p) {
            out.push_str(&section::clear_text(p));
        }
        let here = style_here(p);
        for b in blocks {
            out.push_str(&block_xml(sh, b, &here, width, tid, expected));
        }
    }
    out.push_str(&xml[last..]);
    out
}

/// 빈칸 문단의 스타일ㆍ문단ㆍ글자 모양. 넣는 블록이 이 모양을 이어받는다.
fn style_here(p: &str) -> header::StyleRef {
    let num = |v: Option<String>| v.and_then(|v| v.parse().ok()).unwrap_or(0);
    header::StyleRef {
        id: num(section::attr_of(p, "styleIDRef")),
        para: num(section::attr_of(p, "paraPrIDRef")),
        chars: num(section::first_char_pr(p)),
    }
}

fn block_xml(
    sh: &mut Shapes,
    b: &Block,
    here: &header::StyleRef,
    width: u32,
    tid: &mut u32,
    expected: &mut Vec<String>,
) -> String {
    match b {
        Block::Para(para) => {
            expected.push(para.text());
            sh.para_xml(para, here)
        }
        Block::Table { head, rows } => {
            *tid += 1;
            expected.extend(head.iter().cloned());
            for row in rows {
                for cell in row {
                    expected.extend(cell.iter().map(Para::text));
                }
            }
            sh.table_xml(head, rows, here, width, *tid)
        }
        Block::Form {
            head,
            ratios,
            height,
        } => {
            *tid += 1;
            expected.extend(head.iter().cloned());
            sh.form_xml(head, ratios, *height, here, width, *tid)
        }
        Block::Box { cells, ratios } => {
            *tid += 1;
            expected.extend(cells.iter().flatten().map(Para::text));
            sh.box_xml(cells, ratios, here, width, *tid)
        }
    }
}

/// 미리보기는 옛 내용이라 뺀다. 목록에서도 지운다. 한글이 다음에 저장할 때 새로 만든다.
pub(crate) fn drop_preview(entries: &mut Vec<Entry>) {
    entries.retain(|e| !e.name.starts_with("Preview/"));
    let re = regex::Regex::new(r#"<[^<>]*"Preview/[^"]*"[^<>]*/>"#).unwrap();
    for name in [
        "Contents/content.hpf",
        "META-INF/container.xml",
        "META-INF/manifest.xml",
    ] {
        if let Some(x) = package::text(entries, name) {
            let y = re.replace_all(&x, "").into_owned();
            if y != x {
                package::set_text(entries, name, y);
            }
        }
    }
    // 목록에서 뺀 미리보기 항목을 가리키는 itemref도 지운다
    if let Some(x) = package::text(entries, "Contents/content.hpf") {
        let ids: Vec<String> = regex::Regex::new(r#"<opf:item id="([^"]+)" href="([^"]+)""#)
            .unwrap()
            .captures_iter(&x)
            .map(|c| c[1].to_string())
            .collect();
        let refs = regex::Regex::new(r#"<opf:itemref idref="([^"]+)"[^>]*/>"#).unwrap();
        let y = refs
            .replace_all(&x, |c: &regex::Captures| {
                if ids.contains(&c[1].to_string()) {
                    c[0].to_string()
                } else {
                    String::new()
                }
            })
            .into_owned();
        if y != x {
            package::set_text(entries, "Contents/content.hpf", y);
        }
    }
}

/// 7절 자동 확인.
fn self_check(original: &[Entry], bytes: &[u8], expected: &[String]) -> Result<(), Error> {
    let mut problems = Vec::new();
    let out = package::read(bytes).map_err(|e| Error::SelfCheck(vec![e.to_string()]))?;
    if out.first().map(|e| (e.name.as_str(), e.stored)) != Some(("mimetype", true)) {
        problems.push("mimetype이 맨 앞·무압축이 아닙니다".into());
    }
    let touched = |n: &str| {
        n == "Contents/header.xml"
            || n.starts_with("Contents/section")
            || n == "Contents/content.hpf"
            || n.starts_with("META-INF/")
    };
    // 손댄 부품은 XML로 실제로 읽어 본다. 깨진 파일은 한글이 열지 못한다.
    for e in out
        .iter()
        .filter(|e| touched(&e.name) && (e.name.ends_with(".xml") || e.name.ends_with(".hpf")))
    {
        if let Err(err) = std::str::from_utf8(&e.data)
            .map_err(|x| x.to_string())
            .and_then(|x| {
                roxmltree::Document::parse(x)
                    .map(|_| ())
                    .map_err(|x| x.to_string())
            })
        {
            problems.push(format!("{} XML이 깨졌습니다: {err}", e.name));
        }
    }
    for o in original
        .iter()
        .filter(|e| !touched(&e.name) && !e.name.starts_with("Preview/"))
    {
        match out.iter().find(|e| e.name == o.name) {
            Some(e) if e.data == o.data => {}
            _ => problems.push(format!("손대지 않은 부품이 달라졌습니다: {}", o.name)),
        }
    }
    let h = Header::new(package::text(&out, "Contents/header.xml").unwrap_or_default());
    let lists = [
        ("charProperties", "charPr"),
        ("paraProperties", "paraPr"),
        ("styles", "style"),
        ("borderFills", "borderFill"),
    ];
    let mut ids: HashMap<&str, Vec<u32>> = HashMap::new();
    for (list, item) in lists {
        if h.declared(list) != Some(h.count(list, item)) {
            problems.push(format!("{list} 개수가 맞지 않습니다"));
        }
        let v: Vec<u32> = (0..h.count(list, item) as u32 + 64)
            .filter(|&i| h.item(item, i).is_some())
            .collect();
        ids.insert(item, v);
    }
    let refs = regex::Regex::new(r#"(charPrIDRef|paraPrIDRef|styleIDRef|borderFillIDRef)="(\d+)""#)
        .unwrap();
    let mut all_text = String::new();
    for name in section_names(&out) {
        let x = package::text(&out, &name).unwrap_or_default();
        for c in refs.captures_iter(&x) {
            let item = match &c[1] {
                "charPrIDRef" => "charPr",
                "paraPrIDRef" => "paraPr",
                "styleIDRef" => "style",
                _ => "borderFill",
            };
            let n: u32 = c[2].parse().unwrap_or(u32::MAX);
            if !ids[item].contains(&n) {
                problems.push(format!("{} {n}번이 목록에 없습니다", &c[1]));
                break;
            }
        }
        for (s, e) in section::innermost_paragraphs(&x) {
            all_text.push_str(&section::joined_text(&x[s..e]));
            all_text.push('\n');
        }
    }
    let mut at = 0;
    for t in expected
        .iter()
        .map(|t| section::xml_chars(t))
        .filter(|t| !t.is_empty())
    {
        match all_text[at..].find(t.as_str()) {
            Some(k) => at += k + t.len(),
            None => {
                problems.push(format!(
                    "넣은 글이 파일에 없습니다: {}",
                    t.chars().take(30).collect::<String>()
                ));
                break;
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(Error::SelfCheck(problems))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 손댄 XML이 깨졌으면(제어 문자 등) 파일을 내보내지 않는다.
    #[test]
    fn self_check_reads_xml() {
        let original = package::read(&ordinance::template().unwrap()).unwrap();
        let ok = package::write(&original).unwrap();
        assert!(self_check(&original, &ok, &[]).is_ok());
        let mut broken = original.clone();
        let x = package::text(&broken, "Contents/section0.xml")
            .unwrap()
            .replacen("<hp:t>", "<hp:t>\u{1}", 1);
        package::set_text(&mut broken, "Contents/section0.xml", x);
        let Err(Error::SelfCheck(p)) =
            self_check(&original, &package::write(&broken).unwrap(), &[])
        else {
            panic!("깨진 XML을 놓쳤습니다")
        };
        assert!(
            p.iter().any(|m| m.contains("Contents/section0.xml")),
            "{p:?}"
        );
    }
}
