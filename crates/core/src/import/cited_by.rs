//! 이 조례 이름이 적힌 다른 자치법규 찾기. 국가법령정보센터 「조문내용」 검색(`tabMenuId=143`).
//!
//! 가(`find_checked`): 따옴표 없이 넓게 찾고, 나온 것을 하나씩 받아 빈칸을 무시하고 이름이 본문에 정말 있는지 본다.
//! 나(`find_quoted`): 따옴표로 묶어 찾은 결과만. 검색 한 번이지만 빈칸이 다르게 적힌 이름(「관리조례」)을 놓친다.
//! 둘 다 부칙은 보지 않는다(옛날에 이 조례를 고친 기록일 뿐이다).

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use super::api::ApiError;
use super::web::{SITE, encode, fetch_seq, get_text, plain};
use crate::label::label;
use crate::model::{Doc, Kind, Node, Num, walk};

/// 조 한 줄: `ordinInfPop('1535727','ELIS','','Y','0013','00','1','JO');"> 제13조 준용규정 </a></td><td><a …> 글 조각 </a>`.
static ROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)ordinInfPop\('(\d+)','ELIS','','Y','(\d{4})','(\d{2})','\d','JO'\);">\s*(.*?)\s*</a>\s*</td>\s*<td>\s*<a [^>]*>\s*(.*?)\s*</a>"#)
        .unwrap()
});
/// 자치법규 이름 칸: `ordinInfPop('1535727','ELIS','','Y'); return false;">이름<br />`.
static TITLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)ordinInfPop\('(\d+)','ELIS','','Y'\); return false;">(.*?)<br"#).unwrap()
});
const PAGE_SIZE: usize = 1000;
/// ponytail: 1,000줄씩 10쪽까지만 본다. 넘으면 이름이 너무 흔한 것이라 더 받지 않는다.
const MAX_PAGES: usize = 10;

/// 검색 결과 한 줄(조 하나).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoHit {
    pub seq: String,
    pub title: String,
    /// 「제13조」, 「제4조의2」.
    pub article: String,
    /// 검색 화면이 보여 주는 글 조각.
    pub snippet: String,
}

/// 이름이 적힌 자치법규 하나와 그 조들.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Citing {
    pub seq: String,
    pub title: String,
    pub articles: Vec<String>,
    /// 그 자치법규의 조가 이 조례의 어느 조를 가리키나(`jo_refs`). 본문을 받아 보기 전에는 비었다.
    pub refs: Vec<(String, Num)>,
}

pub fn search_url(query: &str, page: usize) -> String {
    format!(
        "{SITE}/LSW/ordinSc.do?menuId=3&subMenuId=27&tabMenuId=143&tabMenuIdx=3&outmax={PAGE_SIZE}&pg={page}&query={}",
        encode(query.trim())
    )
}

/// 조문내용 검색 화면 한 쪽의 줄들.
pub fn read_rows(html: &str) -> Vec<JoHit> {
    let titles: Vec<(String, String)> = TITLE
        .captures_iter(html)
        .map(|c| (c[1].to_string(), plain(&c[2])))
        .collect();
    ROW.captures_iter(html)
        .map(|c| {
            let (main, branch): (u32, u32) = (c[2].parse().unwrap_or(0), c[3].parse().unwrap_or(0));
            let article = if branch > 0 {
                format!("제{main}조의{branch}")
            } else {
                format!("제{main}조")
            };
            let seq = c[1].to_string();
            let title = titles
                .iter()
                .find(|(s, _)| *s == seq)
                .map(|(_, t)| t.clone())
                .unwrap_or_default();
            JoHit {
                seq,
                title,
                article,
                snippet: plain(&c[5]),
            }
        })
        .collect()
}

fn search_all(query: &str) -> Result<Vec<JoHit>, ApiError> {
    let mut out = Vec::new();
    for page in 1..=MAX_PAGES {
        let html = get_text(&search_url(query, page))?;
        let rows = read_rows(&html);
        let full = rows.len() >= PAGE_SIZE;
        out.extend(rows);
        if !full {
            break;
        }
    }
    Ok(out)
}

