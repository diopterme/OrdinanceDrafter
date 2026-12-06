//! 국가법령정보센터 화면으로 법령(법률ㆍ시행령ㆍ시행규칙)의 조 목록 받기(인증키 없음).
//! 조례가 가리킨 다른 법령의 조가 지금도 있는지 보는 데만 쓴다(`check::cites`).
//!
//! 한글 주소 `/법령/{이름}` 화면에서 일련번호ㆍ시행일을 읽고, 본문 조각 `lsInfoR.do`의 조 머리 문단을 읽는다.
//! 화면용 주소라 공개 안내가 없다. 막히거나 모양이 바뀌면 「확인 못 함」으로 알린다.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use super::api::ApiError;
use super::text::typed_units;
use super::web::{SITE, TITLE, encode, get_text, plain};
use super::xml::ImportError;
use crate::model::{Kind, Num};

static LSI_SEQ: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"id="lsiSeq" value="(\d+)""#).unwrap());
static EF_YD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"name="efYd" value="(\d{8})""#).unwrap());
/// 본문 문단. 조 머리는 `pty1_p4`, 항ㆍ호ㆍ목은 그 밖의 `pty…`.
static PARA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?s)<p class="(pty[^"]*)"[^>]*>(.*?)</p>"#).unwrap());

#[derive(Clone, Debug, PartialEq)]
pub struct Article {
    pub title: Option<String>,
    pub deleted: bool,
    /// 조 글(머리 문단과 항ㆍ호 문단). 인용한 조문 보기에 쓴다.
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Statute {
    /// 화면에 나온 법령 이름. 찾은 이름과 다르면 이름이 바뀐 것이다.
    pub name: String,
    pub articles: HashMap<Num, Article>,
}

/// 본문 조각에서 조 목록. 부칙(제1조부터 다시)이 나오면 멈춘다.
pub fn read(html: &str) -> Option<Statute> {
    // 제목 뒤 「( 약칭: 친환경자동차법 )」은 이름이 아니다.
    let title = plain(&TITLE.captures(html)?[1]);
    let name = title
        .split("( 약칭")
        .next()
        .unwrap_or(&title)
        .trim()
        .to_string();
    let mut articles: HashMap<Num, Article> = HashMap::new();
    let mut last = Num::default();
    let mut at: Option<Num> = None;
    for c in PARA.captures_iter(html) {
        let text = plain(&c[2]);
        // 부칙 머리(「부 칙 <법률 제5359호, …>」)부터는 본문이 아니다.
        if super::text::is_addendum_head(&text) {
            break;
        }
        if &c[1] != "pty1_p4" {
            // 조 머리 뒤 항ㆍ호 문단은 그 조 글에 잇는다. 장ㆍ절 제목(조 머리 아님)은 다음 조 전까지 붙지 않게 끊는다.
            if let Some(a) = at
                .and_then(|n| articles.get_mut(&n))
                .filter(|_| !text.is_empty())
            {
                a.lines.push(text);
            }
            continue;
        }
        let Some((Kind::Jo, num, rest)) = typed_units(&text).into_iter().next() else {
            at = None;
            continue;
        };
        if num <= last {
            break;
        }
        last = num;
        at = Some(num);
        let title = text
            .split_once('(')
            .and_then(|(_, t)| t.split_once(')'))
            .map(|(t, _)| t.to_string());
        articles.insert(
            num,
            Article {
                title: title.filter(|_| !rest.starts_with("삭제")),
                deleted: rest.trim_start().starts_with("삭제"),
                lines: vec![text],
            },
        );
    }
    (!articles.is_empty()).then_some(Statute { name, articles })
}

/// 이름으로 받기. 그 이름의 법령 화면이 없으면 Ok(None).
// ponytail: 법령 화면이 아닌 첫 쪽(없는 이름, 막힌 쪽)은 아직 가리지 못해 모두 None이다. 없는 이름일 때의 쪽 모양을 받아 보면 나눈다.
pub fn fetch(name: &str) -> Result<Option<Statute>, ApiError> {
    let page = get_text(&format!(
        "{SITE}/{}/{}",
        encode("법령"),
        encode(name.trim())
    ))?;
    let (Some(seq), Some(ef)) = (LSI_SEQ.captures(&page), EF_YD.captures(&page)) else {
        return Ok(None);
    };
    let body = get_text(&format!(
        "{SITE}/LSW/lsInfoR.do?lsiSeq={}&efYd={}",
        &seq[1], &ef[1]
    ))?;
    read_found(&body).map(Some)
}

/// 법령 화면을 찾은 뒤의 본문 조각. 조를 하나도 못 읽으면 쪽 모양이 바뀌었거나 막힌 것이다: 「없음」이 아니라 오류.
fn read_found(body: &str) -> Result<Statute, ApiError> {
    read(body).ok_or_else(|| {
        ApiError::Import(ImportError::NotLaw(plain(body).chars().take(80).collect()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreadable_body_is_an_error_not_absent() {
        assert!(matches!(
            read_found("<html>잠시 후 다시 시도해 주세요</html>"),
            Err(ApiError::Import(ImportError::NotLaw(_)))
        ));
        assert!(
            read_found("<h2>주차장법</h2><p class=\"pty1_p4\">제1조(목적) 목적이다.</p>").is_ok()
        );
    }

    #[test]
    fn short_name_is_not_part_of_name() {
        let s = read("<h2> 환경친화적 자동차의 개발 및 보급 촉진에 관한 법률 ( 약칭: 친환경자동차법 ) </h2><p class=\"pty1_p4\">제1조(목적) 목적이다.</p>").unwrap();
        assert_eq!(s.name, "환경친화적 자동차의 개발 및 보급 촉진에 관한 법률");
    }

    /// 조 글은 머리 문단과 그 아래 항 문단. 부칙 머리부터는 붙이지 않는다(노인복지법 화면 모양).
    #[test]
    fn article_lines_stop_at_addenda() {
        let html = "<h2>노인복지법</h2>\
<p class=\"pty1_p4\">제4조의2(안전사고 예방) ① 국가는 시책을 수립한다.</p><p class=\"pty1_de2_1\">② 필요한 사항은 대통령령으로 정한다.</p>\
<p class=\"pty1_p4\">제62조 삭제 &lt;2015. 1. 28.&gt;</p><p class=\"pty3\">부 칙 &lt;법률 제5359호, 1997. 8. 22.&gt;</p><p class=\"pty3_dep1\">①(시행일) 이 법은 시행한다.</p>";
        let s = read(html).unwrap();
        assert_eq!(
            s.articles[&Num::new(4, 2)].lines,
            [
                "제4조의2(안전사고 예방) ① 국가는 시책을 수립한다.",
                "② 필요한 사항은 대통령령으로 정한다."
            ]
        );
        assert_eq!(
            s.articles[&Num::new(62, 0)].lines,
            ["제62조 삭제 <2015. 1. 28.>"]
        );
    }

    #[test]
    fn reads_articles_of_parking_act() {
        let s = read(include_str!("testdata/law_parking_act.html")).unwrap();
        assert_eq!(s.name, "주차장법");
        assert_eq!(s.articles[&Num::new(1, 0)].title.as_deref(), Some("목적"));
        assert_eq!(
            s.articles[&Num::new(4, 2)].title.as_deref(),
            Some("주차환경개선지구 지정ㆍ관리계획")
        );
        assert!(s.articles[&Num::new(16, 0)].deleted);
        assert!(!s.articles[&Num::new(17, 0)].deleted);
        // 부칙의 제1조(시행일)는 본문 제1조를 덮지 않는다.
        assert_eq!(s.articles[&Num::new(1, 0)].title.as_deref(), Some("목적"));
    }
}
