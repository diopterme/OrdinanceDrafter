//! 조례 안에서 가리킨 곳 확인: 조ㆍ항ㆍ호 번호가 밀렸는데 그 번호를 가리키는 글(「제3조에 따른」)은
//! 그대로 남아 엉뚱한 곳을 가리키는 자리.
//!
//! 현행 글에도 똑같이 있던 가리킴만 본다. 새로 쓰거나 고친 가리킴은 사용자가 새 번호로 썼다고 본다.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use super::{Finding, Fix, JOINERS};
use crate::amend::josa::eul;
use crate::amend::locate::{Comp, path_str};
use crate::model::{Kind, Node, NodeId, Num, Project, walk};
use crate::numbering::revised_numbers;

static PART: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"제(\d+)(조|항|호)(?:의(\d+))?").unwrap());
/// 이 말 바로 뒤의 번호는 다른 법령ㆍ부칙의 것이다(「「지하수법」 제7조」, 「같은 법 제17조」, 「영 제5조」,
/// 「「주차장법 시행령」(이하 “영”이라 한다) 제12조」).
const OTHER_LAW_ENDS: [&str; 9] = [
    "」",
    "법",
    "영",
    "령",
    "규칙",
    "조례",
    "부칙",
    "같은 조",
    "한다)",
];

/// 글 한 줄에서 찾은 가리킴: 원문 글자와 조ㆍ항ㆍ호 번호들.
struct Ref {
    /// 글 안 자리(바이트).
    start: usize,
    raw: String,
    comps: Vec<(Kind, Num)>,
}

fn kind_of(unit: &str) -> Kind {
    match unit {
        "조" => Kind::Jo,
        "항" => Kind::Hang,
        _ => Kind::Ho,
    }
}

/// 이 조례 안을 가리키는 것만. 「제3조제2항제1호」는 하나로 묶는다.
fn refs_in(text: &str) -> Vec<Ref> {
    let mut out: Vec<Ref> = Vec::new();
    let (mut last_end, mut last_other) = (0, false);
    let mut joined_end = usize::MAX;
    for m in PART.captures_iter(text) {
        let whole = m.get(0).expect("전체");
        let kind = kind_of(&m[2]);
        let num = crate::import::text::num(m.get(1), m.get(3));
        // 바로 붙은 다음 단계(「제3조제2항」)는 앞 가리킴에 잇는다.
        if whole.start() == joined_end {
            if let Some(r) = out.last_mut().filter(|_| !last_other) {
                r.raw.push_str(whole.as_str());
                r.comps.push((kind, num));
            }
            joined_end = whole.end();
            last_end = whole.end();
            continue;
        }
        let before = text[..whole.start()].trim_end();
        let gap = text[last_end..whole.start()].trim();
        let other = if last_end > 0 && JOINERS.contains(&gap) {
            last_other
        } else {
            OTHER_LAW_ENDS.iter().any(|e| before.ends_with(e)) && !before.ends_with("이 조례")
        };
        if !other {
            out.push(Ref {
                start: whole.start(),
                raw: whole.as_str().to_string(),
                comps: vec![(kind, num)],
            });
        }
        last_other = other;
        joined_end = whole.end();
        last_end = whole.end();
    }
    out
}

struct Tree<'a> {
    node: HashMap<NodeId, &'a Node>,
    parent: HashMap<NodeId, NodeId>,
}

impl<'a> Tree<'a> {
    fn new(body: &'a [Node]) -> Self {
        let (mut node, mut parent) = (HashMap::new(), HashMap::new());
        walk(body, &mut |n, p| {
            node.insert(n.id, n);
            if let Some(p) = p {
                parent.insert(n.id, p.id);
            }
        });
        Self { node, parent }
    }

    /// 자신 또는 가장 가까운 윗단계 가운데 이 단계인 것.
    fn up(&self, id: NodeId, kind: &Kind) -> Option<&'a Node> {
        let mut at = Some(id);
        while let Some(i) = at {
            let n = self.node.get(&i)?;
            if &n.kind == kind {
                return Some(n);
            }
            at = self.parent.get(&i).copied();
        }
        None
    }
}

