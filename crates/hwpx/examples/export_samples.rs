//! 사람이 한글에서 열어 볼 시험 파일을 만든다: `cargo run -p ordinance-hwpx --example export_samples`
//! 결과는 `sample/hwpx_out/`.

use std::path::Path;

use ordinance_core::amend::Settings;
use ordinance_core::bill::{BillInfo, Submitter};
use ordinance_core::import::text::parse_lines;
use ordinance_core::model::*;
use ordinance_core::notice::{Issuer, NoticeInfo};
use ordinance_core::ops;
use ordinance_hwpx::{bill, fill, law, ordinance, package};

fn project(src: &str, work: WorkKind) -> Project {
    let mut next = 1;
    let body = parse_lines(src.lines(), &mut next);
    let doc = Doc {
        title: "공유자전거법".into(),
        body,
        ..Default::default()
    };
    Project {
        proposal: Proposal {
            reason: "공유자전거 점검과 보고 제도를 정비하려는 것임.".into(),
            main_points:
                "가. 점검 주기를 매주로 함(안 제3조).\n나. 점검 결과 보고 제도를 신설함(안 제4조)."
                    .into(),
        },
        ..Project::new(
            work,
            LawKind::Statute("법률".into()),
            "공유자전거법".into(),
            doc.clone(),
            doc,
            next,
        )
    }
}

const SRC: &str = "제1조(목적) 이 법은 공유자전거의 이용을 활성화함을 목적으로 한다.
제2조(신고) ① 사업자는 시장에게 신고하여야 한다.
② 신고 사항은 다음 각 호와 같다.
1. 상호
2. 주소
③ 삭제
제3조(점검) 사업자는 매월 자전거를 점검하여야 한다. 다만, 새 자전거는 3개월 동안 점검하지 아니할 수 있다.";

fn partial() -> Project {
    let p = project(SRC, WorkKind::Partial);
    let id = |p: &Project, j: usize, h: usize| p.current.body[j].children[h].id;
    let p = ops::set_text(&p, id(&p, 1, 0), "사업자는 구청장에게 신고하여야 한다.").unwrap();
    let p = ops::set_text(&p, id(&p, 2, 0), "사업자는 매주 자전거를 점검하여야 한다. 다만, 새 자전거는 6개월 동안 점검하지 아니할 수 있다.").unwrap();
    let ho2 = p.current.body[1].children[1].children[1].id;
    let (p, ho3) = ops::insert_after(&p, ho2, Kind::Ho).unwrap();
    let p = ops::set_text(&p, ho3, "대표자 성명").unwrap();
    let (p, j) = ops::insert_after(&p, p.current.body[2].id, Kind::Jo).unwrap();
    let p = ops::set_title(&p, j, Some("보고")).unwrap();
    let hj = find(&p.revised.body, j).unwrap().children[0].id;
    ops::set_text(&p, hj, "사업자는 점검 결과를 시장에게 보고하여야 한다.").unwrap()
}

/// 봉화군 노인건강증진비 지원 조례 일부개정(사용자 견본 입법예고문과 같은 개정). 생략된 항·호는 아무 글.
const ELDER: &str = "제3조(지원대상자) 노인건강증진비 지원대상자는 지원기준일 현재 봉화군(이하 “군”이라 한다)에 주민등록을 두고 거주하는 70세 이상의 군민으로 한다. 다만, 사회복지시설 입소자는 제외한다.
제7조(카드의 사용) ① 카드는 봉화군과 협약이 체결된 관내 목욕장업소 및 이ㆍ미용업소(이하 “가맹점”이라 한다)에서만 사용할 수 있다.
② 둘째 항이다.
③ 셋째 항이다.
④ 넷째 항이다.
제9조(업무협약 체결) ① 군수는 목욕장업소 및 이ㆍ미용업소를 운영하는 사업주(이하 “사업주”라 한다) 및 카드발급 금융업체와 「노인건강증진비 복지이용권(바우처)카드 지원 업무협약」을 체결하고, 그 협약 내용에 따라 사업비와 수수료를 지급할 수 있다.
② 둘째 항이다.
제11조(가맹점 지정 및 관리 등) ① 첫째 항이다.
② 가맹점 등록사항을 변경하거나 해지하고자 하는 자는 별지 제5호의 서식의 복지이용권(바우처)카드 등록 변경ㆍ해지 신청서를 군수에게 제출해야 한다.
제12조(가맹점 지정의 취소) 군수는 다음 각 호의 어느 하나에 해당하는 경우에는 가맹점 지정을 취소하거나 그 밖의 필요한 조치를 할 수 있다.
1. 첫째 호이다.
2. 목욕 및 이ㆍ미용 서비스 제공없이 복지이용권(바우처)카드를 결제하는 경우
3. 셋째 호이다.";

