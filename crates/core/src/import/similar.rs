//! 다른 시군의 같은 조례, 같은 조. 검토 `notes/later-tools-plan.html` 4절(72쌍 대조로 정한 셈법).
//!
//! 1. 조례 이름의 핵심 낱말(지역ㆍ「설치」「관리」 같은 흔한 말을 뺀 첫 낱말)로 법규명 검색.
//! 2. 시군마다 이름이 가장 닮은 조례 3건까지 받아, 이름 점수 0.4 + 조 제목 묶음 점수 0.6으로 견준다.
//! 3. 가장 높은 것이 기준(0.4)을 넘으면 그 조례에서 고른 조와 닮은 조를 2개까지 보인다. 못 넘으면 「찾지 못함」.
//!
//! 점수는 모두 두 글자씩 끊어 겹치는 정도(0~1)다.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use super::api::ApiError;
use super::revisions::article_text;
use super::web::{Hit, SITE, encode, fetch_seq, get_text, read_list};
use crate::label::label;
use crate::model::{Doc, Kind, Num, walk};

/// 같은 조례로 볼 점수(사용자가 고른 기준, 2026-11-29).
pub const SAME_ORDINANCE: f64 = 0.4;
/// 닮은 조를 몇 개까지 보이나(사용자가 고른 기준, 2026-11-29).
pub const ARTICLES_SHOWN: usize = 2;
/// 시군마다 본문을 받아 볼 후보 수.
const CANDIDATES: usize = 3;
/// 이름 점수가 이보다 낮은 후보는 받지 않는다.
const MIN_TITLE: f64 = 0.2;
const PAGE_SIZE: usize = 1000;
/// ponytail: 검색은 5쪽(5,000건)까지만. 더 흔한 낱말이면 뒤쪽 시군을 놓칠 수 있다.
const MAX_PAGES: usize = 5;
/// 조례 이름에서 핵심 낱말로 치지 않는 흔한 말.
const COMMON: [&str; 12] = [
    "조례",
    "규칙",
    "시행규칙",
    "설치",
    "및",
    "관리",
    "운영",
    "지원",
    "관한",
    "대한",
    "등",
    "에",
];
/// 조 제목 묶음에서 뺄 것: 어느 조례에나 있다.
const SKIP_TITLES: [&str; 4] = ["목적", "시행규칙", "정의", "시행일"];

static TITLE_JUNK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\sㆍ·・,.「」()]").unwrap());
static ART_JUNK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\sㆍ·,]").unwrap());

fn bigrams(t: &str) -> Vec<String> {
    let c: Vec<char> = t.chars().collect();
    if c.len() < 2 {
        vec![t.to_string()]
    } else {
        c.windows(2).map(|w| w.iter().collect()).collect()
    }
}

fn counts(t: &str) -> HashMap<String, usize> {
    let mut m = HashMap::new();
    for b in bigrams(t) {
        *m.entry(b).or_default() += 1;
    }
    m
}

/// 겹치는 두 글자 수 × 2 ÷ 두 글의 두 글자 수 합.
fn dice(a: &str, b: &str) -> f64 {
    // 빈 글끼리 1점이 되지 않게(제목 없는 조끼리 닮았다고 보지 않는다).
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let (ca, cb) = (counts(a), counts(b));
    let inter: usize = ca
        .iter()
        .map(|(k, v)| (*v).min(*cb.get(k).unwrap_or(&0)))
        .sum();
    2.0 * inter as f64 / (ca.values().sum::<usize>() + cb.values().sum::<usize>()) as f64
}

fn cos(a: &str, b: &str) -> f64 {
    let strip_ws = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let (ca, cb) = (counts(&strip_ws(a)), counts(&strip_ws(b)));
    let dot: usize = ca.iter().map(|(k, v)| v * cb.get(k).unwrap_or(&0)).sum();
    let norm = |m: &HashMap<String, usize>| m.values().map(|v| (v * v) as f64).sum::<f64>();
    let d = (norm(&ca) * norm(&cb)).sqrt();
    if d == 0.0 { 0.0 } else { dot as f64 / d }
}

/// 이름 앞의 지역 낱말(「경기도」「수원시」)을 뺀다.
fn strip_area<'a>(title: &'a str, area: &str) -> Vec<&'a str> {
    let area: Vec<&str> = area.split_whitespace().collect();
    title
        .split_whitespace()
        .skip_while(|t| area.contains(t))
        .collect()
}

fn title_core(title: &str, area: &str) -> String {
    let t = TITLE_JUNK
        .replace_all(&strip_area(title, area).join(" "), "")
        .to_string();
    t.replace("에관한", "").replace("에대한", "")
}

