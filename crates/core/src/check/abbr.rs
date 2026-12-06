//! 줄임말ㆍ한자 함께 적기: 「(이하 “위원회”라 한다)」로 줄여 부르는 말을 잘못 정한 곳과,
//! 「시효(時效)」처럼 한자를 함께 적는 것을 되풀이한 곳. [원본 F-193 3-4 「단축용어」]
//!
//! - (목적) 조에서는 줄여 부르는 말을 정하지 않는다.
//! - 같은 줄임말을 두 번 정하지 않는다(「이하 이 장에서」처럼 범위를 좁힌 것은 뺀다).
//! - 장ㆍ절 제목에서 줄임말을 정하지 않는다.
//! - 한자는 처음 한 번만 함께 적는다.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use super::basis::{ABBR_FIRST, ABBR_HEADING, ABBR_PURPOSE, Basis, HANJA_ONCE};
use super::{Finding, edited};
use crate::amend::josa::eun;
use crate::label::label;
use crate::model::{Doc, Kind, NodeId, Num, Project, walk};
use crate::numbering::revised_numbers;

static DEF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\(이하\s*(이\s*(?:조|항|호|장|절|관|편)에서(?:는|만)?\s*)?["“]([^"”]+)["”]\s*(?:이)?라\s*한다\)"#).unwrap()
});
static HANJA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([가-힣]+)\(([\u{4E00}-\u{9FFF}]+)\)").unwrap());

/// 문제 하나: 같은 문제인지 견줄 열쇠와 알릴 말.
struct Problem {
    id: NodeId,
    key: String,
    text: String,
    basis: &'static Basis,
}

fn problems(doc: &Doc, nums: &HashMap<NodeId, Num>) -> Vec<Problem> {
    let mut out = Vec::new();
    let mut defined: HashMap<String, String> = HashMap::new();
    let mut hanja: HashMap<String, String> = HashMap::new();
    let mut jo_of: HashMap<NodeId, (String, bool)> = HashMap::new();
    walk(&doc.body, &mut |n, parent| {
        if n.kind == Kind::Jo {
            let name = nums
                .get(&n.id)
                .map(|x| label(&Kind::Jo, *x))
                .unwrap_or_default();
            jo_of.insert(
                n.id,
                (name, n.title.as_deref().map(str::trim) == Some("목적")),
            );
        } else if let Some(j) = parent.and_then(|x| jo_of.get(&x.id).cloned()) {
            jo_of.insert(n.id, j);
        }
        if n.deleted {
            return;
        }
        let (at, purpose) = jo_of.get(&n.id).cloned().unwrap_or_default();
        let heading = n.kind.is_place();
        let text = if heading {
            n.title.as_deref().unwrap_or(&n.text)
        } else {
            n.text.as_str()
        };
        for c in DEF.captures_iter(text) {
            let word = c[2].to_string();
            if purpose {
                out.push(Problem {
                    id: n.id,
                    key: format!("목적:{word}"),
                    text: "(목적) 조 안에서는 줄여 부르는 말을 정하지 않습니다".into(),
                    basis: &ABBR_PURPOSE,
                });
            }
            if heading {
                out.push(Problem {
                    id: n.id,
                    key: format!("제목:{word}"),
                    text: format!("장ㆍ절 제목에서는 줄여 부르는 말(「{word}」)을 정하지 않습니다"),
                    basis: &ABBR_HEADING,
                });
            }
            if c.get(1).is_some() {
                continue;
            }
            match defined.get(&word) {
                Some(first) => {
                    let e = eun(&word).unwrap_or("은");
                    out.push(Problem {
                        id: n.id,
                        key: format!("두번:{word}"),
                        text: format!("「{word}」{e} {first}에서 이미 정한 줄임말입니다"),
                        basis: &ABBR_FIRST,
                    });
                }
                None => {
                    defined.insert(word, at.clone());
                }
            }
        }
        if n.kind == Kind::Jo || heading {
            return;
        }
        for c in HANJA.captures_iter(text) {
            let (ko, han) = (c[1].chars().count(), c[2].chars().count());
            if ko != han || ko < 2 {
                continue;
            }
            let both = c[0].to_string();
            match hanja.get(&both) {
                Some(first) => {
                    let e = eun(&c[1]).unwrap_or("은");
                    out.push(Problem { id: n.id, key: format!("한자:{both}"), text: format!("「{both}」{e} {first}에서 이미 한자를 함께 적었습니다. 한자는 처음 한 번만 적습니다"), basis: &HANJA_ONCE });
                }
                None => {
                    hanja.insert(both, at.clone());
                }
            }
        }
    });
    out
}