/// 아래 칸에서 단계ㆍ번호로 찾기. 항 없이 호를 둔 조(숨은 ①)는 그 항 아래에서 찾는다.
fn child<'a>(n: &'a Node, kind: &Kind, num: Num) -> Option<&'a Node> {
    let direct = n
        .children
        .iter()
        .find(|c| &c.kind == kind && c.number == Some(num));
    direct.or_else(|| match (&n.kind, kind, n.children.as_slice()) {
        (Kind::Jo, Kind::Ho, [h]) if h.kind == Kind::Hang => child(h, kind, num),
        _ => None,
    })
}

/// 현행에서 가리킨 칸. 첫 단계가 항ㆍ호면 이 글이 놓인 조ㆍ항 안을 가리킨다.
fn target<'a>(
    cur: &Tree<'a>,
    jos: &HashMap<Num, &'a Node>,
    at: NodeId,
    comps: &[(Kind, Num)],
) -> Option<&'a Node> {
    let (k0, n0) = &comps[0];
    let mut n = match k0 {
        Kind::Jo => *jos.get(n0)?,
        Kind::Hang => child(cur.up(at, &Kind::Jo)?, k0, *n0)?,
        _ => child(
            cur.up(at, &Kind::Hang).or_else(|| cur.up(at, &Kind::Jo))?,
            k0,
            *n0,
        )?,
    };
    for (k, num) in &comps[1..] {
        n = child(n, k, *num)?;
    }
    Some(n)
}

/// 이 칸을 같은 모양(조부터, 또는 항ㆍ호부터)으로 다시 쓴 개정안 번호.
fn new_path(rev: &Tree, nums: &HashMap<NodeId, Num>, id: NodeId, kinds: &[Kind]) -> Option<String> {
    let mut comps = Vec::new();
    let mut at = Some(id);
    for k in kinds.iter().rev() {
        let n = rev.up(at?, k)?;
        comps.push(Comp::new(k.clone(), *nums.get(&n.id)?));
        at = rev.parent.get(&n.id).copied();
    }
    comps.reverse();
    Some(path_str(&comps))
}

