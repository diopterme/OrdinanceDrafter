//! 개정 이력(연혁). 국가법령정보센터 연혁 목록 `ordinHstListR.do`와 옛 판 본문(`web::fetch_seq`).
//!
//! 가: 판 목록(언제, 몇 호, 어떻게 고쳤나). 나: 조 하나가 어느 판에서 바뀌었나와 그 전후 글.
//! 조는 번호로 짝짓는다. 전부개정으로 번호가 바뀐 판 사이에서는 다른 조와 짝지어질 수 있다.

use std::sync::LazyLock;

use regex::Regex;

use super::api::ApiError;
use super::web::{SITE, fetch_seq, get_text, plain};
use super::xml::ymd;
use crate::label::label;
use crate::model::{Doc, Kind, Node, Num};

/// 목록 한 줄: `ordinViewOrdinHst('2188585','Y')` … 「1. 봉화군 주차장 조례」 `<div class="subtit1_1">[시행 …][조례 제3605호, 2026. 11. 19., 일부개정]</div>`.
static ROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)ordinViewOrdinHst\('(\d+)'[^>]*>\s*\d+\.\s*([^<]*)<div class="subtit1_1">([^<]*)</div>"#).unwrap()
});
static EFFECTIVE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[시행\s*([\d.\s]+?)\.?\s*\]").unwrap());
/// 「[조례 제3605호, 2026. 11. 19., 일부개정]」
static PROMULGATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[\s*(\S+)\s+제\s*(\d+)\s*호\s*,\s*([\d.\s]+?)\.?\s*,\s*([^\]]+?)\s*\]").unwrap()
});

/// 판 하나.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    /// 그 판 본문을 받는 일련번호.
    pub seq: String,
    pub title: String,
    /// yyyyMMdd. 목록에 없으면 빈 글자(옛 판).
    pub effective: String,
    /// 조례ㆍ규칙.
    pub kind: String,
    /// 공포 번호(숫자만).
    pub number: String,
    /// yyyyMMdd
    pub promulgated: String,
    /// 제정ㆍ일부개정ㆍ전부개정ㆍ타법개정 등.
    pub how: String,
}

pub fn list_url(seq: &str) -> String {
    format!("{SITE}/LSW/ordinHstListR.do?ordinSeq={seq}&gubun=ELIS")
}

/// 연혁 목록 화면에서 판들. 새 판이 앞이다.
pub fn read_list(html: &str) -> Vec<Revision> {
    ROW.captures_iter(html)
        .map(|c| {
            let sub = plain(&c[3]);
            let p = PROMULGATION.captures(&sub);
            let get = |i: usize| {
                p.as_ref()
                    .map(|p| p[i].trim().to_string())
                    .unwrap_or_default()
            };
            Revision {
                seq: c[1].to_string(),
                title: plain(&c[2]),
                effective: EFFECTIVE
                    .captures(&sub)
                    .map(|e| ymd(&e[1]))
                    .unwrap_or_default(),
                kind: get(1),
                number: get(2),
                promulgated: p.as_ref().map(|p| ymd(&p[3])).unwrap_or_default(),
                how: get(4),
            }
        })
        .collect()
}

fn digits(seq: &str) -> Result<(), ApiError> {
    if seq.is_empty() || !seq.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ApiError::Import(super::xml::ImportError::NotLaw(format!(
            "일련번호가 숫자가 아닙니다: {seq}"
        ))));
    }
    Ok(())
}

/// 가: 연혁 목록 받기(한 번).
pub fn fetch_list(seq: &str) -> Result<Vec<Revision>, ApiError> {
    digits(seq)?;
    let html = get_text(&list_url(seq))?;
    Ok(read_list(&html))
}