fn strip_ws(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// 글에 이름이 있나(빈칸 무시). 뒤에 「시행규칙」이 붙은 것은 다른 자치법규 이름이라 치지 않는다.
fn names(text: &str, key: &str) -> bool {
    let t = strip_ws(text);
    t.match_indices(key)
        .any(|(i, _)| !t[i + key.len()..].starts_with("시행규칙"))
}

/// 조 하나(머리ㆍ항ㆍ호 모두)에 이름이 있나.
fn jo_names(jo: &Node, key: &str) -> bool {
    let mut hit = false;
    walk(std::slice::from_ref(jo), &mut |n, _| {
        hit |=
            !n.deleted && (names(&n.text, key) || n.title.as_deref().is_some_and(|t| names(t, key)))
    });
    hit
}

/// 본문(부칙 빼고)에서 이름이 적힌 조들.
pub fn articles_naming(doc: &Doc, name: &str) -> Vec<String> {
    let key = strip_ws(name);
    let mut out = Vec::new();
    if key.is_empty() {
        return out;
    }
    walk(&doc.body, &mut |n, _| {
        if n.kind == Kind::Jo && !n.deleted && jo_names(n, &key) {
            out.push(n.number.map(|x| label(&n.kind, x)).unwrap_or_default());
        }
    });
    out
}

static ABBR_AFTER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\s*\(이하\s*["“'‘]([^"”'’]+)["”'’]\s*(?:이)?라\s*한다\)"#).unwrap()
});
static ANY_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"「[^「」]+」").unwrap());
static SAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"같은\s*조례\s*").unwrap());
static JO_AT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"제(\d+)조(?:의(\d+))?").unwrap());
/// 앞 조에 이어 적은 조 사이에 올 수 있는 것(「제5조제2항 및 제7조」, 「제5조부터 제7조까지」).
static CHAINED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:\s|제\d+(?:항|호)(?:의\d+)?|[가-하]목|및|,|ㆍ|·|또는|부터|와|과|까지)*$")
        .unwrap()
});

/// 글 한 칸에서 이 조례의 조를 가리킨 번호들과 그 글자 자리. `named`는 「이 조례 이름」, `abbrs`는 그 줄임말.
/// 「제10조부터 제12조까지」 사이의 제11조는 글자 자리가 없다.
fn jo_refs_in(
    text: &str,
    named: &Regex,
    abbrs: &[String],
) -> Vec<(Num, Option<std::ops::Range<usize>>)> {
    let mut leads: Vec<usize> = Vec::new();
    for m in named.find_iter(text) {
        leads.push(m.end() + ABBR_AFTER.find(&text[m.end()..]).map_or(0, |a| a.end()));
    }
    // 「같은 조례」는 바로 앞에 적은 이름이 이 조례일 때만.
    for m in SAME.find_iter(text) {
        if ANY_NAME
            .find_iter(&text[..m.start()])
            .last()
            .is_some_and(|l| named.is_match(l.as_str()))
        {
            leads.push(m.end());
        }
    }
    for x in abbrs {
        for (i, _) in text.match_indices(x.as_str()) {
            let before = &text[..i];
            // 「이 조례」ㆍ「같은 조례」는 줄임말이 아니고, 붙은 글자가 있으면 다른 말의 일부다.
            let word = before
                .trim_end()
                .rsplit(|c: char| c.is_whitespace() || "(「,".contains(c))
                .next()
                .unwrap_or("");
            if before
                .chars()
                .last()
                .is_some_and(|c| !c.is_whitespace() && c != '(' && c != ',')
                || matches!(word, "이" | "같은")
            {
                continue;
            }
            leads.push(i + x.len());
        }
    }
    let mut out: Vec<(Num, Option<std::ops::Range<usize>>)> = Vec::new();
    let mut add = |num: Num, at: Option<std::ops::Range<usize>>| {
        if !out.iter().any(|(n, a)| *n == num && *a == at) {
            out.push((num, at));
        }
    };
    for lead in leads {
        let mut pos = lead;
        let mut prev: Option<Num> = None;
        while let Some(c) = JO_AT.captures(&text[pos..]) {
            let m = c.get(0).expect("전체");
            let gap = &text[pos..pos + m.start()];
            if !(if pos == lead {
                gap.trim().is_empty()
            } else {
                CHAINED.is_match(gap)
            }) {
                break;
            }
            let num = super::text::num(c.get(1), c.get(2));
            // 「제10조부터 제12조까지」는 사이의 제11조도 가리킨다.
            if let Some(a) = prev.filter(|a| {
                gap.contains("부터") && num.main.saturating_sub(a.main) <= Num::MAX_SPAN
            }) {
                (a.main.saturating_add(1)..num.main).for_each(|k| add(Num::new(k, 0), None));
            }
            add(num, Some(pos + m.start()..pos + m.end()));
            prev = Some(num);
            pos += m.end();
        }
    }
    out
}

