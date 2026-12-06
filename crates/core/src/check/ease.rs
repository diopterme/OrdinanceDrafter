//! 쉬운 말 검사: 법제처가 쉬운 말로 바꾸라고 정한 말을 찾아 바꿀 말을 보인다.
//!
//! 규칙 목록은 원본 법령안편집기의 `용어정비2.txt`(「■바꿀 말▶추천 말」 5,822개)와
//! 묶음 이름 표 `Abbreviation.txt`를 그대로 가져왔다. 글 모양은 `notes/analysis/features/F-231` 3.3~3.5절.
//!
//! 바꿀 말 기호: `^` 빈칸, `_` 빈칸 여럿, `~` 아무 낱말, `#` 숫자, `$` 숫자 한 자리,
//! `[가|나]`ㆍ`{가|나}`ㆍ`<가|나>` 고르기, `[*이름*]` 묶음(조사 목록, 「하다」 활용 목록 등).
//! 추천 말에서 `<은|는>`은 앞 글자 받침으로 고르고, `[*이름*]`ㆍ`[가|나]`는 바꿀 말에서 걸린 것과 같은 자리를 고른다.

use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};

use regex::Regex;

use super::{Finding, edited};
use crate::amend::josa::{eun, euro};
use crate::model::{NodeId, Project};

const TERMS: &str = include_str!("data/terms.txt");
const ABBREVIATIONS: &str = include_str!("data/abbreviations.txt");
/// 쓰지 않는 규칙 줄 번호와 까닭.
const OFF: &str = include_str!("data/terms_off.txt");

/// 「[*하다*]」 → 「하다|한다|하고 …」 갈래들.
static ABBR: LazyLock<HashMap<String, Vec<String>>> = LazyLock::new(|| {
    let lines: Vec<&str> = ABBREVIATIONS
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines
        .chunks(2)
        .filter_map(|c| {
            let name = c.first()?.strip_prefix("[*")?.strip_suffix("*]")?;
            let body = c.get(1)?.strip_prefix('[')?.strip_suffix(']')?;
            Some((
                name.to_string(),
                body.split('|').map(|x| x.replace('^', " ")).collect(),
            ))
        })
        .collect()
});

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Lit(String),
    /// 정규식 조각 그대로(잡지 않음).
    Raw(&'static str),
    Word,
    Any,
    Num,
    /// `[ ]`ㆍ`{ }` 고르기.
    Alt(Vec<String>),
    /// `< >` 고르기. 추천 말에서는 받침으로 고르는 조사.
    Angle(Vec<String>),
    Abbr(String),
}

/// 고르기 안 갈래 하나를 정규식으로. 갈래 안의 `~`ㆍ`#`은 잡지 않는다.
fn alt_regex(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '^' => r"\s".to_string(),
            '~' => r"\w+".to_string(),
            '#' => r"\d+".to_string(),
            c => regex::escape(&c.to_string()),
        })
        .collect()
}

fn tokens(s: &str) -> Option<Vec<Tok>> {
    let cs: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut i = 0;
    let flush = |lit: &mut String, out: &mut Vec<Tok>| {
        if !lit.is_empty() {
            out.push(Tok::Lit(std::mem::take(lit)));
        }
    };
    while i < cs.len() {
        let c = cs[i];
        let close = match c {
            '[' => Some(']'),
            '{' => Some('}'),
            '<' => Some('>'),
            _ => None,
        };
        if let Some(close) = close {
            let j = cs[i + 1..].iter().position(|&x| x == close)? + i + 1;
            let inner: String = cs[i + 1..j].iter().collect();
            flush(&mut lit, &mut out);
            if c == '[' && inner.starts_with('*') && inner.ends_with('*') && inner.len() > 2 {
                out.push(Tok::Abbr(inner.trim_matches('*').to_string()));
            } else if c == '<' {
                out.push(Tok::Angle(inner.split('|').map(String::from).collect()));
            } else {
                out.push(Tok::Alt(inner.split('|').map(String::from).collect()));
            }
            i = j + 1;
            continue;
        }
        let t = match c {
            '^' => Some(Tok::Raw(r"\s")),
            '_' => Some(Tok::Raw(r"\s+")),
            '$' => Some(Tok::Raw(r"\d")),
            '#' => Some(Tok::Num),
            '~' if cs.get(i + 1) == Some(&'~') => {
                i += 1;
                Some(Tok::Any)
            }
            '~' => Some(Tok::Word),
            _ => None,
        };
        match t {
            Some(t) => {
                flush(&mut lit, &mut out);
                out.push(t);
            }
            None => lit.push(c),
        }
        i += 1;
    }
    flush(&mut lit, &mut out);
    Some(out)
}

