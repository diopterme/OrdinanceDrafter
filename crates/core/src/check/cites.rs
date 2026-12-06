//! 다른 법령 인용 찾기: 조례 글에서 「○○법」 제10조처럼 다른 법령의 조를 가리킨 곳.
//! 그 조가 지금도 있는지는 국가법령정보센터에서 받아 본다(`import::statute`, 인터넷 필요).
//!
//! 법령 이름은 「 」로 적은 것, 조례 안에서 정한 줄임말(「「주차장법」(이하 “법”이라 한다)」의 「법」),
//! 「같은 법」(바로 앞에 적은 법령)으로 안다. 「제3조 및 제5조」처럼 이어 적은 조는 앞 조와 같은 법령이다.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::import::statute::Statute;
use crate::model::{Node, NodeId, Num, Project, walk};

static ABBR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"「([^」]+)」\s*\(이하\s*["“]([^"”]+)["”]\s*(?:이)?라\s*한다\)"#).unwrap()
});
static JO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"제(\d+)조(?:의(\d+))?").unwrap());
static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"「([^」]+)」").unwrap());
use super::JOINERS;

#[derive(Clone, Debug, PartialEq)]
pub struct Cite {
    pub id: NodeId,
    pub law: String,
    pub jo: Num,
    /// 글에 적힌 대로(「「주차장법」 제12조」, 「법 제12조」).
    pub raw: String,
}

/// 조례 전체에서 정한 줄임말 → 법령 이름.
fn abbreviations(p: &Project) -> HashMap<String, String> {
    let mut out = HashMap::new();
    walk(&p.revised.body, &mut |n, _| {
        for c in ABBR.captures_iter(&n.text) {
            out.insert(c[2].to_string(), c[1].to_string());
        }
    });
    out
}

fn cites_in(n: &Node, abbr: &HashMap<String, String>) -> Vec<Cite> {
    let text = &n.text;
    let mut out = Vec::new();
    // 이 글에서 마지막으로 적은 법령(「같은 법」이 가리킨다).
    let mut recent: Option<String> = None;
    let (mut last_end, mut last_law): (usize, Option<String>) = (0, None);
    for m in JO.captures_iter(text) {
        let whole = m.get(0).expect("전체");
        let before = text[..whole.start()].trim_end();
        if let Some(c) = NAME.captures_iter(&text[last_end..whole.start()]).last() {
            recent = Some(c[1].to_string());
        }
        let word = before.rsplit([' ', '(', ',']).next().unwrap_or("");
        // 「「법」 제3조」, 「「법」(이하 “법”이라 한다) 제3조」, 「같은 법 제3조」: 바로 앞에 적은 법령.
        let law =
            if before.ends_with('」') || before.ends_with("한다)") || before.ends_with("같은 법")
            {
                recent.clone()
            } else if let Some(base) = before
                .strip_suffix(" 시행령")
                .or_else(|| before.strip_suffix(" 시행규칙"))
            {
                let kind = &before[base.len() + 1..];
                let base_word = base.rsplit([' ', '(', ',']).next().unwrap_or("");
                let base_law = if base_word == "같은 법" || base.ends_with("같은 법") {
                    recent.clone()
                } else {
                    abbr.get(base_word).cloned()
                };
                base_law.map(|b| format!("{b} {kind}"))
            } else if let Some(l) = abbr.get(word) {
                Some(l.clone())
            } else if last_end > 0 && JOINERS.contains(&text[last_end..whole.start()].trim()) {
                last_law.clone()
            } else {
                None
            };
        last_end = whole.end();
        last_law = law.clone();
        let Some(law) = law else { continue };
        // 「법 시행령 제3조와 같은 법 제5조」의 「같은 법」은 바로 앞 법령의 법률이다.
        recent = Some(
            law.strip_suffix(" 시행령")
                .or_else(|| law.strip_suffix(" 시행규칙"))
                .unwrap_or(&law)
                .to_string(),
        );
        let num = crate::import::text::num(m.get(1), m.get(2));
        out.push(Cite {
            id: n.id,
            law,
            jo: num,
            raw: whole.as_str().to_string(),
        });
    }
    out
}

/// 개정안 본문의 다른 법령 인용 모두(지운 칸 빼고).
pub fn cites(p: &Project) -> Vec<Cite> {
    let abbr = abbreviations(p);
    let mut out = Vec::new();
    walk(&p.revised.body, &mut |n, _| {
        if !n.deleted {
            out.extend(cites_in(n, &abbr));
        }
    });
    out
}

