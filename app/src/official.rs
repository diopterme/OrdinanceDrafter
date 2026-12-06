//! 공식 창구(국가법령정보 Open API, 사용자 인증키)로 조례 찾기ㆍ받기.
//! 키가 없으면 쓰지 않고, 못 받으면 부른 쪽이 검색 화면으로 넘어간다(2026-11-27 사용자 「가」: ① → ② → ③).

use std::path::Path;

use ordinance_core::check::cites::name_key;
use ordinance_core::import::api::{ApiError, Client, SearchItem};
use ordinance_core::import::cited_by::{self, Citing};
use ordinance_core::import::web::Hit;
use ordinance_core::import::xml::Imported;
use ordinance_core::model::ApiTarget;

pub enum Found {
    One(Box<Imported>),
    /// (전체 건수, 목록).
    List(usize, Vec<Hit>),
    None,
}

/// 인증키가 비었으면 None. 받은 원문은 앱 자료 폴더 `api/`에 둔다.
pub fn client(oc: &str, data_dir: &Path) -> Option<Client> {
    Client::new(oc, &data_dir.join("api")).ok()
}

fn hit(i: &SearchItem) -> Hit {
    Hit {
        seq: i.serial.clone(),
        area: i.ministry.clone(),
        title: i.name.clone(),
        kind: i.kind.clone(),
        number: if i.promulgation_no.is_empty() {
            String::new()
        } else {
            format!("제{}호", i.promulgation_no)
        },
        date: i.promulgation_date.clone(),
    }
}

/// 이름이 꼭 맞는 것이 있거나 하나만 걸리면 바로 받고, 여럿이면 목록.
pub fn find(c: &Client, name: &str) -> Result<Found, ApiError> {
    let (mut total, mut items) = c.search_page(ApiTarget::Ordin, name)?;
    // 「경상북도 봉화군 …」처럼 조례 이름에 없는 시ㆍ도 이름을 앞에 붙였으면 떼고 한 번 더.
    if let (true, Some((_, rest))) = (items.is_empty(), name.split_once(' ')) {
        (total, items) = c.search_page(ApiTarget::Ordin, rest)?;
    }
    let squash = |s: &str| s.split_whitespace().collect::<String>();
    let exact = items.iter().find(|i| squash(&i.name) == squash(name));
    match (exact, items.as_slice()) {
        (Some(i), _) | (None, [i]) => Ok(Found::One(Box::new(c.body(i)?))),
        (None, []) => Ok(Found::None),
        _ => Ok(Found::List(total, items.iter().map(hit).collect())),
    }
}

/// 목록에서 고른 일련번호로 받기.
pub fn by_seq(c: &Client, seq: &str) -> Result<Imported, ApiError> {
    let item = SearchItem {
        target: ApiTarget::Ordin,
        law_id: String::new(),
        serial: seq.to_string(),
        name: String::new(),
        kind: String::new(),
        effective_date: String::new(),
        promulgation_date: String::new(),
        promulgation_no: String::new(),
        ministry: String::new(),
    };
    c.body(&item)
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect()
}

/// 다른 법령 검사: 이름이 꼭 맞는 현행 법령(`nw=3`), 없고 「…조례ㆍ…규칙」이면 자치법규. 못 찾으면 Ok(None).
/// 이름이 바뀐 법령은 여기서 못 찾는다. 부른 쪽이 검색 화면으로 한 번 더 본다(바뀐 이름으로 이어 준다).
pub fn law_by_name(c: &Client, name: &str) -> Result<Option<Imported>, ApiError> {
    // 빈칸ㆍ가운뎃점만 다르면 같은 법령으로 본다(검사가 바른 이름을 알린다).
    let pick = |items: Vec<SearchItem>| {
        items
            .into_iter()
            .find(|i| name_key(&i.name) == name_key(name))
    };
    if let Some(i) = pick(c.search_with(ApiTarget::Eflaw, name, &[("nw", "3")])?.1) {
        return c.body(&i).map(Some);
    }
    if !(name.ends_with("조례") || name.ends_with("규칙")) {
        return Ok(None);
    }
    match pick(c.search_page(ApiTarget::Ordin, name)?.1) {
        Some(i) => c.body(&i).map(Some),
        None => Ok(None),
    }
}

/// ponytail: 100건씩 10쪽까지. 넘으면 이름이 너무 흔한 것이라 더 받지 않는다(검색 화면 쪽과 같은 생각).
const CITED_PAGES: usize = 10;

/// 이 조례 이름이 본문에 적혔을 수 있는 자치법규(본문 검색 `search=2`). 이 조례 자신은 뺀다. 조는 아직 확인 전.
pub fn cited_candidates(c: &Client, name: &str) -> Result<Vec<Citing>, ApiError> {
    let mut out: Vec<Citing> = Vec::new();
    for page in 1..=CITED_PAGES {
        let n = page.to_string();
        let (total, items) = c.search_with(
            ApiTarget::Ordin,
            name.trim(),
            &[("search", "2"), ("page", &n)],
        )?;
        let last = items.is_empty() || page * items.len() >= total;
        for i in items {
            if squash(&i.name) != squash(name) && !out.iter().any(|x| x.seq == i.serial) {
                out.push(Citing {
                    seq: i.serial,
                    title: i.name,
                    articles: Vec::new(),
                    refs: Vec::new(),
                });
            }
        }
        if last {
            break;
        }
    }
    Ok(out)
}

/// 후보 하나를 받아 이름이 본문(부칙 빼고)에 정말 적힌 조. 없으면 None.
pub fn cited_confirm(c: &Client, seq: &str, name: &str) -> Result<Option<Citing>, ApiError> {
    Ok(cited_by::citing(seq, by_seq(c, seq)?.project.current, name))
}

