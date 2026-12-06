//! 국가법령정보 Open API 호출과 원문 보관. `docs/backend-design.md` 2.1.
//!
//! OC(가입 아이디)는 사용자마다 설정에 넣는다. 앱에 공용 값을 넣지 않는다.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use roxmltree::Document;

use super::xml::{ImportError, Imported, Known, read_body};
use crate::model::ApiTarget;

const BASE: &str = "https://www.law.go.kr/DRF";
const PAGE_SIZE: &str = "100";

#[derive(Debug)]
pub enum ApiError {
    NoOc,
    Http(String),
    Import(ImportError),
    Io(std::io::Error),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::NoOc => write!(f, "설정에서 국가법령정보 공동활용 아이디(OC)를 넣어 주세요"),
            ApiError::Http(e) => write!(f, "국가법령정보에 연결하지 못했습니다: {e}"),
            ApiError::Import(e) => write!(f, "{e}"),
            ApiError::Io(e) => write!(f, "받은 원문을 보관하지 못했습니다: {e}"),
        }
    }
}

impl std::error::Error for ApiError {}

impl From<ureq::Error> for ApiError {
    fn from(e: ureq::Error) -> Self {
        Self::Http(e.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchItem {
    pub target: ApiTarget,
    pub law_id: String,
    /// 법령은 MST, 행정규칙·자치법규는 일련번호.
    pub serial: String,
    pub name: String,
    pub kind: String,
    pub effective_date: String,
    pub promulgation_date: String,
    pub promulgation_no: String,
    pub ministry: String,
}

fn target_str(t: ApiTarget) -> &'static str {
    match t {
        ApiTarget::Eflaw => "eflaw",
        ApiTarget::Admrul => "admrul",
        ApiTarget::Ordin => "ordin",
    }
}

pub(crate) fn search_params<'a>(
    oc: &'a str,
    target: ApiTarget,
    query: &'a str,
) -> Vec<(&'static str, &'a str)> {
    vec![
        ("OC", oc),
        ("target", target_str(target)),
        ("type", "XML"),
        ("query", query),
        ("display", PAGE_SIZE),
    ]
}

pub(crate) fn body_params<'a>(oc: &'a str, item: &'a SearchItem) -> Vec<(&'static str, &'a str)> {
    let mut p = vec![
        ("OC", oc),
        ("target", target_str(item.target)),
        ("type", "XML"),
    ];
    match item.target {
        ApiTarget::Eflaw => p.extend([
            ("MST", item.serial.as_str()),
            ("efYd", item.effective_date.as_str()),
        ]),
        ApiTarget::Admrul => p.push(("ID", item.serial.as_str())),
        ApiTarget::Ordin => p.push(("MST", item.serial.as_str())),
    }
    p
}

fn child(n: roxmltree::Node, names: &[&str]) -> String {
    names
        .iter()
        .find_map(|k| n.children().find(|c| c.has_tag_name(*k)))
        .map(|c| {
            c.descendants()
                .filter(|d| d.is_text())
                .filter_map(|d| d.text())
                .collect::<String>()
                .trim()
                .to_string()
        })
        .unwrap_or_default()
}

