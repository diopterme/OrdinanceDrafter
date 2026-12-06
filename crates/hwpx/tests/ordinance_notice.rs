//! 입법예고 서류 한 파일(단체장ㆍ의회): 차례와 글이 견본 순서대로 들어가는가.

use ordinance_core::amend::Settings;
use ordinance_core::import::text::{parse_lines, read_text_file};
use ordinance_core::model::*;
use ordinance_core::notice::{Issuer, NoticeInfo};
use ordinance_core::ops;
use ordinance_hwpx::{fill, ordinance, package, section};

fn project(work: WorkKind, src: &str) -> Project {
    let name = "봉화군 소상공인 지원에 관한 조례";
    let mut next = 1;
    let body = parse_lines(src.lines(), &mut next);
    let doc = Doc {
        title: name.into(),
        body,
        ..Default::default()
    };
    Project {
        proposal: Proposal {
            reason: "융자한도를 늘리려는 것임.".into(),
            main_points: "가. 융자한도를 4천만원으로 상향함(안 제4조제3항).".into(),
        },
        ..Project::new(
            work,
            LawKind::Local("조례".into()),
            name.into(),
            doc.clone(),
            doc,
            next,
        )
    }
}

fn info() -> NoticeInfo {
    NoticeInfo {
        local: "봉화군".into(),
        notice_no: "2026-1091".into(),
        date: "20261109".into(),
        ..Default::default()
    }
}

/// 문단 글들(표 칸 포함, 문서 차례대로).
fn paragraphs(bytes: &[u8]) -> Vec<String> {
    let e = package::read(bytes).unwrap();
    let x = package::text(&e, "Contents/section0.xml").unwrap();
    for part in package::read(bytes)
        .unwrap()
        .iter()
        .filter(|e| e.name.ends_with(".xml"))
    {
        roxmltree::Document::parse(std::str::from_utf8(&part.data).unwrap())
            .unwrap_or_else(|err| panic!("{}: {err}", part.name));
    }
    section::innermost_paragraphs(&x)
        .iter()
        .map(|&(s, t)| section::joined_text(&x[s..t]))
        .collect()
}

fn index_of(v: &[String], want: &str) -> usize {
    v.iter()
        .position(|p| p == want)
        .unwrap_or_else(|| panic!("「{want}」 없음:\n{}", v.join("\n")))
}

/// 붙여 넣은 글에 XML이 허락하지 않는 제어 문자가 섞여도 한글 파일은 읽힌다(그 글자만 빠진다).
#[test]
fn control_chars_do_not_break_file() {
    let p = project(
        WorkKind::Partial,
        "제4조(특례보증) ① 첫째 항이다.\n② 한도는 3천만원이내로 한다.",
    );
    let h2 = p.current.body[0].children[1].id;
    let p = ops::set_text(&p, h2, "한도는 4천만원\u{1} 이내로\u{FFFF} 한다.").unwrap();
    let (f, _) = ordinance::fills(&p, &Settings::default(), &info(), "20260101");
    let out = fill(&ordinance::template().unwrap(), &f).unwrap();
    let v = paragraphs(&out.bytes);
    assert!(v.iter().any(|t| t.contains("“4천만원 이내로”")), "{v:?}");
}

#[test]
fn partial_notice_file_in_sample_order() {
    let p = project(
        WorkKind::Partial,
        "제4조(특례보증) ① 첫째 항이다.\n② 한도는 3천만원이내로 한다.",
    );
    let h2 = p.current.body[0].children[1].id;
    let p = ops::set_text(&p, h2, "한도는 4천만원 이내로 한다.").unwrap();
    let (f, warnings) = ordinance::fills(&p, &Settings::default(), &info(), "20260101");
    assert!(warnings.is_empty(), "{warnings:?}");
    let out = fill(&ordinance::template().unwrap(), &f).unwrap();
    let v = paragraphs(&out.bytes);

    let order = [
        "봉화군 공고 제2026-1091호",
        "봉화군 소상공인 지원에 관한 조례 일부개정조례안 입법예고",
        "2026. 11. 9.",
        "봉  화  군  수",
        "5. 의견제출",
        ordinance::FORM_TITLE,
        "□ 자치법규명: 봉화군 소상공인 지원에 관한 조례 일부개정조례안",
        " ○ 전화번호: ",
        "조례안 내용",
        "봉화군조례 제     호",
        "봉화군 소상공인 지원에 관한 조례 일부개정조례안",
        "봉화군 소상공인 지원에 관한 조례 일부를 다음과 같이 개정한다.",
        "제4조제2항 중 “3천만원이내”를 “4천만원 이내”로 한다.",
        "이 조례는 공포한 날부터 시행한다.",
        "신ㆍ구조문대비표",
    ];
    let at: Vec<usize> = order.iter().map(|w| index_of(&v, w)).collect();
    assert!(
        at.windows(2).all(|w| w[0] < w[1]),
        "차례가 다릅니다: {at:?}"
    );
    // 11. 29.은 일요일이라 30일(월)까지
    assert!(v.iter().any(|p| p.contains("2026. 11. 30.까지")), "{v:?}");
}