fn to_regex(ts: &[Tok]) -> Option<String> {
    let mut re = String::new();
    for t in ts {
        match t {
            Tok::Lit(s) => re.push_str(&regex::escape(s)),
            Tok::Raw(r) => re.push_str(r),
            Tok::Word => re.push_str(r"(\w+)"),
            Tok::Any => re.push_str("(.+?)"),
            Tok::Num => re.push_str(r"(\d+)"),
            Tok::Alt(v) | Tok::Angle(v) => re.push_str(&format!(
                "({})",
                v.iter().map(|x| alt_regex(x)).collect::<Vec<_>>().join("|")
            )),
            Tok::Abbr(name) => {
                let v = ABBR.get(name)?;
                // 맨 앞 묶음(「앞특수」 등)은 글 첫머리도 받는다.
                let start = if re.is_empty() && v.iter().any(|x| x == " ") {
                    "^|"
                } else {
                    ""
                };
                re.push_str(&format!(
                    "({start}{})",
                    v.iter()
                        .map(|x| regex::escape(x))
                        .collect::<Vec<_>>()
                        .join("|")
                ));
            }
        }
    }
    Some(re)
}

struct Rule {
    from: Vec<Tok>,
    /// 추천 말 후보들(아직 조립 전).
    to: Vec<Vec<Tok>>,
    /// 설명 글(`→` 뒤).
    help: Option<String>,
    /// 이 가운데 하나도 없으면 볼 것 없다. 비었으면 늘 본다.
    keys: Vec<String>,
    re: OnceLock<Option<Regex>>,
    line: usize,
}

fn is_syllable(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

/// 낱말 속 글자에 걸리는 규칙인가. 고정 글자로 시작하는 규칙은 낱말 첫머리에서만 걸리게 하고
/// (「주택」의 「택」, 「주차장」의 「차장」), 아무 낱말(`~`) 뒤에 한 글자만 붙는 규칙
/// (「~시」 → 「~ 시」가 「다시」ㆍ「도시」에 걸린다)은 쓰지 않는다.
fn too_loose(ts: &[Tok]) -> bool {
    let fixed: usize = ts
        .iter()
        .map(|t| {
            if let Tok::Lit(s) = t {
                s.chars().filter(|c| !c.is_whitespace()).count()
            } else {
                0
            }
        })
        .sum();
    matches!(ts.first(), Some(Tok::Word | Tok::Any)) && fixed < 2
}

/// 가장 긴 고정 글자. 없으면 고르기 갈래들(그중 하나는 꼭 글에 있다).
fn keys_of(ts: &[Tok]) -> Vec<String> {
    let lit = ts
        .iter()
        .filter_map(|t| {
            if let Tok::Lit(s) = t {
                Some(s.trim())
            } else {
                None
            }
        })
        .max_by_key(|s| s.chars().count())
        .unwrap_or("");
    if !lit.is_empty() {
        return vec![lit.to_string()];
    }
    let plain = |v: &Vec<String>| {
        v.iter()
            .all(|x| !x.trim().is_empty() && !x.contains(['~', '#', '^']))
    };
    ts.iter()
        .find_map(|t| match t {
            Tok::Alt(v) | Tok::Angle(v) if plain(v) => {
                Some(v.iter().map(|x| x.trim().to_string()).collect())
            }
            _ => None,
        })
        .unwrap_or_default()
}

/// 맨 바깥 `/`로 후보 나누기(고르기 괄호 안의 `/`는 두고).
fn split_top(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut depth) = (Vec::new(), String::new(), 0i32);
    for c in s.chars() {
        match c {
            '[' | '{' | '<' | '(' => depth += 1,
            ']' | '}' | '>' | ')' => depth -= 1,
            '/' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    out.push(cur);
    out
}

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let off: std::collections::HashSet<usize> = OFF
        .lines()
        .filter_map(|l| l.split_whitespace().next()?.parse().ok())
        .collect();
    TERMS
        .lines()
        .enumerate()
        .filter_map(|(line, l)| {
            if off.contains(&(line + 1)) {
                return None;
            }
            let (from, to) = l.strip_prefix('■')?.split_once('▶')?;
            // 「※」 뒤는 적은 사람의 메모다.
            let to = to.split('※').next().unwrap_or("");
            // 이름에 「-」가 든 묶음은 원본도 건너뛴다(F-231 3.3).
            if from.starts_with('※') || from.contains(" if ") {
                return None;
            }
            // 「→」 뒤는 설명 글, 「⇒」 뒤는 원본 도움말 파일을 찾는 열쇠라 보이지 않는다.
            let (to, help) = match (to.split_once('→'), to.split_once('⇒')) {
                (Some((a, h)), _) => (
                    a,
                    Some(h.split('⇒').next().unwrap_or("").trim().to_string())
                        .filter(|h| !h.is_empty()),
                ),
                (None, Some((a, _))) => (a, None),
                _ => (to, None),
            };
            let from = tokens(from)?;
            if too_loose(&from)
                || from
                    .iter()
                    .any(|t| matches!(t, Tok::Abbr(n) if !ABBR.contains_key(n)))
            {
                return None;
            }
            let to = split_top(to).iter().filter_map(|c| tokens(c)).collect();
            Some(Rule {
                keys: keys_of(&from),
                from,
                to,
                help,
                re: OnceLock::new(),
                line: line + 1,
            })
        })
        .collect()
});