/// 「 」 안 글이 법령ㆍ자치법규 이름으로 끝나는 꼴.
const NAME_ENDS: [&str; 5] = ["법", "법률", "령", "규칙", "조례"];

/// 개정안 본문(지운 칸 빼고)에 「 」로 적은 법령ㆍ자치법규 이름 모두: (칸, 적힌 대로). 조를 가리키지 않아도 모은다.
pub fn named(p: &Project) -> Vec<(NodeId, String)> {
    let mut out = Vec::new();
    walk(&p.revised.body, &mut |n, _| {
        if n.deleted {
            return;
        }
        for c in NAME.captures_iter(&n.text) {
            let name = &c[1];
            if NAME_ENDS.iter().any(|e| name.trim_end().ends_with(e)) {
                out.push((n.id, name.to_string()));
            }
        }
    });
    out
}

/// 법령 이름 견주기: 빈칸을 빼고 가운뎃점 꼴을 하나로.
pub fn name_key(x: &str) -> String {
    x.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if is_dot(c) { 'ㆍ' } else { c })
        .collect()
}

/// 법령 이름에 쓰는 가운뎃점(ㆍ)으로 바꾼 이름. 다른 점(·)을 찍으면 국가법령정보에서 찾지 못한다.
pub fn law_dots(x: &str) -> String {
    x.chars()
        .map(|c| if is_dot(c) { 'ㆍ' } else { c })
        .collect()
}

fn is_dot(c: char) -> bool {
    matches!(c, '·' | 'ㆍ' | '∙' | '‧' | '・' | '•')
}

/// 이름만 견준 결과(조는 보지 않는다). 맞으면 None. 고칠 말은 법령 이름(`s.name`) 그대로다.
/// 가운뎃점은 「·」와 「ㆍ」가 눈으로 같아 보이므로 무엇이 다른지 말로 알린다.
pub fn name_verdict(
    law: &str,
    s: &Statute,
) -> Option<(String, Option<&'static super::basis::Basis>)> {
    if name_key(&s.name) != name_key(law) {
        let euro = crate::amend::josa::euro(&s.name).unwrap_or("으로");
        return Some((
            format!("「{law}」의 이름이 「{}」{euro} 바뀌었습니다", s.name),
            Some(&super::basis::RENAMED_LAW),
        ));
    }
    if s.name == law {
        return None;
    }
    // 법령 이름에 쓰는 가운뎃점(ㆍ)으로 바꿔 같으면 점만, 빈칸을 빼고 점 꼴이 같으면 띄어쓰기만 다르다.
    let squash = |x: &str| x.split_whitespace().collect::<String>();
    let what = if law_dots(law) == s.name {
        "가운뎃점이 법령 이름과 다른 글자입니다"
    } else if squash(law) == squash(&s.name) {
        "띄어쓰기가 법령 이름과 다릅니다"
    } else {
        "띄어쓰기와 가운뎃점이 법령 이름과 다릅니다"
    };
    Some((format!("「{law}」: {what}"), None))
}

/// 받아 온 법령과 견준 결과 한 줄. 문제가 없으면 None.
pub fn judge(c: &Cite, s: &Statute) -> Option<super::Finding> {
    // 법령 이름은 빈칸ㆍ가운뎃점까지 법령 그대로 써야 한다(사용자 2026-12-01). 그것만 다르면 같은 법령을 잘못 적은 것이다.
    let (text, basis) = name_verdict(&c.law, s).or_else(|| jo_verdict(c, s))?;
    Some(super::Finding {
        id: c.id,
        text,
        basis,
        fix: None,
    })
}