fn art_title(t: &str) -> String {
    ART_JUNK.replace_all(t, "").replace(['의', '등'], "")
}

/// 검색할 핵심 낱말: 지역과 흔한 말을 뺀 첫 낱말(「관리에」처럼 끝에 붙은 「에」ㆍ「의」는 떼고 본다).
/// 네 글자 이상이면 앞 두 글자만: 검색은 글자가 똑같아야 나와서 「출산장려」로는 「출산ㆍ양육」「출산육아」를 놓친다.
pub fn keyword(title: &str, area: &str) -> Option<String> {
    let w = strip_area(title, area).into_iter().find(|w| {
        let bare = w.strip_suffix(['에', '의']).unwrap_or(w);
        !COMMON.contains(w) && !COMMON.contains(&bare)
    })?;
    Some(if w.chars().count() >= 4 {
        w.chars().take(2).collect()
    } else {
        w.to_string()
    })
}

/// 조 하나: 번호 글자, 제목, 글(머리 뺀 항ㆍ호ㆍ목, 줄마다).
#[derive(Clone, Debug, PartialEq)]
pub struct Art {
    pub number: Num,
    pub label: String,
    pub title: String,
    pub text: String,
}

/// 본문의 조들. 지운 조, 글이 「삭제」인 조는 뺀다.
pub fn arts(d: &Doc) -> Vec<Art> {
    let mut out = Vec::new();
    walk(&d.body, &mut |n, _| {
        let Some(no) = n.number.filter(|_| n.kind == Kind::Jo && !n.deleted) else {
            return;
        };
        // 첫 줄은 「제3조(요금) 글」이라 머리 대신 조 글만, 그 뒤는 항ㆍ호ㆍ목 줄.
        let text = std::iter::once(n.text.clone())
            .chain(article_text(n).lines().skip(1).map(str::to_string))
            .collect::<Vec<_>>()
            .join("\n");
        if text.trim_start().starts_with("삭제") {
            return;
        }
        out.push(Art {
            number: no,
            label: label(&n.kind, no),
            title: n.title.clone().unwrap_or_default(),
            text,
        });
    });
    out
}

/// 조 제목 묶음이 닮은 정도: 우리 조 제목마다 상대의 가장 닮은 제목 점수의 평균.
fn structure(base: &[Art], cand: &[Art]) -> f64 {
    let keep = |a: &[Art]| {
        a.iter()
            .filter(|x| !SKIP_TITLES.contains(&x.title.as_str()))
            .map(|x| art_title(&x.title))
            .collect::<Vec<_>>()
    };
    let (bt, ct) = (keep(base), keep(cand));
    if bt.is_empty() || ct.is_empty() {
        return 0.0;
    }
    bt.iter()
        .map(|x| ct.iter().map(|y| dice(x, y)).fold(0.0, f64::max))
        .sum::<f64>()
        / bt.len() as f64
}

/// 고른 조와 닮은 조들(점수 높은 차례): 제목 반, 글 반.
pub fn similar_articles(target: &Art, cand: &[Art], n: usize) -> Vec<(f64, Art)> {
    let mut v: Vec<(f64, Art)> = cand
        .iter()
        .map(|c| {
            (
                0.5 * dice(&art_title(&target.title), &art_title(&c.title))
                    + 0.5 * cos(&target.text, &c.text),
                c.clone(),
            )
        })
        .collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.truncate(n);
    v
}

/// 시군 하나의 결과. 기준을 못 넘으면 `found`가 None.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaResult {
    pub area: String,
    pub found: Option<Found>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub seq: String,
    pub title: String,
    pub score: f64,
    pub articles: Vec<(f64, Art)>,
}

/// 같은 자치단체인가: 끝 낱말이 같고, 둘 다 시ㆍ도가 적혀 있으면 시ㆍ도도 같아야 한다
/// (「봉화군」=「경상북도 봉화군」, 「부산광역시 중구」≠「서울특별시 중구」).
fn same_area(a: &str, b: &str) -> bool {
    let (x, y): (Vec<&str>, Vec<&str>) = (
        a.split_whitespace().collect(),
        b.split_whitespace().collect(),
    );
    let (Some(xl), Some(yl)) = (x.last(), y.last()) else {
        return false;
    };
    xl == yl && (x.len() < 2 || y.len() < 2 || x[0] == y[0])
}