/// 규칙마다 고정 글자를 한꺼번에 찾는 기계와, 고정 글자 번호 → 규칙 번호들.
static KEYS: LazyLock<(aho_corasick::AhoCorasick, Vec<Vec<usize>>)> = LazyLock::new(|| {
    let mut keys: Vec<&str> = Vec::new();
    let mut rules_of: Vec<Vec<usize>> = Vec::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (i, r) in RULES.iter().enumerate() {
        for key in &r.keys {
            let k = *at.entry(key.as_str()).or_insert_with(|| {
                keys.push(key.as_str());
                rules_of.push(Vec::new());
                keys.len() - 1
            });
            rules_of[k].push(i);
        }
    }
    (
        aho_corasick::AhoCorasick::new(&keys).expect("고정 글자 목록"),
        rules_of,
    )
});

/// 받침으로 조사 고르기: 「으로|로」, 「은|는」, 「과|와」처럼 적은 차례와 상관없이.
fn josa(prev: &str, opts: &[String]) -> Option<String> {
    let [a, b] = opts else { return None };
    let after_consonant = |x: &str| {
        ["은", "이", "을", "과", "으"]
            .iter()
            .any(|p| x.starts_with(p))
    };
    let (cons, vow) = if after_consonant(a) { (a, b) } else { (b, a) };
    let has = if cons.starts_with('으') {
        euro(prev)? == "으로"
    } else {
        eun(prev)? == "은"
    };
    Some(if has { cons.clone() } else { vow.clone() })
}

/// 받침에 따라 갈리는 조사 짝(받침 있을 때 것이 앞).
const PARTICLES: [[&str; 2]; 7] = [
    ["을", "를"],
    ["은", "는"],
    ["이", "가"],
    ["과", "와"],
    ["으로", "로"],
    ["으로는", "로는"],
    ["으로부터", "로부터"],
];

/// 바꿀 말에서 잡은 것들.
#[derive(Default)]
struct Caught {
    words: Vec<String>,
    nums: Vec<String>,
    alts: Vec<(Vec<String>, usize)>,
    abbrs: Vec<(String, String)>,
}

fn caught(from: &[Tok], caps: &regex::Captures) -> Caught {
    let mut c = Caught::default();
    let mut g = 1;
    for t in from {
        let text = || caps.get(g).map_or("", |m| m.as_str()).to_string();
        match t {
            Tok::Word | Tok::Any => c.words.push(text()),
            Tok::Num => c.nums.push(text()),
            Tok::Alt(v) => {
                let s = text();
                c.alts.push((
                    v.clone(),
                    v.iter()
                        .position(|x| x.replace('^', " ") == s)
                        .unwrap_or(usize::MAX),
                ));
            }
            Tok::Abbr(n) => c.abbrs.push((n.clone(), text())),
            Tok::Angle(_) => {}
            Tok::Lit(_) | Tok::Raw(_) => continue,
        }
        g += 1;
    }
    c
}

