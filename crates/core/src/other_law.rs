//! 이 조례 이름이나 조 번호가 바뀔 때 그것을 적은 다른 조례를 부칙에서 함께 고치는 문장[기준 p.719–723, 길라잡이 p.337].
//!
//! 그 조례 사본에서 가리킨 조 번호를 새 번호로, 「옛 이름」을 「새 이름」으로 바꾸고 본문 개정문 규칙
//! (이름은 일괄 변경, `amendment-rules.md` 7절)으로 「제2조 중 “「옛 이름」”을 “「새 이름」”으로 한다.」를 만든다.
//! 부칙 「다른 조례의 개정」 조에 넣는다.

use std::collections::HashMap;

use regex::Regex;

use crate::addenda::{Item, ItemKind};
use crate::amend::{Settings, generate};
use crate::import::cited_by::renumber;
use crate::model::{BulkTerm, Doc, Kind, LawKind, Node, Num, Project, WorkKind, find, walk};
use crate::numbering::revised_numbers;

/// 「이름」(글자 사이 빈칸은 달라도 됨).
fn named(name: &str) -> Option<Regex> {
    let key: Vec<String> = name
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| regex::escape(&c.to_string()))
        .collect();
    (!key.is_empty())
        .then(|| Regex::new(&format!(r"「\s*{}\s*」", key.join(r"\s*"))).expect("이름 검사식"))
}

/// 이 작업의 부칙으로 고칠 수 있는 자치법규인가: 조례 부칙으로는 조례만, 규칙 부칙으로는 규칙만[길라잡이 p.332 다. 1)].
pub fn same_form(this: &LawKind, other_title: &str) -> bool {
    let w = match this {
        LawKind::Local(k) if !k.is_empty() => k.as_str(),
        _ => "조례",
    };
    other_title.trim().ends_with(w)
}

/// 「옛 이름」 바로 뒤 조 번호까지 바뀌는 구절(「옛 이름」 제5조 → 「새 이름」 제6조). 이름과 번호를 따로 바꾸면
/// 한 조가 두 문장(조별 문장과 「각각」 문장)에 나뉘므로 한 덩이로 인용한다.
fn joined_terms(
    doc: &Doc,
    old: &str,
    to: &str,
    re: &Regex,
    moves: &HashMap<Num, Num>,
) -> Vec<BulkTerm> {
    let jo = r"제\d+조(?:의\d+)?";
    let cite = Regex::new(&format!(
        r"{}\s*{jo}(?:\s*(?:부터|및|ㆍ|,)\s*{jo})*",
        re.as_str()
    ))
    .expect("구절 검사식");
    let mut out: Vec<BulkTerm> = Vec::new();
    walk(&doc.body, &mut |n, _| {
        for m in cite.find_iter(&n.text) {
            let from = m.as_str();
            let one = Doc {
                body: vec![Node {
                    text: from.into(),
                    children: Vec::new(),
                    ..n.clone()
                }],
                ..Default::default()
            };
            let moved = renumber(&one, old, moves).body.remove(0).text;
            if moved != from && !out.iter().any(|t| t.from == from) {
                out.push(BulkTerm {
                    from: from.into(),
                    to: re.replace_all(&moved, regex::NoExpand(to)).into_owned(),
                });
            }
        }
    });
    out
}

/// 이 조례 현행 조 번호마다 개정 뒤 번호. 지운 조는 None.
pub fn jo_fates(p: &Project) -> HashMap<Num, Option<Num>> {
    let nums = revised_numbers(&p.current, &p.revised, p.meta.work_kind);
    let mut out = HashMap::new();
    walk(&p.current.body, &mut |n, _| {
        if let (Kind::Jo, Some(old)) = (&n.kind, n.number) {
            let kept = find(&p.revised.body, n.id).filter(|x| !x.deleted);
            out.insert(old, kept.and_then(|x| nums.get(&x.id).copied()));
        }
    });
    out
}