/// 시군마다 받아 볼 후보: 이름 점수 높은 차례로 3건까지(0.2 미만은 뺌). 우리 자치단체 것은 뺀다.
pub fn candidates<'a>(
    hits: &'a [Hit],
    base_title: &str,
    base_area: &str,
    kind: &str,
    area: &str,
) -> Vec<(f64, &'a Hit)> {
    let core = title_core(base_title, base_area);
    let mut v: Vec<(f64, &Hit)> = hits
        .iter()
        .filter(|h| h.area == area && h.kind == kind && !same_area(&h.area, base_area))
        .map(|h| (dice(&core, &title_core(&h.title, &h.area)), h))
        .filter(|(s, _)| *s >= MIN_TITLE)
        .collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.truncate(CANDIDATES);
    v
}

/// 받은 후보들 가운데 가장 닮은 조례. 기준을 넘을 때만.
pub fn pick(base: &[Art], target: &Art, cands: &[(f64, Hit, Doc)]) -> Option<Found> {
    let best = cands
        .iter()
        .map(|(title_score, h, d)| {
            let a = arts(d);
            (0.4 * title_score + 0.6 * structure(base, &a), h, a)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))?;
    (best.0 >= SAME_ORDINANCE).then(|| Found {
        seq: best.1.seq.clone(),
        title: best.1.title.clone(),
        score: best.0,
        articles: similar_articles(target, &best.2, ARTICLES_SHOWN),
    })
}

pub fn search_url(query: &str, page: usize) -> String {
    format!(
        "{SITE}/LSW/ordinSc.do?menuId=3&subMenuId=27&tabMenuId=139&outmax={PAGE_SIZE}&pg={page}&query={}",
        encode(query.trim())
    )
}

/// 법규명 검색 전체(1,000건씩).
pub fn search_all(query: &str) -> Result<Vec<Hit>, ApiError> {
    let mut out = Vec::new();
    for page in 1..=MAX_PAGES {
        let html = get_text(&search_url(query, page))?;
        let (total, hits) = read_list(&html);
        let empty = hits.is_empty();
        out.extend(hits);
        if empty || out.len() >= total {
            break;
        }
    }
    Ok(out)
}