/// 추천 말 후보 하나를 잡은 것으로 채운다. 못 채우면 None.
fn build(to: &[Tok], c: &Caught) -> Option<String> {
    let (mut w, mut n, mut a, mut b) =
        (c.words.iter(), c.nums.iter(), c.alts.iter(), c.abbrs.iter());
    let mut out = String::new();
    for t in to {
        match t {
            Tok::Lit(s) => out.push_str(s),
            Tok::Raw(_) => out.push(' '),
            Tok::Word | Tok::Any => out.push_str(w.next()?),
            Tok::Num => out.push_str(n.next()?),
            Tok::Alt(v) => {
                let (pv, i) = a.next()?;
                let pick = if v.len() == pv.len() {
                    v.get(*i)?
                } else {
                    v.iter().find(|x| pv.get(*i) == Some(x))?
                };
                out.push_str(&pick.replace('^', " "));
            }
            Tok::Angle(v) => out.push_str(&josa(&out, v)?),
            Tok::Abbr(name) => {
                let (pn, got) = b.next()?;
                let pair = PARTICLES
                    .iter()
                    .find(|p| p.iter().any(|x| got.trim_end() == *x));
                if let (true, Some(pair)) = (pn == name, pair) {
                    // 바꾼 낱말 받침에 맞춰 조사를 다시 고른다(「급수를」 → 「물 공급을」).
                    let opts: Vec<String> = pair.iter().map(|x| x.to_string()).collect();
                    out.push_str(&josa(&out, &opts)?);
                    out.push_str(&got[got.trim_end().len()..]);
                } else if pn == name {
                    out.push_str(got);
                } else {
                    let i = ABBR.get(pn)?.iter().position(|x| x == got)?;
                    out.push_str(ABBR.get(name)?.get(i)?);
                }
            }
        }
    }
    Some(out)
}

/// 추천 말에 붙은 표시 다듬기: 「(ㅇ)」 떼기, 「(×)」 후보 버리기, 「{뜻}」ㆍ「*설명」 떼기.
fn tidy(s: &str) -> Option<String> {
    if s.contains("(×)") || s.contains('×') {
        return None;
    }
    let s = s.replace("(ㅇ)", "").replace("{뜻}", "");
    let s = s.split('*').next().unwrap_or("").trim().to_string();
    let balanced = s.matches('(').count() == s.matches(')').count();
    (!s.is_empty() && balanced && !s.contains(['|', '[', '$'])).then_some(s)
}

/// 한 곳: 글 안 자리, 걸린 글자, 바꿀 말 후보들.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub start: usize,
    pub end: usize,
    pub found: String,
    pub to: Vec<String>,
    pub help: Option<String>,
    /// 규칙 줄(시험ㆍ검토용).
    pub rule: usize,
}

/// 「」 안(다른 법령 이름)인 자리들.
fn quoted(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut open = None;
    for (i, c) in text.char_indices() {
        match c {
            '「' => open = Some(i),
            '」' => {
                if let Some(o) = open.take() {
                    out.push((o, i));
                }
            }
            _ => {}
        }
    }
    out
}