/// 검색 답에서 항목을 뽑는다. 항목 요소 이름 대신 「…ID」 자식이 있는 요소를 항목으로 본다.
pub(crate) fn parse_search(xml: &str, target: ApiTarget) -> Result<Vec<SearchItem>, ImportError> {
    let doc = Document::parse(xml).map_err(ImportError::Xml)?;
    let id_tag = match target {
        ApiTarget::Eflaw => "법령ID",
        ApiTarget::Admrul => "행정규칙ID",
        ApiTarget::Ordin => "자치법규ID",
    };
    let root = doc.root_element();
    // 키가 틀리거나 등록이 안 되면 목록 대신 「사용자 정보 검증에 실패하였습니다」가 온다.
    if root.has_tag_name("Response") {
        return Err(ImportError::NotLaw(child(root, &["result", "msg"])));
    }
    let items = doc
        .descendants()
        .filter(|d| d.children().any(|c| c.has_tag_name(id_tag)));
    Ok(items
        .map(|n| SearchItem {
            target,
            law_id: child(n, &[id_tag]),
            serial: child(n, &["법령일련번호", "행정규칙일련번호", "자치법규일련번호"]),
            name: child(n, &["법령명한글", "행정규칙명", "자치법규명"]),
            kind: child(n, &["법령구분명", "행정규칙종류", "자치법규종류"]),
            effective_date: child(n, &["시행일자"]),
            promulgation_date: child(n, &["공포일자", "발령일자"]),
            promulgation_no: child(n, &["공포번호", "발령번호"]),
            ministry: child(n, &["소관부처명", "지자체기관명"]),
        })
        .collect())
}

/// 검색 답의 전체 건수(한 쪽보다 많을 수 있다).
pub(crate) fn parse_total(xml: &str) -> Option<usize> {
    let doc = Document::parse(xml).ok()?;
    doc.descendants()
        .find(|d| d.has_tag_name("totalCnt"))?
        .text()?
        .trim()
        .parse()
        .ok()
}

pub(crate) fn cache_name(item: &SearchItem) -> String {
    let safe = |s: &str| {
        s.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
    };
    match item.target {
        // 자치법규 일련번호는 판 하나를 가리킨다. 목록에서 고르면 일련번호만 안다.
        ApiTarget::Ordin => format!("ordin_{}.xml", safe(&item.serial)),
        t => format!(
            "{}_{}_{}.xml",
            target_str(t),
            safe(&item.law_id),
            safe(&item.effective_date)
        ),
    }
}

pub struct Client {
    oc: String,
    cache_dir: PathBuf,
    agent: ureq::Agent,
}

impl Client {
    pub fn new(oc: &str, cache_dir: &Path) -> Result<Self, ApiError> {
        let oc = oc.trim();
        if oc.is_empty() {
            return Err(ApiError::NoOc);
        }
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(super::web::TIMEOUT))
            .tls_config(super::web::tls())
            .build()
            .new_agent();
        Ok(Self {
            oc: oc.to_string(),
            cache_dir: cache_dir.to_path_buf(),
            agent,
        })
    }

    fn get(&self, service: &str, params: &[(&str, &str)]) -> Result<String, ApiError> {
        let mut req = self.agent.get(format!("{BASE}/{service}"));
        for (k, v) in params {
            req = req.query(*k, *v);
        }
        Ok(req.call()?.body_mut().read_to_string()?)
    }

    /// (전체 건수, 첫 쪽 목록).
    pub fn search_page(
        &self,
        target: ApiTarget,
        query: &str,
    ) -> Result<(usize, Vec<SearchItem>), ApiError> {
        self.search_with(target, query, &[])
    }

    /// 검색에 공식 안내의 선택 값을 더한다: `nw`(현행ㆍ연혁), `search`(2 = 본문 검색), `page`.
    pub fn search_with(
        &self,
        target: ApiTarget,
        query: &str,
        extra: &[(&str, &str)],
    ) -> Result<(usize, Vec<SearchItem>), ApiError> {
        let mut params = search_params(&self.oc, target, query);
        params.extend_from_slice(extra);
        let xml = self.get("lawSearch.do", &params)?;
        let items = parse_search(&xml, target).map_err(ApiError::Import)?;
        Ok((parse_total(&xml).unwrap_or(items.len()), items))
    }

    /// 본문을 받아 현행 문서로. 보관해 둔 원문이 있으면 그것을 쓴다.
    pub fn body(&self, item: &SearchItem) -> Result<Imported, ApiError> {
        let path = self.cache_dir.join(cache_name(item));
        let known = Known {
            serial: item.serial.clone(),
            fetched_at: now(),
        };
        if let Ok(xml) = std::fs::read_to_string(&path)
            && let Ok(imported) = read_body(&xml, &known)
        {
            return Ok(imported);
        }
        let xml = self.get("lawService.do", &body_params(&self.oc, item))?;
        let imported = read_body(&xml, &known).map_err(ApiError::Import)?;
        store(&path, &xml).map_err(ApiError::Io)?;
        Ok(imported)
    }
}