/// 의회 공고: 번호ㆍ제목 아래 대표발의 의원ㆍ의장 서명, 나머지 차례는 단체장 공고와 같다.
#[test]
fn council_notice_file() {
    let p = project(
        WorkKind::Partial,
        "제4조(특례보증) ① 첫째 항이다.\n② 한도는 3천만원이내로 한다.",
    );
    let h2 = p.current.body[0].children[1].id;
    let p = ops::set_text(&p, h2, "한도는 4천만원 이내로 한다.").unwrap();
    let i = NoticeInfo {
        issuer: Issuer::Council {
            proposer: "홍길동".into(),
        },
        extra_basis: "「봉화군의회 회의규칙」 제19조의2".into(),
        ..info()
    };
    let (f, warnings) = ordinance::fills(&p, &Settings::default(), &i, "20260101");
    assert!(warnings.is_empty(), "{warnings:?}");
    let v = paragraphs(&fill(&ordinance::template().unwrap(), &f).unwrap().bytes);
    let order = [
        "봉화군의회 공고 제2026-1091호",
        "봉화군 소상공인 지원에 관한 조례 일부개정조례안 입법예고",
        "(홍길동 의원 대표발의)",
        "2026. 11. 9.",
        "봉  화  군  의  회  의  장",
        "2. 제안이유",
        ordinance::FORM_TITLE,
        "봉화군조례 제     호",
        "신ㆍ구조문대비표",
    ];
    let at: Vec<usize> = order.iter().map(|w| index_of(&v, w)).collect();
    assert!(
        at.windows(2).all(|w| w[0] < w[1]),
        "차례가 다릅니다: {at:?}"
    );
    // 11. 9. + 5일 = 14.(토) → 16.(월)
    assert!(v.iter().any(|p| p.contains("2026. 11. 16.까지")), "{v:?}");
}

/// 폐지: 대비표 없이 현행 전문(제목ㆍ본문ㆍ지난 부칙)을 붙인다.
#[test]
fn repeal_attaches_current_text() {
    let src = "봉화군 아동ㆍ여성안전 지역연대 운영 조례\n(    제정) 2013.12.26 조례 제1966호\n제1조(목적) 이 조례는 목적을 정한다.\n제2조(정의) 이 조례에서 쓰는 말은 다음과 같다.\n부  칙(2013.12.26. 조례 제1966호)\n이 조례는 공포한 날부터 시행한다.";
    let mut next = 1;
    let doc = read_text_file(src, &mut next);
    let name = doc.title.clone();
    let mut p = project(WorkKind::Repeal, "");
    p.meta.law_name = name.clone();
    p.current = doc.clone();
    p.revised = doc;
    p.next_id = next;
    p.proposal.main_points = format!("가. 「{name}」 폐지");
    let (f, warnings) = ordinance::fills(&p, &Settings::default(), &info(), "20260101");
    assert!(warnings.is_empty(), "{warnings:?}");
    let v = paragraphs(&fill(&ordinance::template().unwrap(), &f).unwrap().bytes);
    let order = [
        "봉화군 아동ㆍ여성안전 지역연대 운영 조례 폐지조례안 입법예고",
        "봉화군 아동ㆍ여성안전 지역연대 운영 조례 폐지조례안",
        "봉화군 아동ㆍ여성안전 지역연대 운영 조례는 이를 폐지한다.",
        "이 조례는 공포한 날부터 시행한다.",
        "봉화군 아동ㆍ여성안전 지역연대 운영 조례",
        "제1조(목적) 이 조례는 목적을 정한다.",
        "부칙 <제1966호, 2013. 12. 26.>",
    ];
    let at: Vec<usize> = order.iter().map(|w| index_of(&v, w)).collect();
    assert!(
        at.windows(2).all(|w| w[0] < w[1]),
        "차례가 다릅니다: {at:?}"
    );
    assert!(!v.iter().any(|p| p == "신ㆍ구조문대비표"));
}

/// 서식 한 쪽짜리 한글 파일(첫 줄 글).
fn form_file(first: &str) -> Vec<u8> {
    ordinance_hwpx::law::template_with(&[
        (first, ordinance_hwpx::Look::Normal),
        ("시설 사용 신청서", ordinance_hwpx::Look::Normal),
    ])
    .unwrap()
}