/// 다른 조례(`doc`, 이름 `title`)를 고치는 줄들: 「… 일부를 다음과 같이 개정한다.」와 개정 문장. 고칠 곳이 없으면 빈 목록.
/// 그 조례가 가리킨 이 조례의 조 번호를 `moves`대로 바꾸고[기준 p.721 ⑴], 이 조례 이름이 바뀌면(`old` ≠ `new`) 이름도 바꾼다[⑵].
/// 지운 조를 가리킨 곳은 무엇으로 바꿀지 정할 수 없어 사람이 쓴다.
pub fn amend_lines(
    doc: &Doc,
    title: &str,
    kind: &LawKind,
    old: &str,
    new: &str,
    moves: &HashMap<Num, Num>,
) -> Vec<String> {
    let mut revised = Doc {
        title: title.into(),
        body: renumber(doc, old, moves).body,
        ..Default::default()
    };
    let mut seen: Vec<String> = Vec::new();
    let mut joined: Vec<BulkTerm> = Vec::new();
    let to = format!("「{new}」");
    if old != new {
        let Some(re) = named(old) else {
            return Vec::new();
        };
        joined = joined_terms(doc, old, &to, &re, moves);
        fn fix(nodes: &mut [Node], re: &Regex, to: &str, seen: &mut Vec<String>) {
            for n in nodes {
                for m in re.find_iter(&n.text) {
                    if !seen.iter().any(|s| s == m.as_str()) {
                        seen.push(m.as_str().to_string());
                    }
                }
                n.text = re.replace_all(&n.text, regex::NoExpand(to)).into_owned();
                fix(&mut n.children, re, to, seen);
            }
        }
        fix(&mut revised.body, &re, &to, &mut seen);
    }
    if revised.body == doc.body {
        return Vec::new();
    }
    let current = Doc {
        title: title.into(),
        body: doc.body.clone(),
        ..Default::default()
    };
    let mut p = Project::new(
        WorkKind::Partial,
        kind.clone(),
        title.into(),
        current,
        revised,
        0,
    );
    // 이름 전체를 낫표째 인용한다(한 곳뿐이어도 같은 꼴). 이름에 붙은 조 번호도 바뀌면 그 구절을 먼저 한 덩이로.
    p.choices.bulk = joined
        .into_iter()
        .chain(seen.into_iter().map(|from| BulkTerm {
            from,
            to: to.clone(),
        }))
        .collect();
    let a = generate(&p, &Settings::default());
    std::iter::once(a.lead)
        .chain(a.sentences.iter().map(|s| s.text()))
        .collect()
}

/// 부칙 「다른 조례의 개정」 조에 줄들을 더한다(없으면 그 조를 만든다). 같은 조례 줄이 이미 있으면 바꿔 넣는다.
pub fn add_to_addendum(p: &Project, lines: &[String]) -> Project {
    let mut out = p.clone();
    let Some(lead) = lines.first() else {
        return out;
    };
    let items = &mut out.addendum.items;
    let at = match items.iter().position(|i| i.kind == ItemKind::AmendOther) {
        Some(i) => i,
        None => {
            let (title, _) = crate::addenda::template(ItemKind::AmendOther, &p.meta.law_kind);
            items.push(Item {
                id: out.next_id,
                kind: ItemKind::AmendOther,
                title,
                body: String::new(),
            });
            out.next_id += 1;
            items.len() - 1
        }
    };
    let it = &mut items[at];
    // 같은 조례 묶음(그 「… 개정한다.」 줄부터 다음 「… 개정한다.」 줄 전까지)은 빼고 새로 넣는다.
    let mut kept: Vec<&str> = Vec::new();
    let mut skipping = false;
    for l in it.body.lines().filter(|l| !l.trim().is_empty()) {
        if is_lead(l) {
            skipping = l == lead;
        }
        if !skipping {
            kept.push(l);
        }
    }
    it.body = kept
        .into_iter()
        .map(String::from)
        .chain(lines.iter().cloned())
        .collect::<Vec<_>>()
        .join("\n");
    out
}