/// 가리킨 조가 그 법령에 지금 있나(이름은 보지 않는다). 있으면 None.
pub fn jo_verdict(c: &Cite, s: &Statute) -> Option<(String, Option<&'static super::basis::Basis>)> {
    let jo = crate::label::label(&crate::model::Kind::Jo, c.jo);
    let law = &c.law;
    match s.articles.get(&c.jo) {
        None => Some((format!("「{law}」 {jo}는 지금 그 법령에 없습니다"), None)),
        Some(a) if a.deleted => Some((format!("「{law}」 {jo}는 지금 삭제된 조입니다"), None)),
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::text::parse_lines;
    use crate::model::*;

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

    fn found(text: &str) -> Vec<(String, String)> {
        cites(&project(text))
            .into_iter()
            .map(|c| (c.law, crate::label::label(&Kind::Jo, c.jo)))
            .collect()
    }

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.into(), b.into())
    }

    #[test]
    fn finds_other_law_articles() {
        assert_eq!(
            found(
                "제1조(목적) 이 조례는 「주차장법」 제12조 및 제14조에 따라 필요한 사항을 정한다."
            ),
            vec![pair("주차장법", "제12조"), pair("주차장법", "제14조")]
        );
        assert_eq!(
            found(
                "제1조(목적) 「주차장법 시행령」(이하 “영”이라 한다) 제12조의2에 따라 정한다.\n제2조(요금) 영 제6조에 따른 요금은 제1조에 따른다."
            ),
            vec![
                pair("주차장법 시행령", "제12조의2"),
                pair("주차장법 시행령", "제6조")
            ]
        );
        assert_eq!(
            found(
                "제1조(목적) 「주차장법」(이하 “법”이라 한다) 제2조에 따른다.\n제2조(지원) 법 시행령 제3조와 같은 법 제5조, 이 조례 제1조"
            ),
            vec![
                pair("주차장법", "제2조"),
                pair("주차장법 시행령", "제3조"),
                pair("주차장법", "제5조")
            ]
        );
    }

    #[test]
    fn collects_names_without_articles() {
        let p = project(
            "제1조(목적) 이 조례는 「노인 복지법」에 따라 「장애인·노인·임산부 등의 편의증진 보장에 관한 법률」과 「봉화군 주차장 조례」를 따른다. 「경로당」은 이름이 아니다.",
        );
        let names: Vec<String> = named(&p).into_iter().map(|(_, n)| n).collect();
        assert_eq!(
            names,
            vec![
                "노인 복지법",
                "장애인·노인·임산부 등의 편의증진 보장에 관한 법률",
                "봉화군 주차장 조례"
            ]
        );
        assert_eq!(law_dots("장애인·노인"), "장애인ㆍ노인");
    }

    #[test]
    fn judges_against_fetched_law() {
        let s =
            crate::import::statute::read(include_str!("../import/testdata/law_parking_act.html"))
                .unwrap();
        let c = |n: u32, law: &str| Cite {
            id: 1,
            law: law.into(),
            jo: Num::new(n, 0),
            raw: String::new(),
        };
        assert_eq!(judge(&c(12, "주차장법"), &s), None);
        assert_eq!(
            judge(&c(16, "주차장법"), &s).map(|f| f.text).as_deref(),
            Some("「주차장법」 제16조는 지금 삭제된 조입니다")
        );
        assert_eq!(
            judge(&c(99, "주차장법"), &s).map(|f| f.text).as_deref(),
            Some("「주차장법」 제99조는 지금 그 법령에 없습니다")
        );
        assert_eq!(
            judge(&c(12, "주차장 법"), &s).map(|f| f.text).as_deref(),
            Some("「주차장 법」: 띄어쓰기가 법령 이름과 다릅니다")
        );
        assert_eq!(
            judge(&c(12, "주차장법령"), &s).map(|f| f.text).as_deref(),
            Some("「주차장법령」의 이름이 「주차장법」으로 바뀌었습니다")
        );
        assert_eq!(
            jo_verdict(&c(99, "주차장 법"), &s).map(|v| v.0).as_deref(),
            Some("「주차장 법」 제99조는 지금 그 법령에 없습니다")
        );
        let dotted = Statute {
            name: "장애인ㆍ노인ㆍ임산부 등의 편의증진 보장에 관한 법률".into(),
            articles: Default::default(),
        };
        let say = |law: &str| name_verdict(law, &dotted).map(|v| v.0);
        assert_eq!(
            say("장애인·노인·임산부 등의 편의증진 보장에 관한 법률").as_deref(),
            Some(
                "「장애인·노인·임산부 등의 편의증진 보장에 관한 법률」: 가운뎃점이 법령 이름과 다른 글자입니다"
            )
        );
        assert_eq!(
            say("장애인·노인·임산부 등의 편의증진 보장에관한 법률").as_deref(),
            Some(
                "「장애인·노인·임산부 등의 편의증진 보장에관한 법률」: 띄어쓰기와 가운뎃점이 법령 이름과 다릅니다"
            )
        );
    }
}