/// 별지 서식은 조례안 옆에 따로: 제정이면 모든 서식, 일부개정이면 바뀐 서식만.
#[test]
fn forms_saved_separately() {
    use ordinance_core::file::Files;
    let mut p = project(WorkKind::Enactment, "제1조(목적) 목적이다.");
    p.current = Doc::default();
    let (p, _) = ops::add_annex(
        &p,
        AnnexKind::Seosik,
        Num::new(1, 0),
        "신청서",
        Some("a.hwpx".into()),
    );
    let (p, _) = ops::add_annex(
        &p,
        AnnexKind::Seosik,
        Num::new(2, 0),
        "대장",
        Some("b.hwp".into()),
    );
    let mut files = Files::new();
    files.insert("a.hwpx".into(), form_file("[별지 제1호서식]"));
    files.insert("b.hwp".into(), b"old".to_vec());
    let (out, warnings) = ordinance::form_files(&p, &Settings::default(), &files);
    let names: Vec<&str> = out.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "봉화군 소상공인 지원에 관한 조례안 별지 제1호서식.hwpx",
            "봉화군 소상공인 지원에 관한 조례안 별지 제2호서식.hwp"
        ]
    );
    assert_eq!(out[1].1, b"old");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("별지 제2호서식"), "{warnings:?}");
}

/// 조례 제목에 Windows가 막는 글자가 있어도, 작업 안 파일 이름에 점ㆍ빗금이 섞여도 이름이 깨지지 않는다.
#[test]
fn form_file_names_are_safe() {
    use ordinance_core::file::Files;
    let mut p = project(WorkKind::Enactment, "제1조(목적) 목적이다.");
    p.current = Doc::default();
    p.revised.title = "봉화군 \"주민\" 지원 조례?".into();
    let (p, _) = ops::add_annex(
        &p,
        AnnexKind::Seosik,
        Num::new(1, 0),
        "신청서",
        Some("a.b/c".into()),
    );
    let mut files = Files::new();
    files.insert("a.b/c".into(), form_file("[별지 제1호서식]"));
    let (out, _) = ordinance::form_files(&p, &Settings::default(), &files);
    let name = &out[0].0;
    assert!(!name.contains(['"', '?', '/']), "{name}");
    assert!(name.ends_with(" 별지 제1호서식.hwpx"), "{name}");
}

#[test]
fn form_head_checked() {
    use ordinance_core::file::Files;
    let mut p = project(WorkKind::Enactment, "제1조(목적) 목적이다.");
    p.current = Doc::default();
    let (p, _) = ops::add_annex(
        &p,
        AnnexKind::Seosik,
        Num::new(0, 0),
        "신청서",
        Some("a.hwpx".into()),
    );
    let mut files = Files::new();
    // 춘양목 견본 꼴: 【 】
    files.insert("a.hwpx".into(), form_file("【별지 서식】"));
    let (out, warnings) = ordinance::form_files(&p, &Settings::default(), &files);
    assert_eq!(
        out[0].0,
        "봉화군 소상공인 지원에 관한 조례안 별지 서식.hwpx"
    );
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(
        warnings[0].contains("[별지 서식]") && warnings[0].contains("【별지 서식】"),
        "{warnings:?}"
    );

    let mut files = Files::new();
    files.insert("a.hwpx".into(), form_file("[별지 서식]"));
    assert!(
        ordinance::form_files(&p, &Settings::default(), &files)
            .1
            .is_empty()
    );
    // 파일이 없으면 알린다
    let (out, warnings) = ordinance::form_files(&p, &Settings::default(), &Files::new());
    assert!(out.is_empty() && warnings.len() == 1, "{warnings:?}");
}

#[test]
fn partial_exports_only_changed_forms() {
    use ordinance_core::file::Files;
    let p = project(WorkKind::Partial, "제1조(목적) 목적이다.");
    let (mut p, id) = ops::add_annex(
        &p,
        AnnexKind::Seosik,
        Num::new(1, 0),
        "신청서",
        Some("a.hwpx".into()),
    );
    p.current.annexes = p.revised.annexes.clone();
    let (p, _) = ops::add_annex(
        &p,
        AnnexKind::Seosik,
        Num::new(2, 0),
        "대장",
        Some("b.hwpx".into()),
    );
    let mut files = Files::new();
    files.insert("a.hwpx".into(), form_file("[별지 제1호서식]"));
    files.insert("b.hwpx".into(), form_file("[별지 제2호서식]"));
    let names = |p: &Project| {
        ordinance::form_files(p, &Settings::default(), &files)
            .0
            .into_iter()
            .map(|(n, _)| n)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&p),
        ["봉화군 소상공인 지원에 관한 조례 일부개정조례안 별지 제2호서식.hwpx"]
    );
    // 제1호서식 파일을 바꾸면 그것도 나간다
    let p = ops::replace_annex_file(&p, id, "b.hwpx".into()).unwrap();
    assert_eq!(names(&p).len(), 2);
}