/// 고친 칸에서 새로 생긴 것만. 현행에도 있던 같은 문제는 알리지 않는다.
pub fn check(p: &Project) -> Vec<Finding> {
    let cur_nums: HashMap<NodeId, Num> = {
        let mut m = HashMap::new();
        walk(&p.current.body, &mut |n, _| {
            if let Some(x) = n.number {
                m.insert(n.id, x);
            }
        });
        m
    };
    let had: HashSet<String> = problems(&p.current, &cur_nums)
        .into_iter()
        .map(|x| x.key)
        .collect();
    let mine: HashSet<NodeId> = edited(p).into_iter().map(|(n, _)| n.id).collect();
    let nums = revised_numbers(&p.current, &p.revised, p.meta.work_kind);
    let mut seen = HashSet::new();
    problems(&p.revised, &nums)
        .into_iter()
        .filter(|x| {
            mine.contains(&x.id) && !had.contains(&x.key) && seen.insert((x.id, x.key.clone()))
        })
        .map(|x| Finding {
            id: x.id,
            text: x.text,
            basis: Some(x.basis),
            fix: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::text::parse_lines;
    use crate::model::*;

    fn enacted(text: &str) -> Vec<String> {
        let mut next = 1;
        let body = parse_lines(text.lines(), &mut next);
        let doc = Doc {
            title: "시험 조례".into(),
            body,
            ..Default::default()
        };
        let p = Project::new(
            WorkKind::Enactment,
            LawKind::Local("조례".into()),
            doc.title.clone(),
            Doc::default(),
            doc,
            next,
        );
        check(&p).into_iter().map(|f| f.text).collect()
    }

    #[test]
    fn review_page_examples() {
        assert_eq!(
            enacted(
                "제1조(목적) 이 조례는 노인 교통비 지원(이하 \"지원\"이라 한다)에 필요한 사항을 정한다."
            ),
            vec!["(목적) 조 안에서는 줄여 부르는 말을 정하지 않습니다"]
        );
        assert_eq!(
            enacted(
                "제1조(목적) 목적.\n제3조(설치) ○○운영위원회(이하 \"위원회\"라 한다)를 둔다.\n제7조(심의) △△심의위원회(이하 “위원회”라 한다)를 둔다."
            ),
            vec!["「위원회」는 제2조에서 이미 정한 줄임말입니다"]
        );
        assert_eq!(
            enacted(
                "제1조(목적) 목적.\n제2조(정의) 시효(時效)가 지난 것.\n제3조(소멸) 시효(時效)가 지난 것."
            ),
            vec![
                "「시효(時效)」는 제2조에서 이미 한자를 함께 적었습니다. 한자는 처음 한 번만 적습니다"
            ]
        );
    }

    #[test]
    fn narrowed_definitions_may_repeat() {
        assert!(enacted("제1조(목적) 목적.\n제2조(가) 가위원회(이하 이 조에서 \"위원회\"라 한다).\n제3조(나) 나위원회(이하 이 조에서 \"위원회\"라 한다).").is_empty());
        assert!(enacted("제1조(목적) 목적.\n제2조(가) 계고(戒告) 및 시(時)를 정한다.\n제3조(나) 시(時)를 정한다.").is_empty(), "한 글자 짝은 보지 않는다");
    }
}