/// 가: 고른 시군들에서 같은 조례와 닮은 조 찾기. 검색 1번(쪽이 넘치면 더), 시군마다 본문 3건까지 받는다.
/// `base_area`는 우리 자치단체 이름(「봉화군」 또는 「경상북도 봉화군」), `kind`는 조례ㆍ규칙.
pub fn find(
    base: &Doc,
    base_area: &str,
    kind: &str,
    article: Num,
    areas: &[String],
    fetched_at: &str,
) -> Result<Vec<AreaResult>, ApiError> {
    let base_arts = arts(base);
    let Some(target) = base_arts.iter().find(|a| a.number == article).cloned() else {
        return Ok(areas
            .iter()
            .map(|a| AreaResult {
                area: a.clone(),
                found: None,
            })
            .collect());
    };
    let hits = match keyword(&base.title, base_area) {
        Some(k) => search_all(&k)?,
        None => Vec::new(),
    };
    let mut out = Vec::new();
    for area in areas {
        let mut got = Vec::new();
        for (s, h) in candidates(&hits, &base.title, base_area, kind, area) {
            got.push((s, h.clone(), fetch_seq(&h.seq, fetched_at)?.project.current));
        }
        out.push(AreaResult {
            area: area.clone(),
            found: pick(&base_arts, &target, &got),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::text::read_text_file;

    #[test]
    fn scores() {
        assert!((dice("주차장", "주차장") - 1.0).abs() < 1e-9);
        assert!((dice("주차요금", "주차장") - 0.4).abs() < 1e-9);
        assert_eq!(dice("가나", "다라"), 0.0);
        assert!((cos("가나 다", "가나다") - 1.0).abs() < 1e-9);
        assert_eq!(cos("", "가나"), 0.0);
        assert_eq!(art_title("주차요금의 감면 등"), "주차요금감면");
        assert_eq!(
            title_core("가평군 폐기물 관리에 관한 조례", "경기도 가평군"),
            "폐기물관리조례"
        );
    }

    #[test]
    fn keywords() {
        assert_eq!(
            keyword("강릉시 주차장 설치 및 관리 조례", "강원특별자치도 강릉시").as_deref(),
            Some("주차장")
        );
        assert_eq!(
            keyword("가평군 폐기물 관리에 관한 조례", "가평군").as_deref(),
            Some("폐기물")
        );
        assert_eq!(
            keyword("경산시 출산장려 지원에 관한 조례", "경산시").as_deref(),
            Some("출산")
        );
        assert_eq!(
            keyword("봉화군 노인건강증진비 지원 조례", "경상북도 봉화군").as_deref(),
            Some("노인")
        );
        assert_eq!(keyword("봉화군 설치 조례", "봉화군"), None);
    }

    fn doc(s: &str) -> Doc {
        let mut id = 1;
        read_text_file(s, &mut id)
    }

    /// 이름만 닮은 조례(이륜자동차 주차장)보다 조 제목 묶음이 닮은 조례(주차장 조례)를 고르고, 닮은 조는 감면 조.
    #[test]
    fn picks_by_structure() {
        let base = doc(
            "강릉시 주차장 설치 및 관리 조례\n제1조(목적) 목적.\n제2조(주차요금) 요금을 받는다.\n제3조(주차요금의 감면) 국가유공자의 주차요금을 감면한다.\n제4조(주차장의 관리) 관리한다.\n제5조(가산금) 가산금을 받는다.",
        );
        let real = doc(
            "전주시 주차장 조례\n제1조(목적) 목적.\n제3조(주차요금) 요금.\n제4조(가산금) 가산금.\n제7조(주차요금 감면) 국가유공자는 주차요금을 감면한다.\n제8조(관리) 관리.",
        );
        let moto = doc(
            "전주시 이륜자동차 주차장 설치 및 관리 조례\n제1조(목적) 목적.\n제2조(정의) 정의.\n제3조(이륜자동차 주차구획) 구획.\n제4조(설치기준) 기준.",
        );
        let hit = |seq: &str, title: &str| Hit {
            seq: seq.into(),
            area: "전북특별자치도 전주시".into(),
            title: title.into(),
            kind: "조례".into(),
            number: String::new(),
            date: String::new(),
        };
        let hits = vec![
            hit("1", &real.title),
            hit("2", &moto.title),
            Hit {
                kind: "규칙".into(),
                ..hit("3", "전주시 주차장 조례 시행규칙")
            },
        ];
        let c = candidates(
            &hits,
            &base.title,
            "강원특별자치도 강릉시",
            "조례",
            "전북특별자치도 전주시",
        );
        assert_eq!(
            c.iter().map(|x| x.1.seq.as_str()).collect::<Vec<_>>(),
            vec!["2", "1"],
            "{c:?}"
        );
        let base_arts = arts(&base);
        let target = base_arts[2].clone();
        let docs: Vec<(f64, Hit, Doc)> = c
            .iter()
            .map(|(s, h)| {
                (
                    *s,
                    (*h).clone(),
                    if h.seq == "1" {
                        real.clone()
                    } else {
                        moto.clone()
                    },
                )
            })
            .collect();
        let f = pick(&base_arts, &target, &docs).unwrap();
        assert_eq!(f.seq, "1");
        assert_eq!(f.articles.len(), 2);
        assert_eq!(f.articles[0].1.label, "제7조");
        assert!(
            pick(&base_arts, &target, &docs[..1]).is_none(),
            "이륜자동차 주차장 조례만 있으면 기준 밑"
        );
        assert!(
            candidates(
                &hits,
                &base.title,
                "전주시",
                "조례",
                "전북특별자치도 전주시"
            )
            .is_empty(),
            "우리 자치단체 것"
        );
        assert!(
            same_area("경상북도 봉화군", "봉화군")
                && !same_area("부산광역시 중구", "서울특별시 중구")
                && same_area("서울특별시 중구", "서울특별시 중구")
        );
        assert_eq!(dice("", ""), 0.0);
    }

    /// 실제 누리집. `cargo test -p ordinance-core live_similar -- --ignored`
    /// 강릉 「주차요금의 감면」 → 봉화군 주차장 조례 제5조(주차요금의 감면 등).
    #[test]
    #[ignore]
    fn live_similar() {
        let base = fetch_seq("1969911", "1").unwrap().project.current;
        let no = arts(&base)
            .into_iter()
            .find(|a| a.title == "주차요금의 감면")
            .unwrap()
            .number;
        let r = find(
            &base,
            "강원특별자치도 강릉시",
            "조례",
            no,
            &["경상북도 봉화군".into()],
            "1",
        )
        .unwrap();
        let f = r[0].found.as_ref().unwrap();
        assert_eq!(f.title, "봉화군 주차장 조례");
        assert_eq!(f.articles[0].1.label, "제5조");
    }

    #[test]
    fn deleted_article_dropped() {
        let d = doc(
            "가 조례\n제1조(목적) 목적.\n제2조 삭제 <2020. 1. 1.>\n제3조(요금) ① 요금을 받는다.\n② 감면한다.",
        );
        let a = arts(&d);
        assert_eq!(
            a.iter().map(|x| x.label.as_str()).collect::<Vec<_>>(),
            vec!["제1조", "제3조"]
        );
        assert!(
            a[1].text.contains("요금을 받는다") && a[1].text.contains("감면한다"),
            "{:?}",
            a[1]
        );
    }
}
