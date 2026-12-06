//! 국가법령정보센터 화면으로 조례ㆍ규칙 받기(인증키 없음). `docs/ordinance-direction.md` 1절 「현행 조례 가져오기」.
//!
//! 한글 주소 `/자치법규/{이름}` 화면에서 일련번호를 읽고, 본문 조각 `ordinInfoR.do`를 받아 줄로 푼 뒤
//! 텍스트 파일 해석기(`text::read_text_file`)에 넣는다. 별표ㆍ서식은 같은 조각의 내려받기 주소로 받는다.
//! 화면용 주소라 공개 안내가 없다. 막히거나 모양이 바뀌면 텍스트 파일 넣기로 한다.

use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;

use super::api::ApiError;
use super::text::{read_text_file, split_history};
use super::xml::{Attachment, ImportError, Imported, ymd};
use crate::model::*;

pub(super) const SITE: &str = "https://www.law.go.kr";
pub(super) const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;
/// 일반 브라우저처럼 보이게만 한다. 개인 정보는 넣지 않는다.
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130 Safari/537.36";

/// 따옴표 안의 `>`까지 건너뛰는 태그(견본: `alt="부칙 <1997. 5. 16. 조례 제384호>"`).
static TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<(?:[^>"']|"[^"]*"|'[^']*')*>"#).unwrap());
static PARA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<p class="(pty[^"]*)"(?:[^>"']|"[^"]*"|'[^']*')*>(.*?)</p>|<p class="gtit"[^>]*>(.*?)</p>"#).unwrap()
});
pub(super) static TITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<h2>(.*?)</h2>").unwrap());
static SUBTITLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?s)<div class="subtit1">(.*?)</div>"#).unwrap());
static SEQ: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"id="ordinSeq"[^>]*?value="(\d+)""#).unwrap());
static ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"id="ordinId"[^>]*?value="(\d+)""#).unwrap());
/// 검색 목록 한 줄: 번호ㆍ지역ㆍ(일련번호, 이름)ㆍ종류ㆍ공포번호ㆍ공포일.
static ROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<td class="mBot">(.*?)</td>\s*<td class="tit">\s*<a [^>]*ordinInfPop\('(\d+)'[^>]*>(.*?)</a>\s*</td>\s*<td[^>]*>(.*?)</td>\s*<td[^>]*>(.*?)</td>\s*<td>(.*?)</td>"#).unwrap()
});
static TOTAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<p class="total">총 <span>([\d,]+)</span>"#).unwrap());
static DATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d{4}\s*\.\s*\d{1,2}\s*\.\s*\d{1,2}").unwrap());
/// 「[경상북도봉화군조례 제3495호, 2024. 12. 16., 제정]」의 종류와 번호.
static PROMULGATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(조례|규칙|훈령|예규|고시)\s*제\s*(\d+)\s*호").unwrap());
static DOWNLOAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"href="(flDownload\.do[^"]*)""#).unwrap());
/// 「별표 3의2」, 「별지 제2호의3 서식」, 그리고 붙은 번호 「별표 3-1」(가지번호로 읽는다. 아니면 「별표 3」이 여럿 생긴다).
static ANNEX_NO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+)\s*(?:호)?\s*(?:(?:의|-)\s*(\d+))?").unwrap());

/// 글자 그대로가 아닌 바이트는 `%XX`로.
pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// 조례 이름으로 여는 한글 주소. 띄어쓰기는 있어도 없어도 된다.
pub fn page_url(name: &str) -> String {
    format!("{SITE}/{}/{}", encode("자치법규"), encode(name.trim()))
}

/// 한글 주소 화면에서 (일련번호, 자치법규ID). 찾지 못한 이름이면 None.
pub fn ids(page: &str) -> Option<(String, String)> {
    Some((
        SEQ.captures(page)?[1].to_string(),
        ID.captures(page)?[1].to_string(),
    ))
}

/// 이름 일부로 찾는 검색 화면(첫 쪽 50건만).
pub fn search_url(query: &str) -> String {
    format!(
        "{SITE}/LSW/ordinSc.do?menuId=3&subMenuId=27&tabMenuId=139&outmax=50&query={}",
        encode(query.trim())
    )
}

/// 검색 목록에서 고를 한 줄.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub seq: String,
    pub area: String,
    pub title: String,
    pub kind: String,
    pub number: String,
    /// yyyyMMdd
    pub date: String,
}

