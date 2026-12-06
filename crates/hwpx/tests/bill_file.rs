//! 의안 한 파일: 머리(제목ㆍ상자ㆍ제안이유…) 다음 새 쪽에 조례안, 그다음 대비표.

use ordinance_core::amend::Settings;
use ordinance_core::bill::{BillInfo, Submitter};
use ordinance_core::import::text::parse_lines;
use ordinance_core::model::*;
use ordinance_core::ops;
use ordinance_hwpx::{bill, fill, package, section};

fn project() -> Project {
    let name = "봉화군 소상공인 지원에 관한 조례";
    let mut next = 1;
    let body = parse_lines(
        "제4조(특례보증) ① 첫째 항이다.\n② 한도는 3천만원이내로 한다.".lines(),
        &mut next,
    );
    let doc = Doc {
        title: name.into(),
        body,
        ..Default::default()
    };
    let p = Project {
        proposal: Proposal {
            reason: "융자한도를 늘리려는 것임.".into(),
            main_points: "가. 융자한도를 4천만원으로 상향함(안 제4조제2항).".into(),
        },
        ..Project::new(
            WorkKind::Partial,
            LawKind::Local("조례".into()),
            name.into(),
            doc.clone(),
            doc,
            next,
        )
    };
    let h2 = p.current.body[0].children[1].id;
    ops::set_text(&p, h2, "한도는 4천만원 이내로 한다.").unwrap()
}

fn paragraphs(bytes: &[u8]) -> Vec<String> {
    let e = package::read(bytes).unwrap();
    let x = package::text(&e, "Contents/section0.xml").unwrap();
    roxmltree::Document::parse(&x).unwrap();
    section::innermost_paragraphs(&x)
        .iter()
        .map(|&(s, t)| section::joined_text(&x[s..t]))
        .collect()
}

#[test]
fn head_bill_in_order() {
    let info = BillInfo {
        local: "봉화군".into(),
        date: "20261109".into(),
        laws: "「중소기업기본법」".into(),
        budget: "별도 조치 필요 없음".into(),
        notice_from: "20261109".into(),
        notice_to: "20261130".into(),
        ..Default::default()
    };
    let (f, warnings) = bill::fills(&project(), &Settings::default(), &info, "20260101");
    assert!(warnings.is_empty(), "{warnings:?}");
    let v = paragraphs(&fill(&bill::template().unwrap(), &f).unwrap().bytes);
    let order = [
        "봉화군 소상공인 지원에 관한 조례 일부개정조례안",
        "의 안",
        "번 호",
        "제출연월일: 2026. 11. 9.",
        "제 출 자: 봉화군수",
        "1. 제안이유",
        "3. 참고사항",
        "  다. 입법예고(2026. 11. 9. ~ 2026. 11. 30.) 결과: 의견 없음",
        "봉화군조례 제     호",
        "제4조제2항 중 “3천만원이내”를 “4천만원 이내”로 한다.",
        "이 조례는 공포한 날부터 시행한다.",
        "신ㆍ구조문대비표",
    ];
    let at: Vec<usize> = order
        .iter()
        .map(|w| {
            v.iter()
                .position(|p| p == w)
                .unwrap_or_else(|| panic!("「{w}」 없음:\n{}", v.join("\n")))
        })
        .collect();
    assert!(
        at.windows(2).all(|w| w[0] < w[1]),
        "차례가 다릅니다: {at:?}"
    );
}

#[test]
fn member_bill_has_proposer_line() {
    let by = Submitter::Member {
        movers: vec!["홍길동".into(), "김철수".into()],
        supporters: vec![],
    };
    let info = BillInfo {
        local: "봉화군".into(),
        by,
        laws: "없음".into(),
        budget: "없음".into(),
        ..Default::default()
    };
    let (f, _) = bill::fills(&project(), &Settings::default(), &info, "20260101");
    let v = paragraphs(&fill(&bill::template().unwrap(), &f).unwrap().bytes);
    let title = v
        .iter()
        .position(|p| p == "봉화군 소상공인 지원에 관한 조례 일부개정조례안")
        .unwrap();
    assert_eq!(v[title + 1], "(홍길동 의원 대표발의)");
    assert!(
        v.contains(&"발 의 자: 홍길동ㆍ김철수 의원(2인)".to_string()),
        "{v:?}"
    );
}