/// 조 하나의 글: 머리(「제5조(주차요금의 감면 등)」)와 항ㆍ호ㆍ목을 줄마다. 개정 표시(<개정 …>)는 넣지 않는다.
pub fn article_text(jo: &Node) -> String {
    let mut lines = Vec::new();
    fn push(n: &Node, lines: &mut Vec<String>) {
        if n.deleted {
            return;
        }
        let no = n.number.map(|x| label(&n.kind, x)).unwrap_or_default();
        let head = match (&n.kind, &n.title) {
            (Kind::Jo, Some(t)) => format!("{no}({t})"),
            _ => no,
        };
        let line = [head.as_str(), n.text.as_str()]
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
        if !line.is_empty() {
            lines.push(line);
        }
        for c in &n.children {
            push(c, lines);
        }
    }
    push(jo, &mut lines);
    lines.join("\n")
}

/// 본문의 조들(장ㆍ절 안까지): 번호 → 조.
fn articles(d: &Doc) -> Vec<(Num, &Node)> {
    let mut out = Vec::new();
    crate::model::walk(&d.body, &mut |n, _| {
        if n.kind == Kind::Jo
            && !n.deleted
            && let Some(no) = n.number
        {
            out.push((no, n));
        }
    });
    out
}

/// 겹 빈칸ㆍ줄 끝 빈칸만 하나로 본다. 띄어쓰기 고침(「각호」→「각 호」)도 개정이라 빈칸을 다 지우지는 않는다.
fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 바뀐 조 하나: 번호와 전ㆍ후 글. 새로 생긴 조는 전이 None, 없어진 조는 후가 None.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArticleChange {
    pub number: Num,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// 두 판 사이에 바뀐 조.
pub fn changed_articles(old: &Doc, new: &Doc) -> Vec<ArticleChange> {
    let a = articles(old);
    let b = articles(new);
    let text_of = |v: &[(Num, &Node)], no: Num| {
        v.iter()
            .find(|(n, _)| *n == no)
            .map(|(_, j)| article_text(j))
    };
    let mut nums: Vec<Num> = a.iter().chain(&b).map(|(n, _)| *n).collect();
    nums.sort();
    nums.dedup();
    nums.into_iter()
        .filter_map(|no| {
            let (before, after) = (text_of(&a, no), text_of(&b, no));
            let same = match (&before, &after) {
                (Some(x), Some(y)) => collapse_ws(x) == collapse_ws(y),
                _ => false,
            };
            (!same).then_some(ArticleChange {
                number: no,
                before,
                after,
            })
        })
        .collect()
}

/// 나: 조 하나가 바뀐 판들. `versions`는 목록 순서(새 판이 앞)의 (판, 본문).
/// 돌려주는 것: (바뀐 판의 자리, 그 판에서의 변화). 가장 오래된 판은 견줄 앞 판이 없어 넣지 않는다.
pub fn article_history(versions: &[(Revision, Doc)], number: Num) -> Vec<(usize, ArticleChange)> {
    versions
        .windows(2)
        .enumerate()
        .filter_map(|(i, w)| {
            changed_articles(&w[1].1, &w[0].1)
                .into_iter()
                .find(|c| c.number == number)
                .map(|c| (i, c))
        })
        .collect()
}

/// 나: 판마다 본문 받기(판 수만큼 받는다). 하나라도 실패하면 멈추고 알린다.
pub fn fetch_versions(
    list: &[Revision],
    fetched_at: &str,
) -> Result<Vec<(Revision, Doc)>, ApiError> {
    list.iter()
        .map(|r| fetch_seq(&r.seq, fetched_at).map(|im| (r.clone(), im.project.current)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::web::read_page;

    const LIST: &str = include_str!("testdata/ordin_hist_bonghwa_parking.html");
    const V2602: &str = include_str!("testdata/ordin_bonghwa_parking_2602.html");
    const V2611: &str = include_str!("testdata/ordin_bonghwa_parking_2611.html");

    /// 봉화군 주차장 조례 연혁(2026-11-29 받음): 8개 판, 가장 오래된 판은 시행일 없음.
    #[test]
    fn list() {
        let l = read_list(LIST);
        assert_eq!(l.len(), 8);
        assert_eq!(
            l[0],
            Revision {
                seq: "2188585".into(),
                title: "봉화군 주차장 조례".into(),
                effective: "20261119".into(),
                kind: "조례".into(),
                number: "3605".into(),
                promulgated: "20261119".into(),
                how: "일부개정".into(),
            }
        );
        assert_eq!(
            (
                l[1].seq.as_str(),
                l[1].number.as_str(),
                l[1].promulgated.as_str()
            ),
            ("2113331", "3573", "20260223")
        );
        assert_eq!(l[5].how, "전부개정");
        assert_eq!(
            (
                l[7].title.as_str(),
                l[7].effective.as_str(),
                l[7].number.as_str()
            ),
            ("봉화군주차장조례", "", "1543")
        );
        assert_eq!(
            list_url("1"),
            "https://www.law.go.kr/LSW/ordinHstListR.do?ordinSeq=1&gubun=ELIS"
        );
        assert!(read_list("<html></html>").is_empty());
    }

    fn jo_marked(d: &Doc, mark: &str) -> Vec<Num> {
        let mut out = Vec::new();
        for (no, jo) in articles(d) {
            let mut hit = false;
            crate::model::walk(std::slice::from_ref(jo), &mut |n, _| {
                hit |= n.history.iter().any(|h| h.contains(mark))
            });
            if hit {
                out.push(no);
            }
        }
        out
    }

    /// 2026. 2. 23. 판 → 2026. 11. 19. 판: 바뀐 조가 지금 글의 「개정 2026.11.19.」 표시가 붙은 조와 같다.
    #[test]
    fn changed_between_two_versions() {
        let old = read_page(V2602, "2113331", "", "1")
            .unwrap()
            .project
            .current;
        let new = read_page(V2611, "2188585", "", "1")
            .unwrap()
            .project
            .current;
        let ch = changed_articles(&old, &new);
        let nums: Vec<Num> = ch.iter().map(|c| c.number).collect();
        assert_eq!(nums, jo_marked(&new, "2026.11.19"));
        assert_eq!(nums.len(), 11, "{nums:?}");
        let jo5 = ch.iter().find(|c| c.number == Num::new(5, 0)).unwrap();
        assert!(
            jo5.before
                .as_ref()
                .unwrap()
                .starts_with("제5조(주차요금의 감면 등)"),
            "{jo5:?}"
        );
        assert!(jo5.before.as_ref().unwrap().contains("군의 공용차량"));
        assert!(
            jo5.after
                .as_ref()
                .unwrap()
                .contains("지방자치단체 소유의 자동차")
        );
        assert!(changed_articles(&new, &new).is_empty());
    }

    #[test]
    fn history_of_one_article() {
        let l = read_list(LIST);
        let old = read_page(V2602, "2113331", "", "1")
            .unwrap()
            .project
            .current;
        let new = read_page(V2611, "2188585", "", "1")
            .unwrap()
            .project
            .current;
        let versions = vec![(l[0].clone(), new), (l[1].clone(), old)];
        let h = article_history(&versions, Num::new(5, 0));
        assert_eq!(h.len(), 1);
        assert_eq!(versions[h[0].0].0.number, "3605");
        assert!(article_history(&versions, Num::new(1, 0)).is_empty());
    }

    /// 실제 누리집. `cargo test -p ordinance-core live_revisions -- --ignored`
    #[test]
    #[ignore]
    fn live_revisions() {
        let l = fetch_list("2188585").unwrap();
        assert!(l.len() >= 8, "{l:?}");
        let v = fetch_versions(&l[..2], "1").unwrap();
        assert!(!article_history(&v, Num::new(5, 0)).is_empty());
        assert!(fetch_list("a1").is_err());
    }
}