/// 검색 화면에서 (전체 건수, 첫 쪽 목록).
pub fn read_list(html: &str) -> (usize, Vec<Hit>) {
    let hits: Vec<Hit> = ROW
        .captures_iter(html)
        .map(|c| Hit {
            area: plain(&c[1]),
            seq: c[2].to_string(),
            title: plain(&c[3]),
            kind: plain(&c[4]),
            number: plain(&c[5]),
            date: DATE
                .find(&plain(&c[6]))
                .map(|m| ymd(m.as_str()))
                .unwrap_or_default(),
        })
        .collect();
    let total = TOTAL
        .captures(html)
        .and_then(|c| c[1].replace(',', "").parse().ok())
        .unwrap_or(hits.len());
    (total, hits)
}

pub fn body_url(seq: &str, id: &str) -> String {
    format!("{SITE}/LSW/ordinInfoR.do?ordinSeq={seq}&ordinId={id}")
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest
            .char_indices()
            .take(10)
            .find(|&(_, c)| c == ';')
            .map(|(k, _)| k)
        else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            _ => name
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// 태그를 지우고 빈칸을 하나로.
pub(super) fn plain(html: &str) -> String {
    // 태그 자리는 빈칸 없이 지운다: 「<a>제3조</a>에서」→「제3조에서」.
    decode_entities(&TAG.replace_all(html, ""))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let a = s.find(start)? + start.len();
    let b = s[a..].find(end)? + a;
    Some(&s[a..b])
}

/// 「별표」ㆍ「별지」ㆍ「…서식」 말로 별표 종류를 가린다.
pub(crate) fn annex_kind(head: &str) -> AnnexKind {
    if head.contains("서식") {
        AnnexKind::Seosik
    } else if head.contains("별지") {
        AnnexKind::Byeolji
    } else {
        AnnexKind::Byeolpyo
    }
}

/// 「[별지 제1호 서식] 신청서」, 「<별표1> 요금표(제4조제1항 관련)」, 「<별지 제2호 서식> 사용증 <신설 2009.12.31>」.
pub(crate) fn annex_of(label: &str) -> Option<(AnnexKind, Num, String)> {
    let (open, close) = match label.chars().next()? {
        '[' => ('[', ']'),
        '<' => ('<', '>'),
        _ => return None,
    };
    let end = label.find(close)?;
    let head = &label[open.len_utf8()..end];
    if !head.starts_with("별표") && !head.starts_with("별지") {
        return None;
    }
    let kind = annex_kind(head);
    let number = ANNEX_NO
        .captures(head)
        .map(|c| super::text::num(c.get(1), c.get(2)))
        .unwrap_or_default();
    let (title, _) = split_history(label[end + close.len_utf8()..].trim());
    Some((kind, number, title.trim().to_string()))
}

fn read_annexes(area: &str, next_id: &mut NodeId) -> (Vec<Annex>, Vec<Attachment>) {
    let mut annexes = Vec::new();
    let mut files = Vec::new();
    // 별표 하나는 `<a class="blu" …>이름</a>` 다음 내려받기 주소.
    for piece in area.split(r#"<a class="blu""#).skip(1) {
        let Some(label) = piece.find('>').and_then(|s| {
            piece[s + 1..]
                .find("</a>")
                .map(|e| plain(&piece[s + 1..s + 1 + e]))
        }) else {
            continue;
        };
        let Some((kind, number, title)) = annex_of(&label) else {
            continue;
        };
        let id = *next_id;
        *next_id += 1;
        if let Some(c) = DOWNLOAD.captures(piece) {
            // 확장자는 받은 뒤 내용으로 정한다(`download`). 견본에 .hwp와 .hwpx가 섞여 있다.
            files.push(Attachment {
                annex_id: id,
                url: format!("{SITE}/LSW/{}", decode_entities(&c[1])),
                file_name: label,
            });
        }
        annexes.push(Annex {
            id,
            kind,
            number,
            title,
            text: String::new(),
            file: None,
            deleted: false,
            content: None,
        });
    }
    (annexes, files)
}

/// 본문 영역의 문단들. 조 문단이 줄 중간에서 끊겨 다음 문단(`pty3_dep1`)으로 이어 오면
/// (「…의회사」+「무국의 사무분장…」, 금천구 의회사무국 사무분장 규칙) 한 문단으로 붙인다.
fn body_lines(area: &str) -> Vec<String> {
    let addenda_at = area.find("<!-- 부칙 영역 -->").unwrap_or(area.len());
    let mut lines: Vec<String> = Vec::new();
    let mut prev_class = "";
    for c in PARA.captures_iter(area) {
        let class = c.get(1).map_or("", |m| m.as_str());
        let text = plain(c.get(2).or(c.get(3)).map_or("", |m| m.as_str()));
        if text.is_empty() {
            continue;
        }
        let before_addenda = c.get(0).is_some_and(|m| m.start() < addenda_at);
        match lines.last_mut() {
            Some(last) if before_addenda && class == "pty3_dep1" && prev_class == "pty1_p2" => {
                // ponytail: 끊긴 자리의 빈칸은 원문에 없다. 조사로 끝나면 낱말 끝으로 보고 빈칸을 둔다(「제6조의」+「규정에」).
                if last.ends_with([
                    '의', '은', '는', '이', '가', '을', '를', '에', '와', '과', '로', '고', '며',
                    '서', '」', ')', ',',
                ]) {
                    last.push(' ');
                }
                last.push_str(&text);
            }
            _ => lines.push(text),
        }
        prev_class = class;
    }
    lines
}

/// 본문 조각(`ordinInfoR.do`) 하나를 현행 문서로. 개정안은 현행 복사본, 작업 종류는 일부개정으로 시작한다.
pub fn read_page(
    html: &str,
    seq: &str,
    id: &str,
    fetched_at: &str,
) -> Result<Imported, ImportError> {
    let title = TITLE
        .captures(html)
        .map(|c| plain(&c[1]))
        .filter(|t| !t.is_empty());
    let Some(title) = title else {
        return Err(ImportError::NotLaw(plain(html).chars().take(80).collect()));
    };
    let sub = SUBTITLE
        .captures(html)
        .map(|c| plain(&c[1]))
        .unwrap_or_default();
    let promulgation = PROMULGATION.captures(&sub);
    // 공포 번호 줄이 없는 화면도 있다(강남구의회 사무국 규칙): 그때는 이름 끝말로.
    let by_name = if title.ends_with("규칙") {
        "규칙"
    } else {
        "조례"
    };
    let kind = promulgation
        .as_ref()
        .map_or(by_name, |c| c.get(1).map_or(by_name, |m| m.as_str()))
        .to_string();
    let dates: Vec<String> = DATE.find_iter(&sub).map(|m| ymd(m.as_str())).collect();

    // 조문 영역 다음이 부칙 영역, 그다음이 별표. 영역 표시가 없으면 전체에서 찾는다.
    let body_area = between(html, "<!-- 조 표시 영역 -->", "<!-- 부칙 영역 끝 -->").unwrap_or(html);
    let lines = body_lines(body_area);
    let text = std::iter::once(title.clone())
        .chain(lines)
        .collect::<Vec<_>>()
        .join("\n");
    let mut next_id: NodeId = 1;
    let mut current = read_text_file(&text, &mut next_id);
    current.title = title.clone();
    let annex_area = html.find("<!-- 별표 -->").map_or("", |i| &html[i..]);
    let (annexes, attachments) = read_annexes(annex_area, &mut next_id);
    current.annexes = annexes;

    let source = Source {
        target: ApiTarget::Ordin,
        law_id: id.to_string(),
        serial: seq.to_string(),
        effective_date: dates.first().cloned().unwrap_or_default(),
        promulgation_no: promulgation
            .as_ref()
            .map(|c| c[2].to_string())
            .unwrap_or_default(),
        promulgation_date: dates.get(1).cloned().unwrap_or_default(),
        fetched_at: fetched_at.to_string(),
    };
    let mut project = Project::new(
        WorkKind::Partial,
        LawKind::Local(kind),
        title,
        current.clone(),
        current,
        next_id,
    );
    project.meta.source = Some(source);
    Ok(Imported {
        project,
        attachments,
    })
}

/// 인증서 확인은 운영체제에 맡긴다. 관공서 망의 보안 장비(SSL 검사)는 자기 인증서로 바꿔 내미는데,
/// 그 인증서는 운영체제에만 등록되어 있다.
pub(super) fn tls() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build()
}

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent(USER_AGENT)
        .tls_config(tls())
        .build()
        .new_agent()
});