/// 글 한 칸에서 걸린 곳들, 앞에서부터. 겹치면 목록 앞 규칙을 남긴다(원본과 같이).
pub fn scan(text: &str) -> Vec<Hit> {
    let q = quoted(text);
    let (ac, rules_of) = &*KEYS;
    let mut want: Vec<bool> = RULES.iter().map(|r| r.keys.is_empty()).collect();
    for m in ac.find_overlapping_iter(text) {
        for &i in &rules_of[m.pattern().as_usize()] {
            want[i] = true;
        }
    }
    let mut hits: Vec<Hit> = Vec::new();
    for (r, _) in RULES.iter().zip(want).filter(|x| x.1) {
        let Some(re) =
            r.re.get_or_init(|| to_regex(&r.from).and_then(|s| Regex::new(&s).ok()))
        else {
            continue;
        };
        for caps in re.captures_iter(text) {
            let m = caps.get(0).expect("전체");
            if m.as_str().trim().is_empty()
                || q.iter().any(|&(a, b)| m.start() > a && m.start() < b)
            {
                continue;
            }
            // 이미 한자를 함께 적은 낱말(「관사(官舍)」)은 그대로 둔다.
            if m.as_str().ends_with('(')
                && text[m.end()..]
                    .chars()
                    .next()
                    .is_some_and(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
            {
                continue;
            }
            if hits.iter().any(|h| m.start() < h.end && h.start < m.end()) {
                continue;
            }
            let mid_word = matches!(r.from.first(), Some(Tok::Lit(_) | Tok::Alt(_)))
                && text[..m.start()]
                    .chars()
                    .next_back()
                    .is_some_and(is_syllable);
            if mid_word {
                continue;
            }
            let c = caught(&r.from, &caps);
            let mut to: Vec<String> =
                r.to.iter()
                    .filter_map(|t| build(t, &c))
                    .filter_map(|s| tidy(&s))
                    .collect();
            to.dedup();
            // 앞뒤에 붙여 잡은 빈칸ㆍ조사는 보일 때 떼어 낸다(바꿀 때는 걸린 글자째 바꾼다).
            let found = m.as_str().to_string();
            to.retain(|t| t.trim() != found.trim());
            if to.is_empty() {
                continue;
            }
            hits.push(Hit {
                start: m.start(),
                end: m.end(),
                found,
                to,
                help: r.help.clone(),
                rule: r.line,
            });
        }
    }
    hits.sort_by_key(|h| h.start);
    hits
}

/// 고친 칸만 본다(제정ㆍ전부개정은 모두). 현행에도 있던 같은 말은 알리지 않는다.
pub fn check(p: &Project) -> Vec<(Finding, Hit)> {
    let mut out = Vec::new();
    for (n, old) in edited(p) {
        for h in scan(&n.text) {
            if old.is_some_and(|o| o.contains(h.found.trim())) {
                continue;
            }
            let text = format!(
                "쉬운 말: 「{}」 → {}",
                h.found.trim(),
                h.to.iter()
                    .map(|t| format!("「{}」", t.trim()))
                    .collect::<Vec<_>>()
                    .join(" 또는 ")
            );
            out.push((
                Finding {
                    id: n.id,
                    text,
                    basis: None,
                    fix: None,
                },
                h,
            ));
        }
    }
    out
}

/// 걸린 곳 하나를 고른 말로 바꾼다. 그사이 글이 바뀌어 그 자리에 그 글자가 없으면 None.
pub fn apply(p: &Project, id: NodeId, start: usize, found: &str, to: &str) -> Option<Project> {
    let n = crate::model::find(&p.revised.body, id)?;
    if !n.text.get(start..)?.starts_with(found) {
        return None;
    }
    // 걸린 글자 앞뒤에 함께 잡힌 빈칸은 남긴다(「대하여 당해 연도」 → 「대하여 해당 연도」).
    let lead = &found[..found.len() - found.trim_start().len()];
    let trail = &found[found.trim_end().len()..];
    let text = format!(
        "{}{lead}{}{trail}{}",
        &n.text[..start],
        to.trim(),
        &n.text[start + found.len()..]
    );
    crate::ops::set_text(p, id, &text)
}

/// 글자 그대로 바꾼다(빈칸도). 맞춤법 고침은 빈칸을 빼거나 넣는 것이라 `apply`처럼 앞뒤 빈칸을 남기면 안 바뀐다
/// (「및  분실」의 「및 」 → 「및」).
pub fn apply_exact(
    p: &Project,
    id: NodeId,
    start: usize,
    found: &str,
    to: &str,
) -> Option<Project> {
    let n = crate::model::find(&p.revised.body, id)?;
    if !n.text.get(start..)?.starts_with(found) {
        return None;
    }
    let text = format!("{}{to}{}", &n.text[..start], &n.text[start + found.len()..]);
    crate::ops::set_text(p, id, &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(text: &str) -> (String, Vec<String>) {
        let h = scan(text)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("못 찾음: {text}"));
        (
            h.found.trim().to_string(),
            h.to.iter().map(|t| t.trim().to_string()).collect(),
        )
    }

    #[test]
    fn rules_load() {
        assert!(RULES.len() > 5700, "{}", RULES.len());
        assert_eq!(ABBR["하다"].len(), ABBR["키다"].len());
    }

    #[test]
    fn examples_from_the_review_page() {
        assert_eq!(
            first("③ 기타 위원회 운영에 필요한 사항은").1,
            vec!["그 밖에", "그 밖의"]
        );
        assert_eq!(
            first("제5조의 규정에 의하여 지원을 받은 사람은"),
            ("제5조의 규정에 의하여".into(), vec!["제5조에 따라".into()])
        );
        let (found, to) = first("모든 법령을 준수하여야 한다.");
        assert!(
            to.iter()
                .any(|t| found.replace("준수하여", "지켜") == *t || t.contains("지켜")),
            "{found} → {to:?}"
        );
    }

    #[test]
    fn josa_follows_the_word_before() {
        // 「~<은|는> 이를 폐지[*하다*]」 → 「~<은|는> 폐지[*하다*]」
        assert_eq!(first("그 사업은 이를 폐지한다.").1, vec!["사업은 폐지한다"]);
        assert_eq!(first("그 제도는 이를 폐지한다.").1, vec!["제도는 폐지한다"]);
        assert_eq!(
            josa("제3조", &["와".into(), "과".into()]).as_deref(),
            Some("와")
        );
        assert_eq!(
            josa("제3항", &["와".into(), "과".into()]).as_deref(),
            Some("과")
        );
        assert_eq!(
            josa("규칙", &["으로".into(), "로".into()]).as_deref(),
            Some("으로")
        );
        assert_eq!(
            josa("조례", &["으로".into(), "로".into()]).as_deref(),
            Some("로")
        );
    }

    #[test]
    fn particle_follows_new_word() {
        let to = &scan("일부에 대하여 급수를 정지한다")[0].to;
        assert!(to.iter().any(|t| t.trim() == "물 공급을"), "{to:?}");
        assert!(
            scan("관사(官舍) 사용")
                .iter()
                .all(|h| !h.found.contains("관사"))
        );
    }

    fn enacted(line: &str) -> Project {
        let mut next = 1;
        let body = crate::import::text::parse_lines([line], &mut next);
        let doc = crate::model::Doc {
            title: "시험 조례".into(),
            body,
            ..Default::default()
        };
        Project::new(
            crate::model::WorkKind::Enactment,
            crate::model::LawKind::Local("조례".into()),
            doc.title.clone(),
            crate::model::Doc::default(),
            doc,
            next,
        )
    }

    #[test]
    fn apply_replaces_only_that_spot() {
        let p = enacted("제1조(목적) 기타 사항과 기타 일.");
        let hits = check(&p);
        assert_eq!(
            hits.len(),
            2,
            "{:?}",
            hits.iter().map(|h| &h.0.text).collect::<Vec<_>>()
        );
        let (f, h) = &hits[1];
        let q = apply(&p, f.id, h.start, &h.found, "그 밖의").unwrap();
        assert_eq!(
            crate::model::find(&q.revised.body, f.id).unwrap().text,
            "기타 사항과 그 밖의 일."
        );
        assert!(
            apply(&q, f.id, h.start, &h.found, "그 밖의").is_none(),
            "이미 바뀐 자리"
        );
    }

    #[test]
    fn apply_keeps_spaces_caught_around_the_word() {
        let p = enacted("제1조(목적) 이 조례는 대하여 당해 연도에 쓴다.");
        let (f, h) = check(&p)
            .into_iter()
            .find(|(_, h)| h.found.contains("당해"))
            .expect("당해");
        let q = apply(&p, f.id, h.start, &h.found, &h.to[0]).unwrap();
        assert_eq!(
            crate::model::find(&q.revised.body, f.id).unwrap().text,
            "이 조례는 대하여 해당 연도에 쓴다."
        );
    }

    #[test]
    fn exact_apply_removes_extra_space() {
        // 맞춤법 「및 」 → 「및」: 앞뒤 빈칸을 남기는 `apply`로는 그대로였다.
        let p = enacted("제1조(목적) 신규 발급 및  분실 시 쓴다.");
        let id = p.revised.body[0].children[0].id;
        let start = "신규 발급 ".len();
        assert_eq!(
            apply(&p, id, start, "및 ", "및")
                .map(|q| crate::model::find(&q.revised.body, id)
                    .unwrap()
                    .text
                    .clone())
                .as_deref(),
            Some("신규 발급 및  분실 시 쓴다.")
        );
        let q = apply_exact(&p, id, start, "및 ", "및").unwrap();
        assert_eq!(
            crate::model::find(&q.revised.body, id).unwrap().text,
            "신규 발급 및 분실 시 쓴다."
        );
    }

    #[test]
    fn no_hits_inside_words() {
        assert!(
            scan("공동주택 또는 주차장").is_empty(),
            "{:?}",
            scan("공동주택 또는 주차장")
        );
        assert!(
            scan("다시 제안할 수 없다")
                .iter()
                .all(|h| h.found.trim() != "다시")
        );
    }

    #[test]
    fn names_of_other_laws_are_left_alone() {
        assert!(
            scan("「기타 법률」 제3조")
                .iter()
                .all(|h| !h.found.contains("기타"))
        );
    }
}
