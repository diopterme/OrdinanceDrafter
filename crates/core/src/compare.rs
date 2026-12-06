//! 신구조문대비표. `docs/comparison-table-rules.md`.
//!
//! 개정문과 같은 변경 목록(`amend::changes`)에서 만든다. 밑줄 범위 = 개정문 인용 범위.

use std::collections::HashMap;

use crate::amend::changes::{ChangeList, ItemKind, collect};
use crate::amend::diff::Rep;
use crate::amend::{Ctx, Settings};
use crate::label::label;
use crate::layout;
use crate::model::{Kind, Node, NodeId, Project, WorkKind};

mod build;
mod dash;

use build::Builder;
use dash::Dasher;

pub const OMITTED: &str = "(생  략)";
pub const SAME: &str = "(현행과 같음)";
pub const NEW: &str = "<신  설>";
pub const DELETED: &str = "<삭  제>";
pub const ALREADY_DELETED: &str = "삭  제";
pub const PROVISO_NEW: &str = "<단서 신설>";
pub const BACK_NEW: &str = "<후단 신설>";
/// 가운뎃점(U+318D).
const DOT: &str = "ㆍ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Span {
    Text(String),
    Underline(String),
    Dashes(usize),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Para {
    pub spans: Vec<Span>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Pair {
        current: Vec<Para>,
        revised: Vec<Para>,
        node_ids: Vec<NodeId>,
    },
    /// 제명 등 가운데 행.
    Center {
        current: Vec<Span>,
        revised: Vec<Span>,
        node_ids: Vec<NodeId>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComparisonTable {
    pub rows: Vec<Row>,
}

fn plain(s: impl Into<String>) -> Span {
    Span::Text(s.into())
}
fn underline(s: impl Into<String>) -> Span {
    Span::Underline(s.into())
}

/// 옆 조각과 같은 종류면 합친다.
fn push(spans: &mut Vec<Span>, s: Span) {
    match (spans.last_mut(), &s) {
        (Some(Span::Text(a)), Span::Text(b)) | (Some(Span::Underline(a)), Span::Underline(b)) => {
            a.push_str(b)
        }
        (Some(Span::Dashes(a)), Span::Dashes(b)) => *a += b,
        _ => {
            if !matches!(&s, Span::Text(x) | Span::Underline(x) if x.is_empty()) {
                spans.push(s)
            }
        }
    }
}

const OPEN: char = '\u{E000}';
const CLOSE: char = '\u{E001}';

/// 인용 쌍의 자리에 표시를 넣는다. `side_to`면 개정 글(바꾼 뒤), 아니면 현행 글.
fn mark(cur: &str, reps: &[Rep], side_to: bool) -> String {
    let norm = cur.split_whitespace().collect::<Vec<_>>().join(" ");
    reps.iter().fold(norm, |s, r| {
        let with = if side_to {
            format!("{OPEN}{}{CLOSE}", r.to)
        } else {
            format!("{OPEN}{}{CLOSE}", r.from)
        };
        if r.each {
            s.replace(&r.from, &with)
        } else {
            s.replacen(&r.from, &with, 1)
        }
    })
}

/// 표시한 글 → 밑줄 조각(현행 칸).
fn underlined(marked: &str) -> Vec<Span> {
    let mut out = Vec::new();
    for (i, part) in marked.split([OPEN, CLOSE]).enumerate() {
        push(
            &mut out,
            if i % 2 == 1 {
                underline(part)
            } else {
                plain(part)
            },
        );
    }
    out
}

/// 조각들의 글.
fn text_of(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|s| match s {
            Span::Text(x) | Span::Underline(x) => x.clone(),
            Span::Dashes(n) => "-".repeat(*n),
        })
        .collect()
}

/// 신구조문대비표. 일부개정에만 만든다.
pub fn table(p: &Project, s: &Settings) -> ComparisonTable {
    if p.meta.work_kind != WorkKind::Partial {
        return ComparisonTable::default();
    }
    let ctx = Ctx::new(p, s);
    let list: ChangeList = collect(&ctx);
    let mut items: HashMap<NodeId, Vec<ItemKind>> = HashMap::new();
    for it in &list.items {
        items.entry(it.id).or_default().push(it.kind.clone());
    }
    let mut bulk: HashMap<NodeId, Vec<Rep>> = HashMap::new();
    for h in &list.bulk {
        let term = &p.choices.bulk[h.term];
        let each = ctx
            .cur
            .get(&h.id)
            .is_some_and(|e| e.node.text.matches(&term.from).count() > 1);
        bulk.entry(h.id).or_default().push(Rep {
            from: term.from.clone(),
            to: term.to.clone(),
            each,
        });
    }
    let mut cur_order = HashMap::new();
    crate::model::walk(&p.current.body, &mut |n, _| {
        let k = cur_order.len();
        cur_order.insert(n.id, k);
    });
    let mut b = Builder {
        ctx: &ctx,
        items,
        bulk,
        rows: Vec::new(),
        cur_order,
    };
    if let Some((from, to)) = &list.title {
        b.rows.push(Row::Center {
            current: vec![underline(from.clone())],
            revised: vec![underline(to.clone())],
            node_ids: vec![],
        });
    }
    // 바뀐 조: 그 조나 딸린 줄에 변경이 있는 조, 현행 순서(옮긴 조는 현행 자리). 장ㆍ절 제목이 바뀌면 그 자리에 머리 행.
    let mut jos: Vec<&Node> = Vec::new();
    crate::model::walk(&p.revised.body, &mut |n, _| {
        if matches!(
            n.kind,
            Kind::Jo | Kind::Pyeon | Kind::Jang | Kind::Jeol | Kind::Gwan
        ) {
            jos.push(n);
        }
    });
    for jo in b.in_cur_order(jos) {
        if jo.kind != Kind::Jo {
            if b.has(jo.id, |k| matches!(k, ItemKind::Title { .. })) {
                b.place_title(jo);
            }
            continue;
        }
        let mut changed = false;
        crate::model::walk(std::slice::from_ref(jo), &mut |d, _| {
            changed |= b.items.contains_key(&d.id) || b.bulk.contains_key(&d.id)
        });
        if changed {
            b.jo(jo);
        }
    }
    // 예전 부칙: 부칙 머리 행 뒤에 그 부칙의 바뀐 조[기준 각주 695].
    for (a, q) in crate::old_addenda::changed(p) {
        let head = crate::old_addenda::header(a);
        b.rows.push(Row::Center {
            current: vec![plain(head.clone())],
            revised: vec![plain(head)],
            node_ids: vec![a.id],
        });
        let plain = !q
            .revised
            .body
            .iter()
            .chain(&q.current.body)
            .any(|n| n.kind == Kind::Jo);
        b.rows.extend(if plain {
            plain_addendum_rows(&q, s)
        } else {
            table(&q, s).rows
        });
    }
    ComparisonTable { rows: b.rows }
}

/// 조 없이 글만 있는 예전 부칙의 행. 자구만 바뀌면 그 자리에 밑줄과 줄표, 그 밖에는 양쪽 다 밑줄.
fn plain_addendum_rows(q: &Project, s: &Settings) -> Vec<Row> {
    let list = collect(&Ctx::new(q, s));
    let cur = |id| crate::model::find(&q.current.body, id);
    let rev = |id| crate::model::find(&q.revised.body, id);
    let para = |spans| Para { spans };
    let mut rows = Vec::new();
    for it in &list.items {
        let (c, r) = (
            cur(it.id).map(|n| n.text.as_str()),
            rev(it.id).filter(|n| !n.deleted).map(|n| n.text.as_str()),
        );
        let (current, revised) = match (&it.kind, c) {
            (ItemKind::Replace { reps, .. }, Some(c)) => (
                vec![para(underlined(&mark(c, reps, false)))],
                vec![para(Dasher::revised(
                    "",
                    "",
                    &mark(c, reps, false),
                    &mark(c, reps, true),
                ))],
            ),
            _ => (
                vec![para(
                    c.map_or_else(|| vec![plain(NEW)], |c| vec![underline(c)]),
                )],
                vec![para(r.map_or_else(
                    || vec![underline(DELETED)],
                    |r| vec![underline(r)],
                ))],
            ),
        };
        rows.push(Row::Pair {
            current,
            revised,
            node_ids: vec![it.id],
        });
    }
    rows
}

impl ComparisonTable {
    /// 시험·미리보기용 글: 밑줄은 `_…_`, 줄표는 `-`.
    pub fn plain(&self) -> Vec<(String, String)> {
        let fmt = |spans: &[Span]| {
            spans
                .iter()
                .map(|s| match s {
                    Span::Text(x) => x.clone(),
                    Span::Underline(x) => format!("_{x}_"),
                    Span::Dashes(n) => "-".repeat(*n),
                })
                .collect::<String>()
        };
        let paras = |ps: &[Para]| {
            ps.iter()
                .map(|p| fmt(&p.spans))
                .collect::<Vec<_>>()
                .join(" / ")
        };
        self.rows
            .iter()
            .map(|r| match r {
                Row::Pair {
                    current, revised, ..
                } => (paras(current), paras(revised)),
                Row::Center {
                    current, revised, ..
                } => (fmt(current), fmt(revised)),
            })
            .collect()
    }
}

#[cfg(test)]
mod dash_tests {
    use super::*;

    /// (앞말, 현행 앞, 바뀐 현행, 현행 뒤, 바뀐 개정, 사람이 넣은 줄표 수들). 줄 앞 빈칸은 자동으로 붙는다.
    /// 사람이 한글에서 만든 봉화군 조례 입법예고문 대비표(노인건강증진비 조례, 소상공인 조례).
    type HumanRow = (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static [usize],
    );
    const HUMAN: [HumanRow; 3] = [
        (
            "② ",
            "가맹점 등록사항을 변경하거나 해지하고자 하는 자는 ",
            "별지 제5호의",
            " 서식의 복지이용권(바우처)카드 등록 변경ㆍ해지 신청서를 군수에게 제출해야 한다.",
            "별지 제5호",
            &[41, 69],
        ),
        (
            "③ ",
            "제1항에 따른 특례보증 한도는 소상공인 1명에 대하여 ",
            "3천만원이내",
            "로 한다.",
            "4천만원 이내",
            &[42, 5],
        ),
        (
            "제7조(카드의 사용) ① ",
            "카드는 봉화군과 협약이 체결된 관내 ",
            "목욕장업소 및 이ㆍ미용업소",
            "(이하 “가맹점”이라 한다)에서만 사용할 수 있다.",
            "목욕장업소, 이ㆍ미용업소 및 세탁업소",
            &[29, 29],
        ),
    ];

    #[test]
    fn dashes_like_human_tables() {
        for (pre, a, from, b, to, human) in HUMAN {
            let c = format!("{a}{OPEN}{from}{CLOSE}{b}");
            let r = format!("{a}{OPEN}{to}{CLOSE}{b}");
            let spans = Dasher::revised(pre, pre, &c, &r);
            let got: Vec<usize> = spans
                .iter()
                .filter_map(|s| {
                    if let Span::Dashes(n) = s {
                        Some(*n)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(got.len(), human.len(), "{from}");
            for (g, h) in got.iter().zip(human) {
                assert!(g.abs_diff(*h) <= 1, "{from}: 우리 {got:?} 사람 {human:?}");
            }
        }
    }
}