/// 화면 한 쪽을 글로 받기.
pub(super) fn get_text(url: &str) -> Result<String, ApiError> {
    Ok(AGENT.get(url).call()?.body_mut().read_to_string()?)
}

/// 조례 이름으로 받기. 이름을 못 찾으면 `ApiError::Import(NotLaw)`.
pub fn fetch(name: &str, fetched_at: &str) -> Result<Imported, ApiError> {
    let page = get_text(&page_url(name))?;
    let Some((seq, id)) = ids(&page) else {
        return Err(ApiError::Import(ImportError::NotLaw(format!(
            "「{}」을 국가법령정보센터에서 찾지 못했습니다. 이름을 확인하거나 텍스트 파일로 넣어 주세요",
            name.trim()
        ))));
    };
    let html = get_text(&body_url(&seq, &id))?;
    read_page(&html, &seq, &id, fetched_at).map_err(ApiError::Import)
}

/// 이름 일부로 찾기: (전체 건수, 첫 쪽 목록).
pub fn search(query: &str) -> Result<(usize, Vec<Hit>), ApiError> {
    let html = get_text(&search_url(query))?;
    Ok(read_list(&html))
}

/// 검색 목록에서 고른 조례 받기(일련번호만으로 본문 조각이 온다).
pub fn fetch_seq(seq: &str, fetched_at: &str) -> Result<Imported, ApiError> {
    if seq.is_empty() || !seq.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ApiError::Import(ImportError::NotLaw(format!(
            "일련번호가 숫자가 아닙니다: {seq}"
        ))));
    }
    let html = get_text(&format!("{SITE}/LSW/ordinInfoR.do?ordinSeq={seq}"))?;
    let id = ID
        .captures(&html)
        .map(|c| c[1].to_string())
        .unwrap_or_default();
    read_page(&html, seq, &id, fetched_at).map_err(ApiError::Import)
}

