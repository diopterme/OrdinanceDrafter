//! 띄어쓰기ㆍ괄호 짝: 가리키는 말의 띄어쓰기와, 한 칸 안에서 짝이 안 맞는 괄호ㆍ낫표ㆍ따옴표.
//!
//! - 조ㆍ항ㆍ호ㆍ목은 붙여 쓴다(「제3조제1항제2호가목」). [기준 p.746]
//! - 「별표 2」는 띄우고 「별지 제1호서식」은 붙인다. [기준 p.740, 773]
//! - 「 」로 묶은 법령 이름 뒤 조는 한 칸 띄운다(「「주차장법」 제3조」). [원본 F-193 3-3 인용 표현 ②]
//! - 빈칸 두 칸 이상. [원본 F-193 3-3]

use std::sync::LazyLock;

use regex::Regex;

use super::basis::{ANNEX_NAME, Basis, FORM_NAME, JOINED_UNITS, OTHER_LAW};
use super::{Finding, Fix, edited};
use crate::model::Project;

struct Rule {
    re: Regex,
    /// 걸린 글자로 알릴 말을 만든다.
    say: fn(&str) -> String,
    /// 걸린 글자를 바르게 고친 것.
    fix: fn(&str) -> String,
    basis: Option<&'static Basis>,
}

fn form_name(m: &str) -> String {
    format!(
        "별지 {}서식",
        squash(&m["별지".len()..]).trim_end_matches("서식")
    )
}

/// 「다  분」 → 「다 분」.
fn one_space(m: &str) -> String {
    let (a, b) = (
        m.chars().next().unwrap_or(' '),
        m.chars().last().unwrap_or(' '),
    );
    format!("{a} {b}")
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect()
}

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let r = |p: &str| Regex::new(p).expect("검사식");
    vec![
        Rule {
            re: r(r"별표\d+(?:의\d+)?"),
            say: |m| {
                format!(
                    "「{m}」: 별표와 번호 사이는 띄웁니다(「별표 {}」)",
                    &m["별표".len()..]
                )
            },
            fix: |m| format!("별표 {}", &m["별표".len()..]),
            basis: Some(&ANNEX_NAME),
        },
        Rule {
            re: r(r"별지\s*제\d+호(?:의\d+)?\s+서식|별지제\d+호(?:의\d+)?서식"),
            say: |m| format!("「{m}」: 「{}」처럼 씁니다", form_name(m)),
            fix: form_name,
            basis: Some(&FORM_NAME),
        },
        Rule {
            re: r(r"「[^「」]{1,60}」제\d+조"),
            say: |m| {
                format!(
                    "{m}: 법령 이름 뒤에는 한 칸 띄웁니다({})",
                    m.replacen('」', "」 ", 1)
                )
            },
            fix: |m| m.replacen('」', "」 ", 1),
            basis: Some(&OTHER_LAW),
        },
        Rule {
            re: r(r"\S {2,}\S"),
            say: |_| "빈칸이 두 칸 이상 이어집니다".into(),
            fix: one_space,
            basis: None,
        },
    ]
});

/// 여는 것ㆍ닫는 것 짝.
const PAIRS: [(char, char); 9] = [
    ('(', ')'),
    ('（', '）'),
    ('「', '」'),
    ('『', '』'),
    ('“', '”'),
    ('‘', '’'),
    ('[', ']'),
    ('〈', '〉'),
    ('〔', '〕'),
];

