//! 작업 내용 → 서식 빈칸. `docs/hwpx-output.md` 2절, 3.2절, 4.3절.

use ordinance_core::addenda;
use ordinance_core::amend::{self, Settings};
use ordinance_core::compare::{self, Row, Span};
use ordinance_core::import::text::line_kind;
use ordinance_core::layout;
use ordinance_core::model::{Kind, Project, WorkKind};

use crate::header::StyleRef;
use crate::{Block, Error, Fill, Fills, Look, Para, Run, Shapes, blank, package};

pub const COMPARE_TITLE: &str = "신ㆍ구조문대비표";
pub const COMPARE_HEAD: [&str; 2] = ["현        행", "개   정   안"];

/// 줄 모양 이름(4.3절).
pub fn style_for(line: &str, in_table: bool) -> String {
    let base = match line_kind(line.trim_start_matches('_')) {
        Some(Kind::Jo) => "조",
        Some(Kind::Hang) => "항",
        Some(Kind::Ho) => "호",
        Some(Kind::Mok) => "목",
        Some(Kind::Sub1) => "세호",
        Some(Kind::Sub2) => "세목",
        Some(Kind::Sub3) => "세세호",
        Some(Kind::Sub4) => "세세목",
        Some(Kind::Pyeon | Kind::Jang | Kind::Jeol | Kind::Gwan) => "편장절관",
        _ if in_table => return "주석_표".into(),
        _ => "법령기본스타일",
    };
    if in_table {
        format!("{base}_표")
    } else {
        base.to_string()
    }
}

pub(crate) fn para(style: &str, text: impl Into<String>) -> Block {
    Block::Para(Para::new(Some(style), vec![Run::plain(text)]))
}

/// 빈 줄. 구획 사이는 문단 간격이 아니라 빈 문단으로 띄운다(원본 양식).
pub(crate) fn blank_line(page_break: bool) -> Block {
    Block::Para(Para {
        page_break,
        ..Para::new(Some("법령기본스타일"), vec![])
    })
}

pub(crate) fn title(text: &str, look: Look, page_break: bool) -> Block {
    Block::Para(Para {
        style: Some("법령기본스타일".into()),
        center: true,
        page_break,
        runs: vec![Run {
            text: text.into(),
            look,
        }],
    })
}

/// 글 칸 → 문단들. 비어 있으면 빈 문단 하나(한글에서 쓴다).
fn free_text(s: &str) -> Vec<Block> {
    let lines: Vec<Block> = s
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| Block::Para(Para::new(None, vec![Run::plain(l.trim())])))
        .collect();
    if lines.is_empty() {
        vec![Block::Para(Para::new(None, vec![]))]
    } else {
        lines
    }
}

pub(crate) fn law_lines(lines: impl IntoIterator<Item = String>) -> Vec<Block> {
    lines
        .into_iter()
        .map(|l| {
            para(
                &style_for(&l, false),
                format!("{}{l}", " ".repeat(layout::lead_spaces(&l))),
            )
        })
        .collect()
}

/// 개정문ㆍ부칙 본문 문단: 글꼴을 따로 고를 수 있는 글자(`Look::Body`).
fn body_para(style: &str, text: impl Into<String>) -> Block {
    Block::Para(Para::new(
        Some(style),
        vec![Run {
            text: text.into(),
            look: Look::Body,
        }],
    ))
}

fn body_lines(lines: impl IntoIterator<Item = String>) -> Vec<Block> {
    lines
        .into_iter()
        .map(|l| {
            body_para(
                &style_for(&l, false),
                format!("{}{l}", " ".repeat(layout::lead_spaces(&l))),
            )
        })
        .collect()
}

fn spans_to_runs(spans: &[Span]) -> Vec<Run> {
    spans
        .iter()
        .map(|s| match s {
            Span::Text(t) => Run::plain(t.clone()),
            Span::Underline(t) => Run {
                text: t.clone(),
                look: Look::Underline,
            },
            Span::Dashes(n) => Run::plain("-".repeat(*n)),
        })
        .collect()
}

fn cell(paras: &[compare::Para]) -> Vec<Para> {
    paras
        .iter()
        .map(|p| {
            let mut runs = spans_to_runs(&p.spans);
            let text: String = runs.iter().map(|r| r.text.as_str()).collect();
            // 칸 안도 본문처럼 항·호 앞 빈칸(사람 대비표와 같음). 줄표 셈도 이 빈칸을 넣어 했다.
            let lead = layout::lead_spaces(&text);
            if lead > 0 {
                runs.insert(0, Run::plain(" ".repeat(lead)));
            }
            Para::new(Some(&style_for(&text, true)), runs)
        })
        .collect()
}

/// 「<신  설>」ㆍ「<삭  제>」만 있는 칸은 맞은편 첫 줄(항ㆍ호)과 같은 높이로 들여 쓴다(기존 법령안편집기와 같음).
fn indent_like(cell: &mut [Para], other: &[Para]) {
    let ([only], Some(o)) = (&mut *cell, other.first()) else {
        return;
    };
    let text: String = only.runs.iter().map(|r| r.text.as_str()).collect();
    if text != compare::NEW && text != compare::DELETED {
        return;
    }
    let other_text: String = o.runs.iter().map(|r| r.text.as_str()).collect();
    let lead = layout::lead_spaces(other_text.trim_start());
    if lead > 0 {
        only.runs.insert(0, Run::plain(" ".repeat(lead)));
    }
    only.style = o.style.clone();
}