/// 받은 파일 앞머리로 확장자: 압축(PK)은 hwpx, 옛 복합 문서는 hwp, 그 밖은 pdf.
fn ext_of(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"PK") {
        "hwpx"
    } else if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        "hwp"
    } else {
        "pdf"
    }
}

/// 별표ㆍ서식 원본 파일 받기: (확장자 붙인 파일 이름, 내용).
pub fn download(a: &Attachment) -> Result<(String, Vec<u8>), ApiError> {
    let bytes = AGENT
        .get(&a.url)
        .call()?
        .body_mut()
        .with_config()
        .limit(MAX_FILE_BYTES)
        .read_to_vec()?;
    // 이름은 받은 글(별표 제목ㆍAPI 파일 이름)이라 그대로 디스크에 쓰면 안 된다.
    Ok((
        crate::file::safe_file_name(&format!("{}.{}", a.file_name, ext_of(&bytes))),
        bytes,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ELDER: &str = include_str!("testdata/ordin_bonghwa_elder.html");
    const PARKING: &str = include_str!("testdata/ordin_guro_parking.html");
    const SEARCH: &str = include_str!("testdata/ordin_search_elder.html");

    /// 「노인건강증진비 지원 조례」 검색(2026-11-27 받음): 4건.
    #[test]
    fn search_list() {
        assert!(
            search_url(" 노인 조례 ").ends_with("&query=%EB%85%B8%EC%9D%B8%20%EC%A1%B0%EB%A1%80")
        );
        let (total, hits) = read_list(SEARCH);
        assert_eq!((total, hits.len()), (4, 4));
        let h = &hits[0];
        assert_eq!(
            (h.seq.as_str(), h.area.as_str(), h.title.as_str()),
            (
                "1992585",
                "경상북도 봉화군",
                "봉화군 노인건강증진비 지원 조례"
            )
        );
        assert_eq!(
            (h.kind.as_str(), h.number.as_str(), h.date.as_str()),
            ("조례", "제3495호", "20241216")
        );
        assert_eq!(hits[1].title, "봉화군 노인건강증진비 지원 조례 규칙");
        assert_eq!(hits[3].area, "전북특별자치도 정읍시");
        assert_eq!(read_list("<p>없음</p>"), (0, vec![]));
    }

    fn jo_count(d: &Doc) -> usize {
        let mut n = 0;
        walk(&d.body, &mut |x, _| n += usize::from(x.kind == Kind::Jo));
        n
    }

    #[test]
    fn urls() {
        assert_eq!(
            page_url(" 봉화군 조례 "),
            "https://www.law.go.kr/%EC%9E%90%EC%B9%98%EB%B2%95%EA%B7%9C/%EB%B4%89%ED%99%94%EA%B5%B0%20%EC%A1%B0%EB%A1%80"
        );
        assert_eq!(
            ids(
                r#"<input type="hidden" id="ordinSeq" value="1992585" /> <input type="hidden" id="ordinId" value="2248636" />"#
            ),
            Some(("1992585".into(), "2248636".into()))
        );
        assert_eq!(ids("<title>한글주소</title>"), None);
        assert_eq!(
            ids(
                r#"<input type="hidden" id="ordinSeq" name="ordinSeq" value="1" /><input type="hidden" id="ordinId" name="ordinId" value="2" />"#
            ),
            Some(("1".into(), "2".into()))
        );
    }

    /// 봉화군 노인건강증진비 지원 조례(2026-11-26 받음): 14조, 부칙 1, 별지 서식 6.
    #[test]
    fn bonghwa_elder() {
        let im = read_page(ELDER, "1992585", "2248636", "1").unwrap();
        let p = &im.project;
        assert_eq!(p.current.title, "봉화군 노인건강증진비 지원 조례");
        assert_eq!(p.meta.law_kind, LawKind::Local("조례".into()));
        let s = p.meta.source.as_ref().unwrap();
        assert_eq!(
            (
                s.effective_date.as_str(),
                s.promulgation_no.as_str(),
                s.promulgation_date.as_str()
            ),
            ("20250101", "3495", "20241216")
        );
        assert_eq!(jo_count(&p.current), 14);
        let jo4 = &p.current.body[3];
        let mut hos = Vec::new();
        walk(std::slice::from_ref(jo4), &mut |x, _| {
            if x.kind == Kind::Ho {
                hos.push(x.text.clone())
            }
        });
        assert_eq!(hos.len(), 4, "{jo4:?}");
        assert_eq!(
            hos[0],
            "지원기준일은 제3조에서 정한 연령이 도래하는 날이 속하는 달부터 한다."
        );
        let jo5 = &p.current.body[4];
        assert_eq!(
            jo5.children.iter().filter(|c| c.kind == Kind::Hang).count(),
            3,
            "{jo5:?}"
        );
        assert_eq!(p.current.addenda.len(), 1);
        let h = p.current.addenda[0].header.as_ref().unwrap();
        assert_eq!(
            (h.promulgation_no.as_str(), h.promulgation_date.as_str()),
            ("제3495호", "20241216")
        );
        assert_eq!(p.current.annexes.len(), 6);
        assert!(
            p.current
                .annexes
                .iter()
                .all(|a| a.kind == AnnexKind::Seosik)
        );
        assert_eq!(p.current.annexes[0].number, Num::new(1, 0));
        assert_eq!(
            p.current.annexes[0].title,
            "노인건강증진비 복지이용권 카드 발급 신청서"
        );
        assert_eq!(im.attachments.len(), 6);
        assert!(
            im.attachments[0].url.starts_with(
                "https://www.law.go.kr/LSW/flDownload.do?gubun=&flSeq=154156767&flNm="
            ),
            "{}",
            im.attachments[0].url
        );
    }

    /// 서울특별시 구로구 주차장 설치 및 관리 조례: 장, 지난 부칙 여럿(머리 「부 칙 <…>」), 별표와 별지.
    #[test]
    fn guro_parking() {
        let im = read_page(PARKING, "2081129", "2074462", "1").unwrap();
        let d = &im.project.current;
        assert_eq!(d.body[0].kind, Kind::Jang);
        assert!(jo_count(d) > 20);
        assert!(d.addenda.len() > 10, "{}", d.addenda.len());
        let h = d.addenda[0].header.as_ref().unwrap();
        assert_eq!(
            (h.promulgation_no.as_str(), h.promulgation_date.as_str()),
            ("제384호", "19970516")
        );
        let last = d.addenda.last().unwrap().header.as_ref().unwrap();
        assert_eq!(
            (
                last.promulgation_no.as_str(),
                last.promulgation_date.as_str()
            ),
            ("제1949호", "20250925")
        );
        let kinds: Vec<(AnnexKind, u32)> =
            d.annexes.iter().map(|a| (a.kind, a.number.main)).collect();
        assert_eq!(
            &kinds[..4],
            &[
                (AnnexKind::Byeolpyo, 1),
                (AnnexKind::Byeolpyo, 2),
                (AnnexKind::Byeolpyo, 3),
                (AnnexKind::Seosik, 1)
            ]
        );
        assert_eq!(
            d.annexes[1].title,
            "주택가도로 주차구획별 주차요금(제9조 관련)"
        );
        // 본문에 부칙 글이 섞이지 않는다.
        let mut texts = Vec::new();
        walk(&d.body, &mut |x, _| texts.push(x.text.clone()));
        assert!(
            !texts
                .iter()
                .any(|t| t.contains("이 조례는 공포한 날부터 시행한다")),
            "부칙이 본문에 섞임"
        );
    }

    /// 실제 누리집. `cargo test -p ordinance-core live_fetch -- --ignored`
    #[test]
    #[ignore]
    fn live_fetch() {
        let im = fetch("봉화군 노인건강증진비 지원 조례", "1").unwrap();
        assert_eq!(im.project.current.title, "봉화군 노인건강증진비 지원 조례");
        assert!(jo_count(&im.project.current) >= 14);
        let (name, bytes) = download(&im.attachments[0]).unwrap();
        assert!(bytes.len() > 1000, "{}", bytes.len());
        assert_eq!(
            name,
            "[별지 제1호 서식] 노인건강증진비 복지이용권 카드 발급 신청서.hwp"
        );
        assert!(matches!(
            fetch("봉화군없는조례이름", "1"),
            Err(ApiError::Import(ImportError::NotLaw(_)))
        ));
    }

    /// 같은 조례를 공식 창구(인증키, 2026-11-27 받음)로 받아도 검색 화면으로 받은 것과 같다.
    #[test]
    fn api_matches_page() {
        // 원문의 겹 빈칸은 검색 화면에서만 하나로 줄어든다.
        let xml =
            include_str!("testdata/ordin_api_bonghwa_elder.xml").replace("및  카드", "및 카드");
        let api = super::super::xml::read_body(&xml, &Default::default()).unwrap();
        let page = read_page(ELDER, "1992585", "2248636", "1").unwrap();
        assert_eq!(api.project.current, page.project.current);
        let names = |im: &Imported| {
            im.attachments
                .iter()
                .map(|a| (a.annex_id, a.file_name.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&api), names(&page));
        assert!(
            api.attachments[0]
                .url
                .starts_with("https://www.law.go.kr/flDownload.do?gubun=ELIS&flSeq=154156767"),
            "{}",
            api.attachments[0].url
        );
    }

    #[test]
    fn not_a_page() {
        assert!(matches!(
            read_page("<html><body>오류</body></html>", "1", "1", "1"),
            Err(ImportError::NotLaw(_))
        ));
    }

    #[test]
    fn file_kinds() {
        assert_eq!(ext_of(b"PK\x03\x04"), "hwpx");
        assert_eq!(ext_of(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1]), "hwp");
        assert_eq!(ext_of(b"%PDF-1.7"), "pdf");
    }

    /// 금천구 의회사무국 사무분장 규칙ㆍ부산 서구의회 사무기구 사무분장 규칙(2026-11-28 받음): 제1조 문단이 둘로 끊겨 온다.
    #[test]
    fn split_jo_paragraph_joined() {
        let html = r#"<h2>시험 규칙</h2><!-- 조 표시 영역 -->
<p class="pty1_p2"><span class="bl"><label>제1조(목적)</label></span> 이 규칙은 조례 제7조의 규정에 의하여 의회사</p>
<p class="pty3_dep1">무국의 사무분장에 관하여 규정함을 목적으로 한다. <span class="sfon2">&lt;개정 2021.1.10.&gt;</span>
<!-- 항 표시 end --> </p>
<p class="pty1_p2"><span class="bl"><label>제2조(분장)</label></span> 이 규칙은 조례 제6조의</p>
<p class="pty3_dep1">규정에 의한다.</p>
<p class="pty1_de2">7. 행정사무감사에 관한 사항</p>
<p class="pty3_dep1">8 본회의 지원</p>
<!-- 부칙 영역 --><p class="pty3">부칙</p><p class="pty3_dep1"> 이 규칙은 공포한 날부터 시행한다. </p><!-- 부칙 영역 끝 -->"#;
        let p = read_page(html, "1", "1", "1").unwrap().project;
        let jo = &p.current.body;
        assert_eq!(
            jo[0].children[0].text,
            "이 규칙은 조례 제7조의 규정에 의하여 의회사무국의 사무분장에 관하여 규정함을 목적으로 한다."
        );
        assert_eq!(
            jo[1].children[0].text,
            "이 규칙은 조례 제6조의 규정에 의한다."
        );
        assert_eq!(p.current.addenda.len(), 1);
    }

    /// 고창군 도로무단점용자 과태료 조례 시행규칙(2026-11-28 받음): 「[별표 3-1]」부터 「[별표 3-4]」까지.
    #[test]
    fn dashed_annex_numbers() {
        let n = |l: &str| annex_of(l).map(|(_, n, _)| n);
        assert_eq!(n("[별표 3-1] 과태료징수결정자료부"), Some(Num::new(3, 1)));
        assert_eq!(
            n("[별표 3-4] 과태료처분에대한이의신청서"),
            Some(Num::new(3, 4))
        );
        assert_eq!(n("[별표 3의2] 요금"), Some(Num::new(3, 2)));
        assert_eq!(n("[별지 제2호의3 서식] 신청서"), Some(Num::new(2, 3)));
    }

    #[test]
    fn entities() {
        assert_eq!(
            decode_entities("a&amp;b &lt;c&gt; &#183; &#xB7; &bogus; &"),
            "a&b <c> · · &bogus; &"
        );
    }
}
