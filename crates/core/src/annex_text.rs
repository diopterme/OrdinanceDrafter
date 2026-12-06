//! 별표 한글 파일의 글(표 밖 문단과 표 칸)과 칸 단위 개정. [기준 p.770–772]
//!
//! - 「별표 1의 대구청의 위치란 중 “A”를 “B”로 한다.」: 바뀐 칸의 행 이름(첫 칸)과 열 이름(머리 칸)으로 가리킨다.
//! - 가리킬 이름이 없으면 「별표 1 중 “A”를 “B”로 한다.」(“A”가 별표 안에 한 번만 있을 때).
//! - 그 밖(표 모양이 바뀜, 머리 칸이 바뀜, 바뀐 곳이 많음, 파일을 못 읽음)은 지금처럼 「별표 1을 별지와 같이 한다.」
//!
//! 읽기는 jw-hwp-core(.hwp, .hwpx 둘 다).

use serde::{Deserialize, Serialize};

use crate::amend::diff::{Rep, diff_text};
use crate::file::Files;
use crate::model::{Annex, FileRef, Project};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnexText {
    /// 이 글을 읽은 파일. 별표 파일이 바뀌면 다시 읽는다.
    pub file: FileRef,
    /// 읽지 못했으면 false(칸 단위 개정 안 함).
    pub readable: bool,
    /// 표 밖 문단.
    pub paras: Vec<String>,
    pub tables: Vec<Table>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table {
    pub rows: u16,
    pub cols: u16,
    /// 합친 칸은 왼쪽 위 칸 하나만.
    pub cells: Vec<Cell>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    pub row: u16,
    pub col: u16,
    pub row_span: u16,
    pub col_span: u16,
    pub text: String,
}

/// 한글 파일 하나를 읽는다. jw-hwp-core는 경로만 받으므로 임시 파일을 거친다.
pub fn read(file: &str, bytes: &[u8]) -> AnnexText {
    let fail = AnnexText {
        file: file.into(),
        ..Default::default()
    };
    let ext = file
        .rsplit_once('.')
        .map_or("", |(_, e)| e)
        .to_ascii_lowercase();
    if ext != "hwp" && ext != "hwpx" {
        return fail;
    }
    // 여러 스레드가 함께 읽어도 겹치지 않게 차례 번호를 붙인다.
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = std::env::temp_dir().join(format!(
        "ordinance-annex-{}-{}.{ext}",
        std::process::id(),
        SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    if std::fs::write(&tmp, bytes).is_err() {
        return fail;
    }
    let doc = jw_hwp_core::open(&tmp);
    let _ = std::fs::remove_file(&tmp);
    let Ok(doc) = doc else { return fail };
    let mut out = AnnexText {
        file: file.into(),
        readable: true,
        ..Default::default()
    };
    for s in &doc.sections {
        out.paras.extend(
            s.paragraphs
                .iter()
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty()),
        );
        out.tables.extend(s.tables.iter().map(|t| {
            Table {
                rows: t.rows,
                cols: t.cols,
                cells: t
                    .cells
                    .iter()
                    .flatten()
                    .flatten()
                    .map(|c| Cell {
                        row: c.row,
                        col: c.col,
                        row_span: c.row_span.max(1),
                        col_span: c.col_span.max(1),
                        text: one_line(&c.text),
                    })
                    .collect(),
            }
        }));
    }
    out
}

/// 칸 안 여러 줄을 한 줄로(빈칸 하나).
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 파일이 붙었는데 글을 아직 읽지 않았거나 다른 파일 글이면 읽어 넣는다.
pub fn fill(p: &Project, files: &Files) -> Project {
    let stale = |a: &Annex| {
        a.file.as_ref().is_some_and(|f| {
            a.content.as_ref().is_none_or(|c| &c.file != f) && files.contains_key(f)
        })
    };
    if !p
        .current
        .annexes
        .iter()
        .chain(&p.revised.annexes)
        .any(stale)
    {
        return p.clone();
    }
    let mut out = p.clone();
    for a in out
        .current
        .annexes
        .iter_mut()
        .chain(out.revised.annexes.iter_mut())
    {
        if stale(a) {
            let f = a.file.clone().unwrap_or_default();
            a.content = Some(read(&f, &files[&f]));
        }
    }
    out
}

/// 바뀐 곳 하나: 가리키는 말(「별표 1」 뒤에 붙음)과 바꾼 글.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// 「대구청의 위치란」. 없으면 별표 전체에서 찾는다(「별표 1 중」).
    pub place: Option<String>,
    pub reps: Vec<Rep>,
}

/// 칸 이름. 글자 사이를 띄운 머리(「관 할 구 역」)는 붙이고, 낱말 사이 빈칸(「구비서류의 종류」)은 둔다.
fn cell_name(s: &str) -> String {
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.iter().all(|w| w.chars().count() == 1) {
        words.concat()
    } else {
        words.join(" ")
    }
}

/// 칸 (r, c)를 덮는 칸.
fn covering(t: &Table, r: u16, c: u16) -> Option<&Cell> {
    t.cells
        .iter()
        .find(|x| x.row <= r && r < x.row + x.row_span && x.col <= c && c < x.col + x.col_span)
}

/// 번호뿐이거나(「2」) 「1.」「가.」「1)」로 시작하는 행 이름은 「제2호나목」처럼 써야 해서 이름으로 쓰지 않는다.
fn is_list_label(s: &str) -> bool {
    let mut it = s.chars();
    let first = it.next();
    let second = it.next();
    s.chars().all(|c| c.is_ascii_digit() || c == '.')
        || matches!((first, second), (Some(a), Some('.' | ')')) if a.is_ascii_digit() || ('가'..='하').contains(&a))
}

/// 바뀐 칸 (표, 칸)의 「행 이름의 열 이름란」.
fn place(t: &Table, cell: &Cell) -> Option<String> {
    let head_rows = t
        .cells
        .iter()
        .filter(|c| c.row == 0)
        .map(|c| c.row_span)
        .max()
        .unwrap_or(1);
    if cell.row < head_rows || cell.col == 0 {
        return None;
    }
    let row_name = cell_name(&covering(t, cell.row, 0)?.text);
    let col_name = cell_name(&covering(t, head_rows - 1, cell.col)?.text);
    if row_name.is_empty() || col_name.is_empty() || is_list_label(&row_name) {
        return None;
    }
    // 같은 이름의 행이 둘이면 어느 행인지 모른다.
    let same_rows = t
        .cells
        .iter()
        .filter(|c| c.col == 0 && c.row >= head_rows && cell_name(&c.text) == row_name)
        .count();
    (same_rows == 1).then(|| format!("{row_name}의 {col_name}란"))
}

/// 현행 → 개정 별표의 칸 단위 고침. 칸 단위로 못 쓰면 None(별표 전체를 다시 쓴다).
pub fn edits(cur: &AnnexText, rev: &AnnexText, josa: &[&str], max: usize) -> Option<Vec<Edit>> {
    if !cur.readable
        || !rev.readable
        || cur.paras.len() != rev.paras.len()
        || cur.tables.len() != rev.tables.len()
    {
        return None;
    }
    let all: String = cur
        .paras
        .iter()
        .cloned()
        .chain(
            cur.tables
                .iter()
                .flat_map(|t| t.cells.iter().map(|c| c.text.clone())),
        )
        .collect::<Vec<_>>()
        .join("\n");
    let once = |r: &Rep| all.matches(&r.from).count() == 1;
    let mut out = Vec::new();
    let diff = |a: &str, b: &str| -> Option<Option<Vec<Rep>>> {
        if a == b {
            return Some(None);
        }
        let d = diff_text(a, b, josa)?;
        (!d.reps.is_empty() && d.reps.iter().all(|r| !r.from.is_empty())).then_some(Some(d.reps))
    };
    for (a, b) in cur.paras.iter().zip(&rev.paras) {
        if let Some(reps) = diff(a, b)? {
            if !reps.iter().all(once) {
                return None;
            }
            out.push(Edit { place: None, reps });
        }
    }
    for (ta, tb) in cur.tables.iter().zip(&rev.tables) {
        let shape = |t: &Table| {
            t.cells
                .iter()
                .map(|c| (c.row, c.col, c.row_span, c.col_span))
                .collect::<Vec<_>>()
        };
        if (ta.rows, ta.cols) != (tb.rows, tb.cols) || shape(ta) != shape(tb) {
            return None;
        }
        for (ca, cb) in ta.cells.iter().zip(&tb.cells) {
            let Some(reps) = diff(&ca.text, &cb.text)? else {
                continue;
            };
            // 이름으로 못 가리키면 바꾼 글이나 칸 글 전체가 별표 안에 한 번만 있을 때 「별표 1 중」.
            let whole = || {
                vec![Rep {
                    from: ca.text.clone(),
                    to: cb.text.clone(),
                    each: false,
                }]
            };
            match place(ta, ca) {
                Some(at) => out.push(Edit {
                    place: Some(at),
                    reps,
                }),
                None if reps.iter().all(once) => out.push(Edit { place: None, reps }),
                None if once(&whole()[0]) => out.push(Edit {
                    place: None,
                    reps: whole(),
                }),
                None => return None,
            }
        }
    }
    (!out.is_empty() && out.len() <= max).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(row: u16, col: u16, text: &str) -> Cell {
        Cell {
            row,
            col,
            row_span: 1,
            col_span: 1,
            text: text.into(),
        }
    }

    fn fee(big: &str, small: &str) -> AnnexText {
        AnnexText {
            file: "a.hwpx".into(),
            readable: true,
            paras: vec![
                "[별표 1] 사용료(제7조 관련)".into(),
                "1. 사용료는 1회 기준이다.".into(),
            ],
            tables: vec![Table {
                rows: 3,
                cols: 3,
                cells: vec![
                    cell(0, 0, "시 설"),
                    cell(0, 1, "사 용 료"),
                    cell(0, 2, "비 고"),
                    cell(1, 0, "대강당"),
                    cell(1, 1, big),
                    cell(1, 2, "4시간"),
                    cell(2, 0, "소 강 당"),
                    cell(2, 1, small),
                    cell(2, 2, "4시간"),
                ],
            }],
        }
    }

    fn run(a: &AnnexText, b: &AnnexText) -> Option<Vec<Edit>> {
        let s = crate::amend::Settings::default();
        edits(
            a,
            b,
            &s.josa_list.iter().map(String::as_str).collect::<Vec<_>>(),
            12,
        )
    }

    #[test]
    fn one_cell_by_row_and_column() {
        let e = run(&fee("5,000원", "3,000원"), &fee("7,000원", "3,000원")).unwrap();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].place.as_deref(), Some("대강당의 사용료란"));
        assert_eq!(
            (e[0].reps[0].from.as_str(), e[0].reps[0].to.as_str()),
            ("5,000원", "7,000원")
        );
    }

    #[test]
    fn same_text_elsewhere_still_named_by_cell() {
        // 「4시간」은 두 칸에 있지만 행ㆍ열 이름으로 가리키므로 된다.
        let mut b = fee("5,000원", "3,000원");
        b.tables[0].cells[5].text = "3시간".into();
        let e = run(&fee("5,000원", "3,000원"), &b).unwrap();
        assert_eq!(e[0].place.as_deref(), Some("대강당의 비고란"));
    }

    #[test]
    fn paragraph_outside_table() {
        let mut b = fee("5,000원", "3,000원");
        b.paras[1] = "1. 사용료는 1일 기준이다.".into();
        let e = run(&fee("5,000원", "3,000원"), &b).unwrap();
        assert_eq!(e[0].place, None);
    }

    #[test]
    fn changed_shape_falls_back() {
        // 머리 칸은 이름으로 못 가리켜 별표 전체에서 찾는다. 「사」는 다른 곳에도 있어 칸 글 전체로.
        let mut b = fee("5,000원", "3,000원");
        b.tables[0].cells[1].text = "이 용 료".into();
        let e = run(&fee("5,000원", "3,000원"), &b).unwrap();
        assert_eq!(
            (e[0].place.as_deref(), e[0].reps[0].from.as_str()),
            (None, "사 용 료")
        );
        // 번호뿐인 행 이름(「2」)은 쓰지 않는다.
        let (mut a, mut b) = (fee("5,000원", "3,000원"), fee("5,000원", "3,500원"));
        a.tables[0].cells[6].text = "2".into();
        b.tables[0].cells[6].text = "2".into();
        assert_eq!(run(&a, &b).unwrap()[0].place, None);
        let mut b = fee("5,000원", "3,000원");
        b.tables[0].rows = 4;
        assert!(run(&fee("5,000원", "3,000원"), &b).is_none());
        let unread = AnnexText {
            readable: false,
            ..fee("5,000원", "3,000원")
        };
        assert!(run(&unread, &fee("7,000원", "3,000원")).is_none());
    }
}