/// 작업 내용으로 빈칸 값들을 만든다. `today`는 부칙 날짜 검사용(yyyyMMdd).
pub fn fills(p: &Project, s: &Settings, today: &str) -> (Fills, Vec<String>) {
    let mut warnings = Vec::new();
    let a = amend::generate(p, s);
    warnings.extend(a.warnings.iter().cloned());
    let mut f = Fills::default();
    f.map.insert("법령안명".into(), Fill::Text(a.title.clone()));
    f.map
        .insert("제명".into(), Fill::Text(p.revised.title.clone()));
    f.map.insert(
        "제안이유".into(),
        Fill::Blocks(free_text(&p.proposal.reason)),
    );
    f.map.insert(
        "주요내용".into(),
        Fill::Blocks(free_text(&p.proposal.main_points)),
    );

    // 개정문은 새 쪽, 제목 앞 빈 줄 2개(F-185)
    let mut body = vec![
        blank_line(true),
        blank_line(false),
        title(&a.title, Look::Title, false),
    ];
    if !a.lead.is_empty() {
        body.push(body_para("법령기본스타일", a.lead.clone()));
    }
    for sen in &a.sentences {
        if !sen.clauses.is_empty() {
            body.push(body_para("법령기본스타일", sen.text()));
        }
        body.extend(body_lines(
            sen.quotes.iter().flat_map(|q| q.lines.iter().cloned()),
        ));
    }
    f.map.insert("개정문".into(), Fill::Blocks(body));

    let ad = addenda::generate(p, s, today);
    warnings.extend(ad.warnings.iter().cloned());
    let mut adb = vec![
        blank_line(false),
        blank_line(false),
        title(&ad.title, Look::SubTitle, false),
    ];
    adb.extend(body_lines(ad.lines.iter().cloned()));
    f.map.insert("부칙".into(), Fill::Blocks(adb));

    let table = compare::table(p, s);
    let blocks = if p.meta.work_kind == WorkKind::Partial && !table.rows.is_empty() {
        let rows = table
            .rows
            .iter()
            .map(|r| match r {
                Row::Pair {
                    current, revised, ..
                } => {
                    let (mut c, mut r) = (cell(current), cell(revised));
                    indent_like(&mut c, &r);
                    indent_like(&mut r, &c);
                    [c, r]
                }
                Row::Center {
                    current, revised, ..
                } => {
                    let c = |sp: &[Span]| vec![Para::head_cell(spans_to_runs(sp))];
                    [c(current), c(revised)]
                }
            })
            .collect();
        vec![
            title(COMPARE_TITLE, Look::Title, true),
            Block::Table {
                head: COMPARE_HEAD.map(String::from),
                rows,
            },
        ]
    } else {
        // 제정·전부개정·폐지에는 대비표가 없다: 빈칸 문단을 지운다.
        vec![]
    };
    f.map.insert("대비표".into(), Fill::Blocks(blocks));
    f.required = vec!["개정문".into()];
    (f, warnings)
}

/// 공식 서식에 미리 넣는 스타일(`docs/hwpx-output.md` 4.3절 이름, 원본 숫자).
const STYLES: [&str; 21] = [
    "법령기본스타일",
    "조",
    "항",
    "호",
    "목",
    "세호",
    "세목",
    "세세호",
    "세세목",
    "편장절관",
    "조_표",
    "항_표",
    "호_표",
    "목_표",
    "세호_표",
    "세목_표",
    "세세호_표",
    "세세목_표",
    "편장절관_표",
    "주석_표",
    "제명_표",
];

/// 공식 서식: 스타일 없는 빈 문서(`blank`)에 법령 스타일을 원본 숫자로 넣고 본문을 빈칸 문단으로 채운다.
/// 원본 파일이나 사용자 견본을 바탕으로 쓰지 않는다(4.2절).
pub fn official_template() -> Result<Vec<u8>, Error> {
    // 제목 14pt 굵게 → 바로 본문 → 빈 줄 (LRP_ASS_BODY_01)
    template_with(&[
        ("제안이유", Look::SubTitle),
        ("{{제안이유}}", Look::Normal),
        ("", Look::Normal),
        ("주요내용", Look::SubTitle),
        ("{{주요내용}}", Look::Normal),
        ("", Look::Normal),
        ("{{개정문}}", Look::Normal),
        ("{{부칙}}", Look::Normal),
        ("{{대비표}}", Look::Normal),
    ])
}

/// 법령 스타일을 넣은 빈 문서에 문단들을 적는다.
pub fn template_with(lines: &[(&str, Look)]) -> Result<Vec<u8>, Error> {
    let mut entries = blank::entries();
    let mut sh = Shapes::new(package::text(&entries, "Contents/header.xml").ok_or(Error::NotHwpx)?);
    let base = StyleRef {
        id: 0,
        para: 0,
        chars: 0,
    };
    for name in STYLES {
        sh.style(name, &base);
    }
    let body: String = lines
        .iter()
        .map(|&(text, look)| {
            let runs = if text.is_empty() {
                vec![]
            } else {
                vec![Run {
                    text: text.into(),
                    look,
                }]
            };
            sh.para_xml(&Para::new(Some("법령기본스타일"), runs), &base)
        })
        .collect();
    package::set_text(
        &mut entries,
        "Contents/section0.xml",
        blank::section(&format!("{}{body}", blank::section_head())),
    );
    package::set_text(&mut entries, "Contents/header.xml", sh.header.xml.clone());
    package::write(&entries)
}
