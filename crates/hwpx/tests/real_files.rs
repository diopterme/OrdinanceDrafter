//! 실제 한글 파일로 시험: 공식 서식, 원본 양식 8개(부서 서식 흉내).

use std::path::{Path, PathBuf};

use ordinance_core::amend::Settings;
use ordinance_core::import::text::parse_lines;
use ordinance_core::model::*;
use ordinance_core::ops;
use ordinance_hwpx::{fill, law, package, section};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(dir: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(root().join(dir))
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "hwpx"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// 일부개정 시험 안: 글 고침, 조 신설, 항 삭제, 제안이유.
pub fn sample_project() -> Project {
    let src = "제1조(목적) 이 법은 공유자전거의 이용을 활성화함을 목적으로 한다.\n제2조(신고) ① 사업자는 시장에게 신고하여야 한다.\n② 신고 사항은 대통령령으로 정한다.\n③ 삭제\n제3조(점검) 사업자는 매월 자전거를 점검하여야 한다. 다만, 새 자전거는 3개월 동안 점검하지 아니할 수 있다.";
    let mut next = 1;
    let body = parse_lines(src.lines(), &mut next);
    let doc = Doc {
        title: "공유자전거법".into(),
        body,
        ..Default::default()
    };
    let p = Project {
        proposal: Proposal {
            reason: "점검 주기를 줄이려는 것임.".into(),
            main_points: "가. 점검 주기를 매주로 함(안 제3조).\n나. 보고 조항 신설(안 제4조)."
                .into(),
        },
        ..Project::new(
            WorkKind::Partial,
            LawKind::Statute("법률".into()),
            "공유자전거법".into(),
            doc.clone(),
            doc,
            next,
        )
    };
    let h2 = p.current.body[1].children[0].id;
    let p = ops::set_text(&p, h2, "사업자는 구청장에게 신고하여야 한다.").unwrap();
    let h3 = p.current.body[2].children[0].id;
    let p = ops::set_text(&p, h3, "사업자는 매주 자전거를 점검하여야 한다. 다만, 새 자전거는 6개월 동안 점검하지 아니할 수 있다.").unwrap();
    let (p, j) = ops::insert_after(&p, p.current.body[2].id, Kind::Jo).unwrap();
    let p = ops::set_title(&p, j, Some("보고")).unwrap();
    let hj = find(&p.revised.body, j).unwrap().children[0].id;
    ops::set_text(&p, hj, "사업자는 점검 결과를 시장에게 보고하여야 한다.").unwrap()
}

/// 모든 XML 부품이 바른 XML인가.
fn well_formed(bytes: &[u8]) {
    for e in package::read(bytes).unwrap() {
        if e.name.ends_with(".xml") || e.name.ends_with(".hpf") {
            let x = String::from_utf8(e.data).unwrap();
            roxmltree::Document::parse(&x).unwrap_or_else(|err| panic!("{}: {err}", e.name));
        }
    }
}

fn all_text(bytes: &[u8]) -> String {
    let e = package::read(bytes).unwrap();
    let x = package::text(&e, "Contents/section0.xml").unwrap();
    section::innermost_paragraphs(&x)
        .iter()
        .map(|&(s, t)| section::joined_text(&x[s..t]))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn official_template_fills() {
    let p = sample_project();
    let (fills, warnings) = law::fills(&p, &Settings::default(), "20260101");
    assert!(warnings.is_empty(), "{warnings:?}");
    let tpl = law::official_template().unwrap();
    well_formed(&tpl);
    {
        let out = fill(&tpl, &fills).unwrap();
        well_formed(&out.bytes);
        let text = all_text(&out.bytes);
        for want in [
            "공유자전거법 일부개정법률안",
            "제2조제1항 중 “시장”을 “구청장”으로 한다.",
            "제4조를 다음과 같이 신설한다.",
            "제4조(보고) 사업자는 점검 결과를 시장에게 보고하여야 한다.",
            "부      칙",
            "이 법은 공포한 날부터 시행한다.",
            "신ㆍ구조문대비표",
            "점검 주기를 줄이려는 것임.",
        ] {
            assert!(text.contains(want), "「{want}」 없음\n{text}");
        }
        assert!(!text.contains("{{"), "빈칸이 남음");
        // 공식 서식에는 스타일이 다 있다
        assert!(out.notices.is_empty(), "{:?}", out.notices);
        let e = package::read(&out.bytes).unwrap();
        let x = package::text(&e, "Contents/section0.xml").unwrap();
        assert!(
            x.contains(r#"left="7086" right="7086" top="4535" bottom="4535""#),
            "쪽 여백: 좌우 25mm, 위아래 16mm"
        );
        // 다시 채워도(서식 재사용) 문제없다
        assert!(fill(&tpl, &fills).is_ok());
    }
}

#[test]
fn department_templates_from_original() {
    let tpls = files("crates/hwpx/tests/fixtures/tpl");
    assert_eq!(tpls.len(), 8);
    let p = sample_project();
    let (fills, _) = law::fills(&p, &Settings::default(), "20260101");
    for path in tpls {
        let bytes = std::fs::read(&path).unwrap();
        let mut e = package::read(&bytes).unwrap();
        let x = package::text(&e, "Contents/section0.xml").unwrap();
        // 본문 끝에 {{개정문}} 문단을 넣는다(누름틀은 section 단위 시험에서 본다)
        let ps = section::innermost_paragraphs(&x);
        let pid = ps
            .first()
            .and_then(|&(s, t)| section::attr_of(&x[s..t], "paraPrIDRef"))
            .unwrap_or_else(|| "0".into());
        let (s, t) = {
            let k = x.rfind("</hs:sec>").unwrap();
            (k, k)
        };
        let marked = format!(
            r#"<hp:p id="0" paraPrIDRef="{pid}" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0"><hp:t>{{{{개정문}}}}</hp:t></hp:run></hp:p>"#
        );
        let y = format!("{}{marked}{}", &x[..s], &x[t..]);
        package::set_text(&mut e, "Contents/section0.xml", y);
        let tpl = package::write(&e).unwrap();
        let out = fill(&tpl, &fills).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        well_formed(&out.bytes);
        let text = all_text(&out.bytes);
        assert!(
            text.contains("제2조제1항 중 “시장”을 “구청장”으로 한다."),
            "{}",
            path.display()
        );
        // 미리보기는 빠진다
        assert!(
            !package::read(&out.bytes)
                .unwrap()
                .iter()
                .any(|e| e.name.starts_with("Preview/"))
        );
    }
}

#[test]
fn template_check_blocks_bad_marks() {
    let tpl = law::official_template().unwrap();
    let mut e = package::read(&tpl).unwrap();
    let x = package::text(&e, "Contents/section0.xml").unwrap();
    // 개정문 빈칸을 다른 글과 섞고, 오타 빈칸을 넣는다
    let y = x
        .replace("<hp:t>{{개정문}}</hp:t>", "<hp:t>앞 글 {{개정문}}</hp:t>")
        .replace(
            "<hp:t>{{부칙}}</hp:t>",
            "<hp:t>{{부칙}} {{제안이우}}</hp:t>",
        );
    package::set_text(&mut e, "Contents/section0.xml", y);
    let bad = package::write(&e).unwrap();
    let (fills, _) = law::fills(&sample_project(), &Settings::default(), "20260101");
    let err = fill(&bad, &fills).unwrap_err().to_string();
    assert!(err.contains("한 문단에 혼자"), "{err}");
    assert!(ordinance_hwpx::check(&tpl, &fills).is_ok());
    assert!(fill(b"not a zip", &fills).is_err());
}