pub fn stale(p: &Project) -> Vec<Finding> {
    let cur = Tree::new(&p.current.body);
    let rev = Tree::new(&p.revised.body);
    let nums = revised_numbers(&p.current, &p.revised, p.meta.work_kind);
    let mut jos: HashMap<Num, &Node> = HashMap::new();
    walk(&p.current.body, &mut |n, _| {
        if let (Kind::Jo, Some(num)) = (&n.kind, n.number) {
            jos.insert(num, n);
        }
    });
    let mut out: Vec<Finding> = Vec::new();
    walk(&p.revised.body, &mut |n, _| {
        let Some(old) = cur.node.get(&n.id) else {
            return;
        };
        if n.deleted {
            return;
        }
        for r in refs_in(&n.text) {
            if !old.text.contains(&r.raw) {
                continue;
            }
            let Some(t) = target(&cur, &jos, n.id, &r.comps) else {
                continue;
            };
            let what = match (t.kind == Kind::Jo, &t.title) {
                (true, Some(title)) => format!("{}({title})", r.raw),
                _ => r.raw.clone(),
            };
            let kinds: Vec<Kind> = r.comps.iter().map(|c| c.0.clone()).collect();
            let gone = rev.node.get(&t.id).is_none_or(|x| x.deleted);
            let eul = eul(&what).unwrap_or("을");
            let (text, basis, fix) = if gone {
                (
                    format!("「{}」: 지운 {what}{eul} 가리킵니다", r.raw),
                    None,
                    None,
                )
            } else {
                match new_path(&rev, &nums, t.id, &kinds) {
                    Some(now) if now != r.raw => (
                        format!(
                            "「{}」: 번호를 밀기 전 {what}{eul} 가리킨 글입니다. 그곳은 지금 {now}입니다",
                            r.raw
                        ),
                        Some(&super::basis::SHIFTED_REFS),
                        n.text
                            .get(r.start..)
                            .is_some_and(|t| t.starts_with(&r.raw))
                            .then(|| Fix {
                                start: r.start,
                                found: r.raw.clone(),
                                to: now,
                            }),
                    ),
                    _ => continue,
                }
            };
            let f = Finding {
                id: n.id,
                text,
                basis,
                fix,
            };
            if !out.contains(&f) {
                out.push(f);
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::text::parse_lines;
    use crate::model::*;

    fn refs(t: &str) -> Vec<String> {
        refs_in(t).into_iter().map(|r| r.raw).collect()
    }

    #[test]
    fn finds_only_own_references() {
        assert_eq!(refs("제3조에 따른 지원"), vec!["제3조"]);
        assert_eq!(refs("제3조제2항제1호에 따라"), vec!["제3조제2항제1호"]);
        assert_eq!(
            refs("「지하수법」 제7조 및 제8조의 규정에 따라"),
            Vec::<String>::new()
        );
        assert_eq!(
            refs("같은 법 제17조, 영 제5조, 법 시행규칙 제3조"),
            Vec::<String>::new()
        );
        assert_eq!(refs("「법」 제3조 및 이 조례 제5조"), vec!["제5조"]);
        assert_eq!(
            refs("「주차장법 시행령」(이하 “영”이라 한다) 제12조제1항"),
            Vec::<String>::new()
        );
        assert_eq!(refs("제2항부터 제4항까지"), vec!["제2항", "제4항"]);
        assert_eq!(refs("제1항제2호의2"), vec!["제1항제2호의2"]);
        // 「과」로 이어도 앞 법령의 것이다.
        assert_eq!(refs("「법」 제3조제1항과 제5항"), Vec::<String>::new());
    }

    fn project(text: &str) -> Project {
        let mut next = 1;
        let body = parse_lines(text.lines(), &mut next);
        let doc = Doc {
            title: "시험 조례".into(),
            body,
            ..Default::default()
        };
        Project::new(
            WorkKind::Partial,
            LawKind::Local("조례".into()),
            doc.title.clone(),
            doc.clone(),
            doc,
            next,
        )
    }

    const SRC: &str = "제1조(목적) 목적이다.\n제2조(지원) ① 군수는 지원할 수 있다.\n② 제1항의 지원은 예산 범위에서 한다.\n제3조(신청) 제2조에 따른 지원을 받으려는 사람은 신청한다.";

    #[test]
    fn pushed_back_jo_is_found() {
        let p = project(SRC);
        let (q, new) = crate::ops::insert_after(&p, p.revised.body[0].id, Kind::Jo).unwrap();
        let q = crate::ops::set_shift_after(&q, new, true).unwrap();
        let f = stale(&q);
        assert_eq!(
            f.len(),
            1,
            "{:?}",
            f.iter().map(|x| &x.text).collect::<Vec<_>>()
        );
        assert_eq!(
            f[0].text,
            "「제2조」: 번호를 밀기 전 제2조(지원)를 가리킨 글입니다. 그곳은 지금 제3조입니다"
        );
        let fix = f[0].fix.clone().expect("바꿀 말");
        assert_eq!((fix.found.as_str(), fix.to.as_str()), ("제2조", "제3조"));
        assert!(super::super::replace_in(&q, &[f[0].id], "제2조", "제3조").is_some());
    }

    #[test]
    fn branch_number_changes_nothing_and_deleted_is_found() {
        let p = project(SRC);
        let (q, _) = crate::ops::insert_after(&p, p.revised.body[0].id, Kind::Jo).unwrap();
        assert!(
            stale(&q).is_empty(),
            "가지번호(제1조의2)면 뒤 번호가 그대로다"
        );
        let q = crate::ops::delete(&p, p.revised.body[1].id).unwrap();
        assert_eq!(
            stale(&q)[0].text,
            "「제2조」: 지운 제2조(지원)를 가리킵니다"
        );
    }
}