pub fn fallback_note(e: &ApiError) -> String {
    format!("인증키로 받지 못해 검색 화면으로 받았습니다({e}). 설정의 인증키를 확인해 주세요.")
}

#[cfg(test)]
mod tests {
    use crate::session::Session;
    use serde_json::json;

    /// 실제 공식 창구. 키는 파일에 두지 않고 환경 변수로만 넣는다:
    /// `LAW_OC=아이디 cargo test -p ordinance-app live_official -- --ignored`
    #[test]
    #[ignore]
    fn live_official() {
        let oc = std::env::var("LAW_OC").expect("LAW_OC");
        let dir = std::env::temp_dir().join(format!("ordinance-official-{}", std::process::id()));
        let mut s = Session::new(dir.clone());
        s.today = "20261127".into();
        s.settings.oc = oc;

        let f = s
            .call(
                "fetch",
                &json!({ "name": "봉화군 노인건강증진비 지원 조례" }),
            )
            .unwrap();
        assert_eq!(
            (f["via"].as_str(), f["jo"].as_u64(), f["annexes"].as_u64()),
            (Some("official"), Some(14), Some(6)),
            "{f}"
        );
        assert!(dir.join("api/ordin_1992585.xml").exists());
        let v = s.call("begin", &json!({ "work": "Partial" })).unwrap();
        let w = s.work.as_ref().unwrap();
        assert!(w.notes.is_empty(), "{:?}", w.notes);
        assert_eq!(w.files.len(), 6);
        assert!(
            w.files.keys().all(|k| k.ends_with(".hwp")),
            "{:?}",
            w.files.keys()
        );
        assert!(v.is_object());

        let list = s
            .call("fetch", &json!({ "name": "노인건강증진비" }))
            .unwrap();
        assert_eq!(list["hits"].as_array().map(Vec::len), Some(4), "{list}");
        let one = s.call("fetch", &json!({ "seq": "1749779" })).unwrap();
        assert_eq!(
            (one["via"].as_str(), one["title"].as_str()),
            (Some("official"), Some("영주시 노인건강증진비 지원 조례")),
            "{one}"
        );

        // 틀린 키: 검색 화면으로 받고 알림을 단다.
        s.settings.oc = "wrong_key_for_test".into();
        let f = s
            .call(
                "fetch",
                &json!({ "name": "봉화군 노인건강증진비 지원 조례" }),
            )
            .unwrap();
        assert_eq!(f["via"].as_str(), Some("page"), "{f}");
        assert!(f["note"].as_str().unwrap_or("").contains("검증"), "{f}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 검토의 공식 창구 쪽: 다른 법령 찾기, 이 조례 이름이 적힌 자치법규 찾기.
    /// `LAW_OC=아이디 cargo test -p ordinance-app live_official_checks -- --ignored`
    #[test]
    #[ignore]
    fn live_official_checks() {
        use ordinance_core::model::Num;
        let oc = std::env::var("LAW_OC").expect("LAW_OC");
        let dir = std::env::temp_dir().join(format!("ordinance-checks-{}", std::process::id()));
        let c = super::client(&oc, &dir).unwrap();

        let law = super::law_by_name(&c, "주차장법")
            .unwrap()
            .expect("주차장법");
        assert_eq!(law.project.current.title, "주차장법");
        let mut jo1 = false;
        ordinance_core::model::walk(&law.project.current.body, &mut |n, _| {
            jo1 |= n.kind == ordinance_core::model::Kind::Jo && n.number == Some(Num::new(1, 0))
        });
        assert!(jo1, "제1조 없음");
        assert!(
            super::law_by_name(&c, "없는 법 이름 시험")
                .unwrap()
                .is_none()
        );
        // 띄어 쓴 이름도 찾아서, 검사가 「노인복지법」으로 쓰라고 알릴 수 있게 한다.
        let spaced = super::law_by_name(&c, "노인 복지법")
            .unwrap()
            .expect("노인복지법");
        assert_eq!(spaced.project.current.title, "노인복지법");
        // 가운뎃점을 다른 점(·)으로 찍어도 찾는다(부른 쪽이 「ㆍ」로 바꿔 한 번 더 묻는다).
        let dots = "장애인·노인·임산부 등의 편의증진 보장에 관한 법률";
        let found = super::law_by_name(&c, dots)
            .unwrap()
            .or_else(|| {
                super::law_by_name(&c, &ordinance_core::check::cites::law_dots(dots)).unwrap()
            })
            .expect("편의증진법");
        assert_eq!(
            found.project.current.title,
            "장애인ㆍ노인ㆍ임산부 등의 편의증진 보장에 관한 법률"
        );
        let ord = super::law_by_name(&c, "봉화군 노인건강증진비 지원 조례")
            .unwrap()
            .expect("조례");
        assert_eq!(ord.project.current.title, "봉화군 노인건강증진비 지원 조례");

        // 검색 화면 쪽으로는 20건이 확인됐다(`cited_by` 시험). 공식 창구 본문 검색도 몇 건은 나와야 한다.
        let name = "봉화군 공유재산 관리 조례";
        let list = super::cited_candidates(&c, name).unwrap();
        assert!(
            !list.is_empty() && list.iter().all(|x| x.title != name),
            "{list:?}"
        );
        let confirmed = list
            .iter()
            .take(30)
            .filter_map(|x| super::cited_confirm(&c, &x.seq, name).unwrap())
            .count();
        assert!(confirmed > 0, "후보 {}건 중 확인된 것 없음", list.len());
        let _ = std::fs::remove_dir_all(dir);
    }
}