fn store(path: &Path, xml: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("xml.tmp");
    std::fs::write(&tmp, xml)?;
    std::fs::rename(tmp, path)
}

fn now() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(target: ApiTarget) -> SearchItem {
        SearchItem {
            target,
            law_id: "009999".into(),
            serial: "166520".into(),
            name: String::new(),
            kind: String::new(),
            effective_date: "20151007".into(),
            promulgation_date: String::new(),
            promulgation_no: String::new(),
            ministry: String::new(),
        }
    }

    #[test]
    fn params_per_target() {
        // 공식 안내 샘플: target=eflaw&MST=166520&efYd=20151007
        assert_eq!(
            body_params("me", &item(ApiTarget::Eflaw)),
            vec![
                ("OC", "me"),
                ("target", "eflaw"),
                ("type", "XML"),
                ("MST", "166520"),
                ("efYd", "20151007")
            ]
        );
        assert_eq!(
            body_params("me", &item(ApiTarget::Admrul))[3],
            ("ID", "166520")
        );
        assert_eq!(
            body_params("me", &item(ApiTarget::Ordin))[3],
            ("MST", "166520")
        );
        assert_eq!(
            search_params("me", ApiTarget::Ordin, "청소년")[3],
            ("query", "청소년")
        );
    }

    #[test]
    fn no_oc_is_refused() {
        assert!(matches!(
            Client::new("  ", Path::new(".")),
            Err(ApiError::NoOc)
        ));
    }

    #[test]
    fn search_items() {
        let xml = r#"<LawSearch><totalCnt>1</totalCnt><law id="1"><법령일련번호>166520</법령일련번호><법령명한글><![CDATA[공유자전거법]]></법령명한글>
            <법령ID>009999</법령ID><공포일자>20150101</공포일자><공포번호>123</공포번호><법령구분명>법률</법령구분명><시행일자>20151007</시행일자></law></LawSearch>"#;
        let items = parse_search(xml, ApiTarget::Eflaw).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(
            (
                items[0].serial.as_str(),
                items[0].name.as_str(),
                items[0].kind.as_str()
            ),
            ("166520", "공유자전거법", "법률")
        );
        assert_eq!(cache_name(&items[0]), "eflaw_009999_20151007.xml");
    }

    /// 실제 답(2026-11-27, 키 자리는 지움): 「노인건강증진비」 4건.
    #[test]
    fn ordin_search_answer() {
        let xml = include_str!("testdata/ordin_api_search_elder.xml");
        let items = parse_search(xml, ApiTarget::Ordin).unwrap();
        assert_eq!((parse_total(xml), items.len()), (Some(4), 4));
        let i = &items[0];
        assert_eq!(
            (
                i.serial.as_str(),
                i.name.as_str(),
                i.kind.as_str(),
                i.ministry.as_str()
            ),
            (
                "1992585",
                "봉화군 노인건강증진비 지원 조례",
                "조례",
                "경상북도 봉화군"
            )
        );
        assert_eq!(
            (i.promulgation_no.as_str(), i.promulgation_date.as_str()),
            ("3495", "20241216")
        );
        assert_eq!(cache_name(i), "ordin_1992585.xml");
    }

    #[test]
    fn refused_key_is_an_error() {
        let xml = "<?xml version=\"1.0\"?><Response><result>사용자 정보 검증에 실패하였습니다.</result><msg>IP주소를 등록해 주세요.</msg></Response>";
        assert!(
            matches!(parse_search(xml, ApiTarget::Ordin), Err(ImportError::NotLaw(m)) if m.contains("검증"))
        );
    }
}