/// 그 자치법규(부칙 빼고)가 이 조례의 어느 조를 가리키나: (그 자치법규의 조, 이 조례의 조).
/// 「…조례」 제5조, 이어 적은 「및 제7조」, 「같은 조례 제7조」, (이하 “조례”라 한다)로 줄인 뒤의 「조례 제5조」를 본다.
/// 이름만 적고 조를 가리키지 않았으면 빈 목록.
pub fn jo_refs(doc: &Doc, name: &str) -> Vec<(String, Num)> {
    let Some((named, abbrs)) = matchers(doc, name) else {
        return Vec::new();
    };
    let mut out: Vec<(String, Num)> = Vec::new();
    walk(&doc.body, &mut |jo, _| {
        if jo.kind != Kind::Jo || jo.deleted {
            return;
        }
        let art = jo.number.map(|x| label(&jo.kind, x)).unwrap_or_default();
        walk(std::slice::from_ref(jo), &mut |n, _| {
            if n.deleted {
                return;
            }
            for (num, _) in jo_refs_in(&n.text, &named, &abbrs) {
                if !out.contains(&(art.clone(), num)) {
                    out.push((art.clone(), num));
                }
            }
        });
    });
    out
}

/// 「이 조례 이름」 검사식과 그 자치법규 안의 줄임말(이하 “조례”라 한다).
fn matchers(doc: &Doc, name: &str) -> Option<(Regex, Vec<String>)> {
    let key = strip_ws(name);
    if key.is_empty() {
        return None;
    }
    let spaced = key
        .chars()
        .map(|c| regex::escape(&c.to_string()))
        .collect::<Vec<_>>()
        .join(r"\s*");
    let named = Regex::new(&format!(r"「\s*{spaced}\s*」")).expect("이름 검사식");
    let mut abbrs: Vec<String> = Vec::new();
    walk(&doc.body, &mut |n, _| {
        for m in named.find_iter(&n.text) {
            if let Some(c) = ABBR_AFTER
                .captures(&n.text[m.end()..])
                .filter(|c| !c[1].trim().is_empty())
            {
                abbrs.push(c[1].trim().to_string());
            }
        }
    });
    Some((named, abbrs))
}

/// 이 조례의 조를 가리킨 번호를 `moves`(현행 번호 → 새 번호)대로 바꾼 사본. 부칙은 그대로 둔다[기준 p.721 ⑴].
pub fn renumber(doc: &Doc, name: &str, moves: &HashMap<Num, Num>) -> Doc {
    let mut out = doc.clone();
    let Some((named, abbrs)) = matchers(doc, name) else {
        return out;
    };
    fn go(nodes: &mut [Node], named: &Regex, abbrs: &[String], moves: &HashMap<Num, Num>) {
        for n in nodes {
            let mut spots: Vec<(std::ops::Range<usize>, Num)> = jo_refs_in(&n.text, named, abbrs)
                .into_iter()
                .filter_map(|(num, at)| Some((at?, *moves.get(&num).filter(|to| **to != num)?)))
                .collect();
            spots.sort_by_key(|(at, _)| std::cmp::Reverse(at.start));
            for (at, to) in spots {
                n.text.replace_range(at, &label(&Kind::Jo, to));
            }
            go(&mut n.children, named, abbrs, moves);
        }
    }
    go(&mut out.body, &named, &abbrs, moves);
    out
}

/// 받아 온 자치법규에서 이름이 적히거나 조를 가리킨 조들. 없으면 None.
pub fn citing(seq: &str, doc: Doc, name: &str) -> Option<Citing> {
    let refs = jo_refs(&doc, name);
    let mut articles = articles_naming(&doc, name);
    for (a, _) in &refs {
        if !articles.contains(a) {
            articles.push(a.clone());
        }
    }
    (!articles.is_empty() && !is_self(&doc.title, name)).then(|| Citing {
        seq: seq.to_string(),
        title: doc.title,
        articles,
        refs,
    })
}

fn is_self(title: &str, name: &str) -> bool {
    strip_ws(title) == strip_ws(name)
}

/// 줄들을 자치법규마다 묶는다(나온 차례대로).
fn group(rows: Vec<JoHit>, name: &str) -> Vec<Citing> {
    let mut out: Vec<Citing> = Vec::new();
    for r in rows.into_iter().filter(|r| !is_self(&r.title, name)) {
        match out.iter_mut().find(|c| c.seq == r.seq) {
            Some(c) if !c.articles.contains(&r.article) => c.articles.push(r.article),
            Some(_) => {}
            None => out.push(Citing {
                seq: r.seq,
                title: r.title,
                articles: vec![r.article],
                refs: Vec::new(),
            }),
        }
    }
    out
}

