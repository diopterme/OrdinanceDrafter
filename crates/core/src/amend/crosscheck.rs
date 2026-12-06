//! 되짚기 검사 곁가지: 대비표 글이 현행ㆍ개정안과 맞는지, 개정문과 같은 조를 다루는지, 조사가 맞는지.

use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use regex::Regex;

use super::replay::{expected, render};
use super::{AmendmentText, Settings};
use crate::compare::{self, Para, Row, Span};
use crate::model::{Kind, Node, NodeId, Project, WorkKind};

fn norm(s: &str) -> String {
    s.replace('·', "ㆍ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

const MARKERS: [&str; 8] = [
    compare::OMITTED,
    compare::SAME,
    compare::NEW,
    compare::DELETED,
    compare::ALREADY_DELETED,
    compare::PROVISO_NEW,
    compare::BACK_NEW,
    "(현행",
];

fn pieces(p: &Para) -> Vec<String> {
    let mut out = vec![String::new()];
    for s in &p.spans {
        match s {
            Span::Text(x) | Span::Underline(x) => out.last_mut().unwrap().push_str(x),
            Span::Dashes(_) => out.push(String::new()),
        }
    }
    out.into_iter()
        .map(|x| norm(&x))
        .filter(|x| !x.is_empty())
        .collect()
}

fn has_marker(p: &Para) -> bool {
    p.spans.iter().any(|s| matches!(s, Span::Text(x) | Span::Underline(x) if MARKERS.iter().any(|m| x.contains(m)) || x.contains('<')))
}

/// 조각들이 차례대로 들어 있는가.
fn in_order(line: &str, ps: &[String]) -> bool {
    let mut at = 0;
    for p in ps {
        match line[at..].find(p.as_str()) {
            Some(i) => at += i + p.len(),
            None => return false,
        }
    }
    true
}

fn jo_map(nodes: &[Node], out: &mut HashMap<NodeId, NodeId>) {
    fn go(nodes: &[Node], jo: Option<NodeId>, out: &mut HashMap<NodeId, NodeId>) {
        for n in nodes {
            let j = if n.kind == Kind::Jo { Some(n.id) } else { jo };
            if let Some(j) = j {
                out.insert(n.id, j);
            }
            go(&n.children, j, out);
        }
    }
    go(nodes, None, out);
}

/// 대비표 검사. 비면 통과.
pub fn check_table(p: &Project, a: &AmendmentText) -> Vec<String> {
    let mut bad = Vec::new();
    if p.meta.work_kind != WorkKind::Partial {
        return bad;
    }
    let t = compare::table(p, &Settings::default());
    let cur: Vec<String> = render(&p.current.body).iter().map(|l| norm(l)).collect();
    let rev: Vec<String> = render(&expected(p)).iter().map(|l| norm(l)).collect();
    let mut jo_of = HashMap::new();
    jo_map(&p.current.body, &mut jo_of);
    jo_map(&p.revised.body, &mut jo_of);
    let mut table_jos = BTreeSet::new();
    for r in &t.rows {
        let Row::Pair {
            current,
            revised,
            node_ids,
        } = r
        else {
            continue;
        };
        table_jos.extend(node_ids.iter().filter_map(|i| jo_of.get(i)));
        for para in current.iter().filter(|x| !has_marker(x)) {
            let s = pieces(para).join("");
            if !s.is_empty() && !cur.contains(&s) {
                bad.push(format!("대비표 현행 칸 글이 현행 조문과 다릅니다: {s}"));
            }
        }
        for para in revised.iter().filter(|x| !has_marker(x)) {
            let ps = pieces(para);
            if !ps.is_empty() && !rev.iter().any(|l| in_order(l, &ps)) {
                bad.push(format!(
                    "대비표 개정안 칸 글이 개정안 조문에 없습니다: {}",
                    ps.join(" … ")
                ));
            }
        }
    }
    let amend_jos: BTreeSet<NodeId> = a
        .sentences
        .iter()
        .flat_map(|s| &s.clauses)
        .flat_map(|c| &c.node_ids)
        .filter_map(|i| jo_of.get(i).copied())
        .collect();
    let table_jos: BTreeSet<NodeId> = table_jos.into_iter().copied().collect();
    if amend_jos != table_jos {
        bad.push(format!(
            "개정문이 다루는 조와 대비표의 조가 다릅니다(개정문 {}개, 대비표 {}개)",
            amend_jos.len(),
            table_jos.len()
        ));
    }
    bad
}

/// 받침: None은 판단 못 함, Some(0)은 없음, Some(8)은 ㄹ, 그 밖은 있음.
fn jong(s: &str) -> Option<u32> {
    let t = s.trim_end_matches(|c: char| ")」』’”]〉>".contains(c));
    let digits: String = t.chars().rev().take_while(char::is_ascii_digit).collect();
    if !digits.is_empty() {
        let zeros = digits.chars().take_while(|&c| c == '0').count();
        if zeros > 0 && zeros < digits.len() {
            return Some(1); // 십ㆍ백ㆍ천ㆍ만: 받침 있음
        }
        return Some(match digits.chars().next()? {
            '1' | '7' | '8' => 8,
            '0' | '3' | '6' => 1,
            _ => 0,
        });
    }
    let c = t.chars().last()? as u32;
    (0xAC00..=0xD7A3).contains(&c).then(|| (c - 0xAC00) % 28)
}

static QUOTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"“([^”]*)”(을|를|으로|로)(?:[ ,]|$)").unwrap());
static PLACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(제\d+(?:조|항|호)(?:의\d+)?|[가-힣]목|까지|서식|별표 \d+(?:의\d+)?)(을|를|으로|로)(?:[ ,]|$)").unwrap()
});

/// 조사 검사(을/를, 으로/로). 비면 통과.
pub fn check_josa(a: &AmendmentText) -> Vec<String> {
    let mut bad = Vec::new();
    for c in a.sentences.iter().flat_map(|s| &s.clauses) {
        for re in [&*QUOTED, &*PLACE] {
            for m in re.captures_iter(&c.text) {
                let Some(j) = jong(&m[1]) else { continue };
                let ok = match &m[2] {
                    "을" => j != 0,
                    "를" => j == 0,
                    "으로" => j != 0 && j != 8,
                    _ => j == 0 || j == 8,
                };
                if !ok {
                    bad.push(format!(
                        "조사가 맞지 않습니다: 「{}{}」 ({})",
                        &m[1], &m[2], c.text
                    ));
                }
            }
        }
    }
    bad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn josa_by_final_sound() {
        assert_eq!(jong("시장"), Some(21));
        assert_eq!(jong("(신고)"), Some(0));
        assert_eq!(jong("제10"), Some(1));
        assert_eq!(jong("제7"), Some(8));
        let a = AmendmentText {
            title: String::new(),
            lead: String::new(),
            sentences: vec![super::super::Sentence {
                clauses: vec![super::super::Clause {
                    text: "제3조 중 “시장”를 “군수”으로 한다.".into(),
                    node_ids: vec![],
                }],
                quotes: vec![],
            }],
            warnings: vec![],
        };
        assert_eq!(check_josa(&a).len(), 2);
    }
}