/// 한 칸 안에서 짝이 안 맞는 괄호. 곧은 따옴표(")는 여닫이가 같은 글자라 개수가 홀수인지만 본다.
fn brackets(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut open: Vec<char> = Vec::new();
    let mut prev = ' ';
    for c in text.chars() {
        // 글 안에 붙은 번호(「…한다)1) 토지의」의 「1)」, 「가)」)는 닫는 괄호가 아니다.
        let label = c == ')'
            && (prev.is_ascii_digit() || ('가'..='하').contains(&prev))
            && !open.contains(&'(');
        prev = c;
        if label {
            continue;
        }
        if let Some(&(o, _)) = PAIRS.iter().find(|p| p.0 == c) {
            open.push(o);
        } else if let Some(&(o, cl)) = PAIRS.iter().find(|p| p.1 == c) {
            match open.iter().rposition(|&x| x == o) {
                Some(i) => {
                    open.truncate(i);
                }
                None => out.push(format!("닫는 {cl} 의 짝인 여는 {o} 가 앞에 없습니다")),
            }
        }
    }
    for o in open {
        let cl = PAIRS.iter().find(|p| p.0 == o).map_or(' ', |p| p.1);
        out.push(format!("여는 {o} 의 짝인 닫는 {cl} 가 없습니다"));
    }
    if text.matches('"').count() % 2 == 1 {
        out.push("곧은 따옴표(\")의 짝이 맞지 않습니다".into());
    }
    out
}

/// 「제3조 제1항」처럼 사이를 띄운 가리킴. 「제3호 다목적」의 「다목」은 목이 아니다.
static CHAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"제\d+(?:조|항|호)(?:의\d+)?(?:\s*(?:제\d+(?:항|호)(?:의\d+)?|[가-하]목))*")
        .expect("검사식")
});

fn spaced_chains(text: &str) -> Vec<(String, Fix)> {
    let mut out = Vec::new();
    for m in CHAIN.find_iter(text) {
        let mut s = m.as_str();
        if s.ends_with('목')
            && text[m.end()..]
                .chars()
                .next()
                .is_some_and(|c| ('가'..='힣').contains(&c))
        {
            s = s[..s.rfind(char::is_whitespace).unwrap_or(0)].trim_end();
        }
        if s.contains(char::is_whitespace) {
            let fix = Fix {
                start: m.start(),
                found: s.to_string(),
                to: squash(s),
            };
            out.push((
                format!("「{s}」: 조ㆍ항ㆍ호ㆍ목은 붙여 씁니다(「{}」)", squash(s)),
                fix,
            ));
        }
    }
    out
}