/// 나: 따옴표 검색 결과만.
pub fn find_quoted(name: &str) -> Result<Vec<Citing>, ApiError> {
    if strip_ws(name).is_empty() {
        return Ok(Vec::new());
    }
    Ok(group(search_all(&format!("\"{}\"", name.trim()))?, name))
}

/// 가의 앞 단계: 따옴표 없이 넓게 찾은 자치법규들(이 조례 자신은 뺀다). 조는 아직 확인 전.
pub fn candidates(name: &str) -> Result<Vec<Citing>, ApiError> {
    if strip_ws(name).is_empty() {
        return Ok(Vec::new());
    }
    Ok(group(search_all(name)?, name))
}

/// 가의 뒤 단계: 하나를 받아 이름이 본문에 정말 적힌 조. 없으면 None.
pub fn confirm(seq: &str, name: &str, fetched_at: &str) -> Result<Option<Citing>, ApiError> {
    Ok(citing(
        seq,
        fetch_seq(seq, fetched_at)?.project.current,
        name,
    ))
}

/// 가: 넓게 찾고 하나씩 받아 확인. 나온 자치법규 수만큼 받는다(봉화군 공유재산 관리 조례는 26건).
/// 받다가 하나라도 실패하면 멈추고 알린다.
pub fn find_checked(name: &str, fetched_at: &str) -> Result<Vec<Citing>, ApiError> {
    let mut out = Vec::new();
    for c in candidates(name)? {
        out.extend(confirm(&c.seq, name, fetched_at)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::import::text::read_text_file;

    #[test]
    fn huge_range_does_not_fill() {
        let named = Regex::new("이 조례").unwrap();
        let refs = jo_refs_in("이 조례 제1조부터 제4294967295조까지", &named, &[]);
        assert_eq!(refs.len(), 2);
        // 끝 번호 뒤를 셀 때 넘치지 않는다(같은 번호 두 자리).
        assert_eq!(
            jo_refs_in("이 조례 제4294967295조부터 제4294967295조까지", &named, &[]).len(),
            2
        );
    }

    const QUOTED: &str = include_str!("testdata/ordin_jo_search_quoted.html");

    /// 「"봉화군 공유재산 관리 조례"」 조문내용 검색(2026-11-29 받음): 26줄, 자치법규 20건.
    #[test]
    fn quoted_rows() {
        let rows = read_rows(QUOTED);
        assert_eq!(rows.len(), 26);
        assert_eq!(rows[0].seq, "1535727");
        assert_eq!(
            rows[0].title,
            "봉화군 가축분뇨 공공처리시설 관리 및 운영 조례"
        );
        assert_eq!(rows[0].article, "제13조");
        assert!(
            rows[0].snippet.starts_with("제13조(준용규정) 이 조례에서"),
            "{}",
            rows[0].snippet
        );
        let g = group(rows, "봉화군 공유재산 관리 조례");
        assert_eq!(g.len(), 20);
        assert!(g.iter().all(|c| !c.title.is_empty()));
        assert!(search_url(" \"가 나\" ", 2).ends_with("&pg=2&query=%22%EA%B0%80%20%EB%82%98%22"));
    }

    /// 붙여 쓴 이름도 잡고, 부칙ㆍ시행규칙 이름ㆍ다른 조는 치지 않는다.
    #[test]
    fn naming_articles() {
        let mut id = 1;
        let doc = read_text_file(
            "봉화군 목욕탕 관리 조례\n\
             제1조(목적) 이 조례는 목욕탕 관리에 필요한 사항을 정한다.\n\
             제16조(준용) 이 조례에 정하지 아니한 사항은 「봉화군 공유재산 관리조례」를 따른다.\n\
             제17조(규칙) 「봉화군 공유재산 관리 조례 시행규칙」에 따른다.\n\
             부칙\n\
             ② 「봉화군 공유재산 관리 조례」 일부를 다음과 같이 개정한다.",
            &mut id,
        );
        assert_eq!(
            articles_naming(&doc, "봉화군 공유재산 관리 조례"),
            vec!["제16조"]
        );
        assert!(articles_naming(&doc, "봉화군 경로당 지원 조례").is_empty());
        assert!(
            jo_refs(&doc, "봉화군 공유재산 관리 조례").is_empty(),
            "이름만 적었다"
        );
    }

    /// 가리킨 조 번호만 바꾸고, 다른 조례ㆍ「이 규칙」의 같은 번호는 두며, 부칙은 손대지 않는다.
    #[test]
    fn renumbers_only_this_ordinance() {
        let mut id = 1;
        let doc = read_text_file(
            "봉화군 노인 지원 조례 시행규칙\n\
             제1조(목적) 이 규칙은 「봉화군 노인 지원 조례」(이하 \"조례\"라 한다) 시행에 필요한 사항을 정한다.\n\
             제2조(신청) 조례 제5조제2항 및 제7조에 따라 신청한다. 이 규칙 제5조는 아니다.\n\
             제3조(준용) 「봉화군 경로당 조례」 제5조와 같은 조례 제7조를 따른다.\n\
             부칙\n\
             이 규칙은 「봉화군 노인 지원 조례」 제5조에 따른다.",
            &mut id,
        );
        let moves = HashMap::from([
            (Num::new(5, 0), Num::new(6, 0)),
            (Num::new(7, 0), Num::new(7, 0)),
        ]);
        let out = renumber(&doc, "봉화군 노인 지원 조례", &moves);
        let texts = |d: &Doc| {
            let mut v = Vec::new();
            walk(&d.body, &mut |n, _| v.push(n.text.clone()));
            v.join("\n")
        };
        let want = texts(&doc).replace("조례 제5조제2항", "조례 제6조제2항");
        assert_ne!(want, texts(&doc));
        assert_eq!(texts(&out), want);
        assert_eq!(out.addenda, doc.addenda);
    }

    /// 이 조례의 조를 가리킨 곳: 이어 적은 조, 같은 조례, 줄임말. 「이 조례」ㆍ다른 조례의 조는 치지 않는다.
    #[test]
    fn jo_references() {
        let mut id = 1;
        let doc = read_text_file(
            "봉화군 노인 지원 조례 시행규칙\n\
             제1조(목적) 이 규칙은 「봉화군 노인 지원 조례」(이하 \"조례\"라 한다) 시행에 필요한 사항을 정한다.\n\
             제2조(신청) 조례 제5조제2항 및 제7조에 따라 신청한다. 이 조례 제9조는 아니다.\n\
             제3조(준용) 「봉화군노인지원 조례」 제3조의2와 「봉화군 경로당 조례」 제4조, 같은 조례 제8조를 따른다.\n\
             제4조(기타) 「봉화군 노인 지원 조례」 제10조부터 제12조까지 및 같은 조례 제13조, 이 규칙 제1조.\n\
             부칙\n\
             이 규칙은 공포한 날부터 시행한다.",
            &mut id,
        );
        let n = |a: u32, b: u32| Num::new(a, b);
        let got = jo_refs(&doc, "봉화군 노인 지원 조례");
        assert_eq!(
            got,
            vec![
                ("제2조".to_string(), n(5, 0)),
                ("제2조".to_string(), n(7, 0)),
                ("제3조".to_string(), n(3, 2)),
                ("제4조".to_string(), n(10, 0)),
                ("제4조".to_string(), n(11, 0)),
                ("제4조".to_string(), n(12, 0)),
                ("제4조".to_string(), n(13, 0)),
            ]
        );
        let c = citing("9", doc, "봉화군 노인 지원 조례").expect("가리킴");
        assert_eq!(c.articles, vec!["제1조", "제3조", "제4조", "제2조"]);
    }

    #[test]
    fn self_is_dropped() {
        let rows = vec![
            JoHit {
                seq: "1".into(),
                title: "봉화군 주차장 조례".into(),
                article: "제3조".into(),
                snippet: String::new(),
            },
            JoHit {
                seq: "2".into(),
                title: "봉화군 도로 조례".into(),
                article: "제3조".into(),
                snippet: String::new(),
            },
            JoHit {
                seq: "2".into(),
                title: "봉화군 도로 조례".into(),
                article: "제3조".into(),
                snippet: String::new(),
            },
            JoHit {
                seq: "2".into(),
                title: "봉화군 도로 조례".into(),
                article: "제9조".into(),
                snippet: String::new(),
            },
        ];
        let g = group(rows, "봉화군주차장 조례");
        assert_eq!(
            g,
            vec![Citing {
                seq: "2".into(),
                title: "봉화군 도로 조례".into(),
                articles: vec!["제3조".into(), "제9조".into()],
                refs: Vec::new()
            }]
        );
    }

    /// 실제 누리집(수십 건 받음). `cargo test -p ordinance-core live_cited_by -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_cited_by() {
        let name = "봉화군 공유재산 관리 조례";
        let q = find_quoted(name).unwrap();
        let c = find_checked(name, "1").unwrap();
        println!("따옴표 {} 건, 확인 {} 건", q.len(), c.len());
        for x in &c {
            println!("  {} {:?}", x.title, x.articles);
        }
        assert!(c.len() >= 22, "{}", c.len());
        assert!(
            c.iter()
                .any(|x| x.title.contains("목욕탕") && x.articles.contains(&"제16조".to_string()))
        );
    }
}