fn elder() -> Project {
    let mut p = project(ELDER, WorkKind::Partial);
    let name = "봉화군 노인건강증진비 지원 조례";
    p.meta.law_kind = LawKind::Local("조례".into());
    p.meta.law_name = name.into();
    p.current.title = name.into();
    p.revised.title = name.into();
    p.proposal = Proposal {
        reason: "세탁업소를 가맹점에 더하려는 것임.".into(),
        main_points: "가. 카드 사용처에 세탁업소 추가(안 제7조 등).".into(),
    };
    let jo = |p: &Project, n: u32| {
        p.current
            .body
            .iter()
            .find(|x| x.number.map(|v| v.main) == Some(n))
            .unwrap()
            .clone()
    };
    let edit = |p: &Project, id: NodeId, from: &str, to: &str| {
        let t = find(&p.revised.body, id).unwrap().text.replace(from, to);
        ops::set_text(p, id, &t).unwrap()
    };
    let p = edit(
        &p,
        jo(&p, 3).children[0].id,
        "봉화군(이하 “군”이라 한다)",
        "봉화군",
    );
    let p = edit(
        &p,
        jo(&p, 7).children[0].id,
        "목욕장업소 및 이ㆍ미용업소",
        "목욕장업소, 이ㆍ미용업소 및 세탁업소",
    );
    let p = edit(
        &p,
        jo(&p, 9).children[0].id,
        "목욕장업소 및 이ㆍ미용업소",
        "목욕장업소, 이ㆍ미용업소 및 세탁업소",
    );
    let p = edit(&p, jo(&p, 11).children[1].id, "별지 제5호의", "별지 제5호");
    edit(
        &p,
        jo(&p, 12).children[0].children[1].id,
        "목욕 및 이ㆍ미용",
        "목욕, 이ㆍ미용 및 세탁",
    )
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join("sample/hwpx_out");
    std::fs::create_dir_all(&out).unwrap();
    let official = law::official_template().unwrap();
    std::fs::write(out.join("0_공식서식_시안.hwpx"), &official).unwrap();
    let s = Settings::default();

    let (f, _) = law::fills(&partial(), &s, "20260101");
    let o = fill(&official, &f).unwrap();
    std::fs::write(out.join("1_일부개정_공식서식.hwpx"), &o.bytes).unwrap();
    println!("1: {:?}", o.notices);

    let mut en = project(SRC, WorkKind::Enactment);
    en.current = Doc::default();
    let (f, _) = law::fills(&en, &s, "20260101");
    let o = fill(&official, &f).unwrap();
    std::fs::write(out.join("2_제정_대비표없음.hwpx"), &o.bytes).unwrap();

    // 스타일이 없는 부서 서식 흉내: 원본 양식 하나 끝에 빈칸 문단
    let dep =
        std::fs::read(root.join("crates/hwpx/tests/fixtures/tpl/COM_TMPT_ATFM.hwpx")).unwrap();
    let mut e = package::read(&dep).unwrap();
    let x = package::text(&e, "Contents/section0.xml").unwrap();
    let k = x.rfind("</hs:sec>").unwrap();
    let marks: String = ["{{법령안명}}", "{{개정문}}", "{{부칙}}", "{{대비표}}"]
        .iter()
        .map(|m| format!(r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0"><hp:t>{m}</hp:t></hp:run></hp:p>"#))
        .collect();
    package::set_text(
        &mut e,
        "Contents/section0.xml",
        format!("{}{marks}{}", &x[..k], &x[k..]),
    );
    let dep_tpl = package::write(&e).unwrap();
    let (f, _) = law::fills(&partial(), &s, "20260101");
    let o = fill(&dep_tpl, &f).unwrap();
    std::fs::write(out.join("3_부서서식_스타일없음.hwpx"), &o.bytes).unwrap();
    println!("3: {:?}", o.notices);
    let (f, _) = law::fills(&elder(), &s, "20260101");
    let o = fill(&official, &f).unwrap();
    std::fs::write(out.join("4_조례_노인건강증진비.hwpx"), &o.bytes).unwrap();
    let info = NoticeInfo {
        local: "봉화군".into(),
        notice_no: "2026-960".into(),
        date: "20261008".into(),
        ..Default::default()
    };
    let (f, w) = ordinance::fills(&elder(), &s, &info, "20260101");
    let o = fill(&ordinance::template().unwrap(), &f).unwrap();
    std::fs::write(out.join("5_입법예고_노인건강증진비.hwpx"), &o.bytes).unwrap();
    println!("5: {w:?} {:?}", o.notices);
    let council = NoticeInfo {
        notice_no: "2026-19".into(),
        date: "20261014".into(),
        extra_basis: "「봉화군의회 회의규칙」 제19조의2".into(),
        issuer: Issuer::Council {
            proposer: "홍길동".into(),
        },
        ..info
    };
    let (f, w) = ordinance::fills(&elder(), &s, &council, "20260101");
    let o = fill(&ordinance::template().unwrap(), &f).unwrap();
    std::fs::write(out.join("6_의회입법예고_노인건강증진비.hwpx"), &o.bytes).unwrap();
    println!("6: {w:?} {:?}", o.notices);
    let head_bill = BillInfo {
        local: "봉화군".into(),
        date: "20261105".into(),
        laws: "「노인복지법」 제4조".into(),
        budget: "별도 조치 필요 없음".into(),
        consult: "1) 규제심사: 해당 없음\n2) 성별영향평가: 해당 없음".into(),
        notice_from: "20261008".into(),
        notice_to: "20261028".into(),
        ..Default::default()
    };
    let (f, w) = bill::fills(&elder(), &s, &head_bill, "20260101");
    let o = fill(&bill::template().unwrap(), &f).unwrap();
    std::fs::write(out.join("7_군수제출의안_노인건강증진비.hwpx"), &o.bytes).unwrap();
    println!("7: {w:?} {:?}", o.notices);
    let member = BillInfo {
        by: Submitter::Member {
            movers: vec!["홍길동".into(), "김철수".into()],
            supporters: vec!["이영희".into(), "박민수".into()],
        },
        consult: String::new(),
        notice_from: "20261014".into(),
        notice_to: "20261019".into(),
        ..head_bill
    };
    let (f, w) = bill::fills(&elder(), &s, &member, "20260101");
    let o = fill(&bill::template().unwrap(), &f).unwrap();
    std::fs::write(out.join("8_의원발의의안_노인건강증진비.hwpx"), &o.bytes).unwrap();
    println!("8: {w:?} {:?}", o.notices);
    println!("저장: {}", out.display());
}