/// 알릴 말, 근거, 고칠 말(괄호 짝은 사람이 고친다).
fn hits(text: &str) -> Vec<(String, Option<&'static Basis>, Option<Fix>)> {
    let mut out: Vec<(String, Option<&'static Basis>, Option<Fix>)> = spaced_chains(text)
        .into_iter()
        .map(|(t, f)| (t, Some(&JOINED_UNITS), Some(f)))
        .collect();
    out.extend(RULES.iter().flat_map(|r| {
        r.re.find_iter(text).map(|m| {
            (
                (r.say)(m.as_str()),
                r.basis,
                Some(Fix {
                    start: m.start(),
                    found: m.as_str().to_string(),
                    to: (r.fix)(m.as_str()),
                }),
            )
        })
    }));
    out.extend(brackets(text).into_iter().map(|t| (t, None, None)));
    out
}

fn scan(text: &str) -> Vec<String> {
    hits(text).into_iter().map(|(t, ..)| t).collect()
}

/// 고친 칸만. 현행 글에도 있던 것은 알리지 않는다.
pub fn check(p: &Project) -> Vec<Finding> {
    let mut out = Vec::new();
    for (n, old) in edited(p) {
        let had = old.map(scan).unwrap_or_default();
        for (text, basis, fix) in hits(&n.text) {
            if !had.contains(&text) {
                out.push(Finding {
                    id: n.id,
                    text,
                    basis,
                    fix,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::scan;

    #[test]
    fn references_are_written_together() {
        assert_eq!(
            scan("제3조 제1항에 따른"),
            vec!["「제3조 제1항」: 조ㆍ항ㆍ호ㆍ목은 붙여 씁니다(「제3조제1항」)"]
        );
        assert_eq!(
            scan("제2조제1항 제3호 가목"),
            vec![
                "「제2조제1항 제3호 가목」: 조ㆍ항ㆍ호ㆍ목은 붙여 씁니다(「제2조제1항제3호가목」)"
            ]
        );
        assert!(scan("제3조제1항 및 제5조 제2항제1호").len() == 1);
        assert!(
            scan("제5조제1항 본문, 같은 조 제2항").is_empty(),
            "본문ㆍ같은 조는 띄운다"
        );
        assert!(scan("제3호 다목적 시설").is_empty());
    }

    #[test]
    fn annex_and_form_names() {
        assert_eq!(
            scan("별표1에 따른"),
            vec!["「별표1」: 별표와 번호 사이는 띄웁니다(「별표 1」)"]
        );
        assert_eq!(
            scan("별지 제1호 서식"),
            vec!["「별지 제1호 서식」: 「별지 제1호서식」처럼 씁니다"]
        );
        assert!(scan("별표 2의2 및 별지 제3호의2서식").is_empty());
    }

    #[test]
    fn law_name_then_article() {
        assert_eq!(
            scan("「주차장법」제12조에 따라"),
            vec!["「주차장법」제12조: 법령 이름 뒤에는 한 칸 띄웁니다(「주차장법」 제12조)"]
        );
    }

    #[test]
    fn bracket_pairs() {
        assert_eq!(
            scan("○○운영위원회(이하 “위원회”라 한다를 둔다."),
            vec!["여는 ( 의 짝인 닫는 ) 가 없습니다"]
        );
        assert_eq!(
            scan("위원회)를 둔다"),
            vec!["닫는 ) 의 짝인 여는 ( 가 앞에 없습니다"]
        );
        assert!(scan("「주차장법 시행령」(이하 “영”이라 한다) 제12조(주차요금（「주차장법」 제9조 관련）)").is_empty());
        assert_eq!(
            scan("이하 \"위원회라 한다"),
            vec!["곧은 따옴표(\")의 짝이 맞지 않습니다"]
        );
        assert!(scan("재설치(보수를 포함한다)1) 토지의 형질변경 가) 터파기").is_empty());
        assert!(scan("건폐율×〔1+면적(부지)〕").is_empty());
    }

    /// 기준 책 근거는 찾은 규칙에만 붙는다.
    #[test]
    fn basis_attached() {
        use super::super::basis::*;
        let b = |t: &str| {
            super::hits(t)
                .into_iter()
                .map(|(_, b, _)| b.map(|x| x.page))
                .collect::<Vec<_>>()
        };
        assert_eq!(b("제3조 제1항"), vec![Some(JOINED_UNITS.page)]);
        assert_eq!(b("별표1"), vec![Some(740)]);
        assert_eq!(b("별지 제1호 서식"), vec![Some(773)]);
        assert_eq!(b("「주차장법」제12조"), vec![Some(737)]);
        assert_eq!(b("군수는  지원(한다"), vec![None, None]);
        assert!(
            JOINED_UNITS
                .line()
                .starts_with("법령 입안ㆍ심사 기준(2026) 746쪽: 개정 부분을")
        );
    }

    #[test]
    fn double_space() {
        assert_eq!(
            scan("군수는  지원한다"),
            vec!["빈칸이 두 칸 이상 이어집니다"]
        );
    }

    #[test]
    fn fixes() {
        let f = |t: &str| {
            super::hits(t)
                .into_iter()
                .map(|(.., f)| f.map(|f| (t[f.start..].starts_with(&f.found), f.found, f.to)))
                .collect::<Vec<_>>()
        };
        let ok = |found: &str, to: &str| Some((true, found.to_string(), to.to_string()));
        assert_eq!(
            f("따라 제3조 제1항에"),
            vec![ok("제3조 제1항", "제3조제1항")]
        );
        assert_eq!(f("별표1에"), vec![ok("별표1", "별표 1")]);
        assert_eq!(
            f("별지 제1호 서식"),
            vec![ok("별지 제1호 서식", "별지 제1호서식")]
        );
        assert_eq!(
            f("「주차장법」제12조"),
            vec![ok("「주차장법」제12조", "「주차장법」 제12조")]
        );
        assert_eq!(f("군수는  지원"), vec![ok("는  지", "는 지")]);
        assert_eq!(f("위원회)를"), vec![None]);
    }
}