/// 「○○ 조례 일부를 다음과 같이 개정한다.」 줄.
pub fn is_lead(line: &str) -> bool {
    line.trim_end().ends_with("일부를 다음과 같이 개정한다.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::text::parse_lines;

    fn doc(src: &str) -> Doc {
        let mut next = 1;
        Doc {
            title: "○○군 경로당 지원 조례".into(),
            body: parse_lines(src.lines(), &mut next),
            ..Default::default()
        }
    }

    #[test]
    fn rename_sentences_quote_whole_name() {
        let d = doc(
            "제1조(목적) 이 조례는 「○○군 노인복지 조례」에 따른 경로당 지원을 정한다.\n제2조(지원) ① 군수는 「○○군노인복지 조례」 제3조에 따라 지원한다.\n② 지원 기준은 따로 정한다.",
        );
        let kind = LawKind::Local("조례".into());
        let none = HashMap::new();
        let lines = amend_lines(
            &d,
            "○○군 경로당 지원 조례",
            &kind,
            "○○군 노인복지 조례",
            "○○군 노인복지 기본 조례",
            &none,
        );
        assert_eq!(
            lines[0],
            "○○군 경로당 지원 조례 일부를 다음과 같이 개정한다."
        );
        assert_eq!(
            lines[1], "제1조 중 “「○○군 노인복지 조례」”를 “「○○군 노인복지 기본 조례」”로 한다.",
            "{lines:?}"
        );
        assert_eq!(
            lines[2],
            "제2조제1항 중 “「○○군노인복지 조례」”를 “「○○군 노인복지 기본 조례」”로 한다.",
            "{lines:?}"
        );
        assert!(amend_lines(&d, "x", &kind, "없는 조례", "새 조례", &none).is_empty());
    }

    /// 가리킨 조 번호가 바뀌면 그 번호를 고친다[기준 p.721 ⑴]. 이름도 바뀌면 둘 다.
    #[test]
    fn ordinance_addendum_amends_only_ordinances() {
        let ord = LawKind::Local("조례".into());
        assert!(same_form(&ord, "봉화군 군계획 조례"));
        assert!(!same_form(&ord, "봉화군 공유재산 관리 조례 시행규칙"));
        assert!(!same_form(&ord, "봉화군 공무원 복무 규정"));
        assert!(same_form(
            &LawKind::Local("규칙".into()),
            "봉화군 공유재산 관리 조례 시행규칙"
        ));
    }

    #[test]
    fn renumbered_article_sentences() {
        let d = doc(
            "제1조(목적) 이 조례는 「○○군 노인복지 조례」 제5조에 따른 경로당 지원을 정한다.\n제2조(지원) 군수는 「○○군 노인복지 조례」 제7조에 따라 지원한다.",
        );
        let kind = LawKind::Local("조례".into());
        let moves = HashMap::from([(Num::new(5, 0), Num::new(6, 0))]);
        let lines = amend_lines(
            &d,
            "○○군 경로당 지원 조례",
            &kind,
            "○○군 노인복지 조례",
            "○○군 노인복지 조례",
            &moves,
        );
        assert_eq!(
            lines[1..],
            ["제1조 중 “제5조”를 “제6조”로 한다."],
            "{lines:?}"
        );
        let both = amend_lines(
            &d,
            "○○군 경로당 지원 조례",
            &kind,
            "○○군 노인복지 조례",
            "○○군 노인복지 기본 조례",
            &moves,
        );
        // 한 조가 두 문장에 나뉘지 않게 조마다 한 문장.
        assert_eq!(
            both[1..],
            [
                "제1조 중 “「○○군 노인복지 조례」 제5조”를 “「○○군 노인복지 기본 조례」 제6조”로 한다.",
                "제2조 중 “「○○군 노인복지 조례」”를 “「○○군 노인복지 기본 조례」”로 한다."
            ],
            "{both:?}"
        );
        let range = doc(
            "제1조(목적) 이 조례는 「○○군 노인복지 조례」 제5조부터 제7조까지에 따른 지원을 정한다.",
        );
        let moves3 = HashMap::from([
            (Num::new(5, 0), Num::new(6, 0)),
            (Num::new(7, 0), Num::new(8, 0)),
        ]);
        let r = amend_lines(
            &range,
            "x",
            &kind,
            "○○군 노인복지 조례",
            "○○군 노인복지 기본 조례",
            &moves3,
        );
        assert_eq!(
            r[1..],
            [
                "제1조 중 “「○○군 노인복지 조례」 제5조부터 제7조”를 “「○○군 노인복지 기본 조례」 제6조부터 제8조”로 한다."
            ],
            "{r:?}"
        );
        assert!(
            amend_lines(
                &d,
                "x",
                &kind,
                "○○군 노인복지 조례",
                "○○군 노인복지 조례",
                &HashMap::new()
            )
            .is_empty()
        );
    }

    fn rename_project() -> Project {
        Project::new(
            WorkKind::Partial,
            LawKind::Local("조례".into()),
            "시험 조례".into(),
            doc("제1조(목적) 시험한다."),
            doc("제1조(목적) 시험한다."),
            100,
        )
    }

    #[test]
    fn several_other_laws_become_numbered_paragraphs() {
        let mut p = rename_project();
        p.meta.law_kind = LawKind::Local("조례".into());
        let a = add_to_addendum(
            &p,
            &[
                "가 조례 일부를 다음과 같이 개정한다.".into(),
                "제2조 중 “「옛」”을 “「새」”로 한다.".into(),
            ],
        );
        let a = add_to_addendum(
            &a,
            &[
                "나 조례 일부를 다음과 같이 개정한다.".into(),
                "제5조 중 “「옛」”을 “「새」”로 한다.".into(),
            ],
        );
        // 같은 조례를 다시 넣으면 바꿔 넣는다.
        let a = add_to_addendum(
            &a,
            &[
                "가 조례 일부를 다음과 같이 개정한다.".into(),
                "제3조 중 “「옛」”을 “「새」”로 한다.".into(),
            ],
        );
        let lines = crate::addenda::generate(&a, &Settings::default(), "20260101").lines;
        assert_eq!(
            lines[1..],
            [
                "제2조(다른 조례의 개정) ① 나 조례 일부를 다음과 같이 개정한다.",
                "제5조 중 “「옛」”을 “「새」”로 한다.",
                "② 가 조례 일부를 다음과 같이 개정한다.",
                "제3조 중 “「옛」”을 “「새」”로 한다.",
            ]
        );
    }
}
