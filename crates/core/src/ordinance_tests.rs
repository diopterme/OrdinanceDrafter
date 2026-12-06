//! 조례 정답 예문. 정답은 사용자가 준 봉화군 입법예고문 견본(`sample/sample_hwpx`)의 글 그대로다.
//! 견본과 일부러 다르게 하는 곳은 그 자리에 까닭을 적었다.

use crate::addenda::{self, EffDate};
use crate::amend::{Settings, generate};
use crate::compare::table;
use crate::import::text::{parse_lines, read_text_file};
use crate::model::*;
use crate::ops;

fn ordinance(name: &str, work: WorkKind, src: &str) -> Project {
    let mut next = 1;
    let body = parse_lines(src.lines(), &mut next);
    let doc = Doc {
        title: name.into(),
        body,
        ..Default::default()
    };
    Project::new(
        work,
        LawKind::Local("조례".into()),
        name.into(),
        if work == WorkKind::Enactment {
            Doc {
                title: name.into(),
                ..Default::default()
            }
        } else {
            doc.clone()
        },
        doc,
        next,
    )
}

fn addenda_lines(p: &Project) -> Vec<String> {
    let a = addenda::generate(p, &Settings::default(), "20260101");
    assert!(a.warnings.is_empty(), "{:?}", a.warnings);
    a.lines
}

fn dash_runs(s: &str) -> Vec<usize> {
    s.split(|c: char| c != '-')
        .filter(|x| !x.is_empty())
        .map(str::len)
        .collect()
}

/// 소상공인 지원에 관한 조례 일부개정. 생략된 항은 아무 글.
#[test]
fn small_business_partial() {
    let src = "\
제4조(특례보증) ① 첫째 항이다.
② 둘째 항이다.
③ 제1항에 따른 특례보증 한도는 소상공인 1명에 대하여 3천만원이내로 한다.
④ 넷째 항이다.";
    let p = ordinance("봉화군 소상공인 지원에 관한 조례", WorkKind::Partial, src);
    let h3 = p.current.body[0].children[2].id;
    let p = ops::set_text(
        &p,
        h3,
        "제1항에 따른 특례보증 한도는 소상공인 1명에 대하여 4천만원 이내로 한다.",
    )
    .unwrap();

    let a = generate(&p, &Settings::default());
    assert!(a.warnings.is_empty(), "{:?}", a.warnings);
    assert_eq!(a.title, "봉화군 소상공인 지원에 관한 조례 일부개정조례안");
    assert_eq!(
        a.lead,
        "봉화군 소상공인 지원에 관한 조례 일부를 다음과 같이 개정한다."
    );
    let got: Vec<String> = a.sentences.iter().map(|s| s.text()).collect();
    assert_eq!(
        got,
        ["제4조제3항 중 “3천만원이내”를 “4천만원 이내”로 한다."]
    );
    assert_eq!(addenda_lines(&p), ["이 조례는 공포한 날부터 시행한다."]);

    let rows = table(&p, &Settings::default()).plain();
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert_eq!(
        rows[0],
        (
            "제4조(특례보증) ①ㆍ② (생  략)".to_string(),
            "제4조(특례보증) ①ㆍ② (현행과 같음)".to_string()
        )
    );
    assert_eq!(
        rows[1].0,
        "③ 제1항에 따른 특례보증 한도는 소상공인 1명에 대하여 _3천만원이내_로 한다."
    );
    assert!(
        rows[1].1.starts_with("③ -") && rows[1].1.contains("_4천만원 이내_"),
        "{}",
        rows[1].1
    );
    // 견본 줄표 42개, 5개. 1~2개 차이는 맞음으로 본다(2026-11-25 결정).
    for (g, h) in dash_runs(&rows[1].1).iter().zip([42, 5]) {
        assert!(
            g.abs_diff(h) <= 2,
            "우리 {:?} 견본 [42, 5]",
            dash_runs(&rows[1].1)
        );
    }
    assert_eq!(
        rows[2],
        ("④ (생  략)".to_string(), "④ (현행과 같음)".to_string())
    );
}

/// 아동ㆍ여성안전 지역연대 운영 조례 폐지.
#[test]
fn repeal_says_i_reul() {
    let name = "봉화군 아동ㆍ여성안전 지역연대 운영 조례";
    let p = ordinance(
        name,
        WorkKind::Repeal,
        "제1조(목적) 이 조례는 시험을 목적으로 한다.",
    );
    let a = generate(&p, &Settings::default());
    assert!(a.warnings.is_empty(), "{:?}", a.warnings);
    // 견본 제목 줄은 「… 조례 폐지 조례안」(띄어 씀)이지만, 같은 견본 의견서와 법제처 서식은 「폐지조례안」이다.
    assert_eq!(
        a.title,
        "봉화군 아동ㆍ여성안전 지역연대 운영 조례 폐지조례안"
    );
    assert_eq!(
        a.lead,
        "봉화군 아동ㆍ여성안전 지역연대 운영 조례는 이를 폐지한다."
    );
    assert!(a.sentences.is_empty());
    assert_eq!(addenda_lines(&p), ["이 조례는 공포한 날부터 시행한다."]);
}

/// 중증장애인 바우처 지원 조례 제정(견본 제1조~제5조).
#[test]
fn enactment_body_and_dated_addendum() {
    let src = "\
제1조(목적) 이 조례는 ｢장애인복지법｣ 제6조 및 제9조에 의거 중증장애인 바우처 지원에 필요한 사항을 규정함으로써 봉화군 중증장애인의 복지 증진에 이바지함을 목적으로 한다.
제2조(정의) 이 조례에서 사용하는 용어의 뜻은 다음 각 호와 같다.
1. “중증장애인”이란 ｢장애인연금법｣ 제2조제1호 및 같은 법 시행령 제2조에 따른 사람을 말한다.
2. “바우처”란 중증장애인에게 지원하는 사회보장적 금전을 말한다.
제3조(지원대상 및 지원금액) 바우처는 봉화군에 주민등록을 둔 장애인연금 수급자인 중증장애인에게 지원하며 지원금액은 월 10만원으로 한다.
제4조(지원신청) ① 바우처를 지원받고자 하는 중증장애인은 별지 제1호 서식의 신청서 및 다음 각 호의 서류를 첨부하여 주소지 관할 읍ㆍ면장에게 제출하여야 한다.
1. 주민등록등본 1부.
2. 장애인연금 대상자 확인서 1부.
② 제1항에 따른 서류는 ｢전자정부법｣ 제36조제1항에 의거 행정정보의 공동이용을 통하여 담당 공무원이 확인하고 그 서류의 제출로 갈음할 수 있으나, 신청인이 확인에 동의하지 아니하는 경우에는 해당 서류를 직접 제출하도록 하여야 한다.
제5조(지원결정) ① 신청서를 접수한 읍ㆍ면장은 제3조에 따른 지원대상에 해당하는지 확인하고, 그 신청서와 명부를 매월 25일까지 군수에게 제출하여야 한다. 다만, 25일이 토요일 또는 공휴일인 경우에는 그 전날의 근무일에 기한이 만료하는 것으로 본다.
② 군수는 제출 서류를 확인하여 지원 여부를 결정하고 신청인과 관할 읍ㆍ면장에게 그 결과를 통지하여야 한다.";
    let mut p = ordinance(
        "봉화군 중증장애인 바우처 지원 조례",
        WorkKind::Enactment,
        src,
    );
    let a = generate(&p, &Settings::default());
    assert!(a.warnings.is_empty(), "{:?}", a.warnings);
    assert_eq!(a.title, "봉화군 중증장애인 바우처 지원 조례안");
    assert!(a.lead.is_empty());
    let got: Vec<String> = a.plain().lines().skip(1).map(String::from).collect();
    let want: Vec<String> = src.lines().map(String::from).collect();
    assert_eq!(got, want);
    // 견본은 조가 하나인데도 「제1조(시행일)」을 붙였다. 법제처 기준(조가 하나면 조 머리 없음)을 따른다.
    p.addendum.effective.default = EffDate::On("20270401".into());
    assert_eq!(
        addenda_lines(&p),
        ["이 조례는 2027년 4월 1일부터 시행한다."]
    );
}

/// 폐지 견본에 붙은 현행 전문(자치법규정보시스템 글 모양). 일부 조만.
const CURRENT_TEXT: &str = "\
봉화군 아동ㆍ여성안전 지역연대 운영 조례
(    제정) 2013.12.26 조례 제1966호
(일부개정) 2016.11.21 조례 제2095호
(일부개정) 2017.12.21 조례 제2155호
제1조(목적) 이 조례는 봉화군 아동·청소년·여성안전 지역연대의 운영에 관한 기본적인 사항을 규정함을 목적으로 한다. <개정 2017.12.21.>
제3조(군수의 책무) ① 봉화군수(이하 “군수”라 한다)는 책무를 성실히 이행하여야 한다. <개정 2017.12.21.>
  ④ 군수는 계획을 매년 수립하여 시행하되, 시행계획에는 다음 각 호의 사항이 포함되어야 한다.<개정 2017.12.21.>
  1. 아동·청소년·여성폭력 예방과 피해자 보호에 필요한 시책<개정 2017.12.21.>
  2. 아동·청소년·여성폭력 예방교육과 홍보에 관한 사항<개정 2017.12.21.>
  ⑤ 군수는 필요한 때에는 공공기관, 법인 또는 단체에 협조를 요청할 수 있다.
제6조(지역연대 운영위원회의 구성) ③ 위원은 군수가 위촉한다. 다만 부득이한 사유가 있는 경우에는 예외로 한다.<개정 2016.11.21., 2017.12.21.>
제19조(시행규칙) 이 조례의 시행에 관하여 필요한 사항은 규칙으로 정한다.
부칙(2013.12.26. 조례 제1966호)
이 조례는 공포한 날부터 시행한다.
부  칙(2016.11.21. 조례 제2095호)
이 조례는 공포한 날부터 시행한다.
부  칙(2016.12.21. 조례 제2155호)
이 조례는 공포한 날부터 시행한다";

#[test]
fn current_text_file_splits_addenda_and_history() {
    let mut next = 1;
    let doc = read_text_file(CURRENT_TEXT, &mut next);
    assert_eq!(doc.title, "봉화군 아동ㆍ여성안전 지역연대 운영 조례");
    // 제정ㆍ개정 연혁 줄과 부칙은 본문에 들어가지 않는다
    let jos: Vec<u32> = doc.body.iter().map(|n| n.number.unwrap().main).collect();
    assert_eq!(jos, [1, 3, 6, 19]);
    assert!(doc.body.iter().all(|n| n.kind == Kind::Jo));
    assert_eq!(
        doc.body[3].children.len(),
        1,
        "제19조 뒤에 부칙이 붙으면 안 됨"
    );

    // 「<개정 …>」은 글에서 떼어 이력으로
    let j1 = &doc.body[0];
    assert!(
        j1.children[0].text.ends_with("목적으로 한다."),
        "{}",
        j1.children[0].text
    );
    assert_eq!(j1.history, ["<개정 2017.12.21.>"]);
    let j3 = &doc.body[1];
    assert_eq!(
        j3.children[1].text,
        "군수는 계획을 매년 수립하여 시행하되, 시행계획에는 다음 각 호의 사항이 포함되어야 한다."
    );
    assert_eq!(j3.children[1].history, ["<개정 2017.12.21.>"]);
    assert_eq!(
        j3.children[1].children[0].text,
        "아동·청소년·여성폭력 예방과 피해자 보호에 필요한 시책"
    );
    let j6 = &doc.body[2];
    assert!(j6.children[0].text.ends_with("예외로 한다."));
    // 조 머리와 같은 줄의 이력은 조에 붙는다(제1조와 같은 규칙)
    assert_eq!(j6.history, ["<개정 2016.11.21., 2017.12.21.>"]);

    let heads: Vec<(String, String)> = doc
        .addenda
        .iter()
        .map(|a| {
            a.header
                .as_ref()
                .map(|h| (h.promulgation_no.clone(), h.promulgation_date.clone()))
                .unwrap()
        })
        .collect();
    assert_eq!(
        heads,
        [
            ("제1966호".to_string(), "20131226".to_string()),
            ("제2095호".to_string(), "20161121".to_string()),
            ("제2155호".to_string(), "20161221".to_string()),
        ]
    );
    for a in &doc.addenda {
        assert!(
            a.body[0]
                .text
                .starts_with("이 조례는 공포한 날부터 시행한다"),
            "{a:?}"
        );
    }
}

#[test]
fn addendum_header_needs_brackets() {
    use crate::import::xml::addendum_header;
    assert!(addendum_header("부칙 이 조례는 2025. 1. 1.부터 시행한다.").is_none());
    assert!(addendum_header("부      칙").is_none());
    let h = addendum_header("부칙 <제12345호, 2025. 1. 1.>").unwrap();
    assert_eq!(
        (h.promulgation_no.as_str(), h.promulgation_date.as_str()),
        ("제12345호", "20250101")
    );
    let mut next = 1;
    let doc = read_text_file(
        "시험 조례\n(2013.12.26. 제정)\n제1조(목적) 이 조례는 시험한다.",
        &mut next,
    );
    assert_eq!((doc.title.as_str(), doc.body.len()), ("시험 조례", 1));
}

/// 예전 부칙 고치기[길라잡이 p.379, 기준 p.767–768].
fn with_old_addenda() -> Project {
    let src = "시험 조례\n(2013.12.26. 제정)\n제1조(목적) 이 조례는 시험한다.\n\
부  칙(2013.12.26. 조례 제1966호)\n제1조(시행일) 이 조례는 공포한 날부터 시행한다.\n제2조(유효기간) 이 조례는 2026년 12월 31일까지 효력을 가진다.\n\
부  칙(2016.11.21. 조례 제2095호)\n제1조(시행일) 이 조례는 공포한 날부터 시행한다.\n제2조(적용례) 제1조의 개정규정은 2017년 1월 1일까지 신청한 사람부터 적용한다.\n\
부  칙(2016.12.21. 조례 제2155호)\n이 조례는 2027년 1월 1일까지 효력을 가진다.";
    let mut next = 1;
    let doc = read_text_file(src, &mut next);
    let mut p = ordinance("시험 조례", WorkKind::Partial, "");
    p.current = doc.clone();
    p.revised = doc;
    p.next_id = next;
    p
}

fn set_in_addendum(p: &Project, a: usize, f: impl Fn(&Project) -> Option<Project>) -> Project {
    let id = p.revised.addenda[a].id;
    let q = crate::old_addenda::view(p, id).unwrap();
    crate::old_addenda::put_back(p, id, &f(&q).unwrap())
}

#[test]
fn old_addendum_sentences() {
    let p = with_old_addenda();
    let p = set_in_addendum(&p, 0, |q| {
        ops::set_text(
            q,
            q.revised.body[1].children[0].id,
            "이 조례는 2029년 12월 31일까지 효력을 가진다.",
        )
    });
    let p = set_in_addendum(&p, 1, |q| ops::delete(q, q.revised.body[1].id));
    let p = set_in_addendum(&p, 2, |q| {
        ops::set_text(
            q,
            q.revised.body[0].id,
            "이 조례는 2030년 1월 1일까지 효력을 가진다.",
        )
    });
    let a = generate(&p, &Settings::default());
    let lines: Vec<String> = a.sentences.iter().map(|s| s.text()).collect();
    assert_eq!(
        lines,
        [
            "부칙 제2조 중 “2026년”을 “2029년”으로 한다.",
            "조례 제2095호 시험 조례 일부개정조례 부칙 제2조를 삭제한다.",
            "조례 제2155호 시험 조례 일부개정조례 부칙 중 “2027년”을 “2030년”으로 한다.",
        ]
    );
    let t = table(&p, &Settings::default()).plain();
    assert_eq!(
        t[0],
        (
            "부칙 <제1966호, 2013. 12. 26.>".into(),
            "부칙 <제1966호, 2013. 12. 26.>".into()
        )
    );
    assert!(
        t[1].0.contains("_2026년_") && t[1].1.contains("_2029년_"),
        "{t:?}"
    );
    assert_eq!(t[2].0, "부칙 <제2095호, 2016. 11. 21.>");
    assert!(
        t.len() == 6 && t[5].0.contains("_2027년_") && t[5].1.contains("_2030년_"),
        "{t:#?}"
    );
}

#[test]
fn old_addendum_label_override() {
    let mut p = with_old_addenda();
    let id = p.revised.addenda[1].id;
    p = set_in_addendum(&p, 1, |q| {
        ops::set_text(
            q,
            q.revised.body[1].children[0].id,
            "제1조의 개정규정은 2018년 1월 1일까지 신청한 사람부터 적용한다.",
        )
    });
    p.choices
        .addendum_labels
        .insert(id, "조례 제2095호 시험 조례 일부개정조례(타법) 부칙".into());
    let a = generate(&p, &Settings::default());
    assert!(
        a.sentences[0]
            .text()
            .starts_with("조례 제2095호 시험 조례 일부개정조례(타법) 부칙 제2조 중 “2017년"),
        "{}",
        a.plain()
    );
}

/// 이미 고친 부칙을 다시 고치면 「(… 일부개정조례에 의하여 개정된 내용을 포함한다)」[기준 p.768 5), 길라잡이 p.380].
#[test]
fn old_addendum_amended_twice() {
    let src = "시험 조례\n(2013.12.26. 제정)\n제1조(목적) 이 조례는 시험한다.\n\
부  칙(2013.12.26. 조례 제1966호)\n제1조(시행일) 이 조례는 공포한 날부터 시행한다.\n제2조(유효기간) 이 조례는 2026년 12월 31일까지 효력을 가진다. <개정 2016. 11. 21., 2016. 12. 21., 시행 2017. 1. 1.> <타법개정 2018. 3. 3.>\n\
부  칙(2016.11.21. 조례 제2095호)\n이 조례는 공포한 날부터 시행한다.\n\
부  칙(2016.12.21. 조례 제2155호)\n이 조례는 공포한 날부터 시행한다.";
    let mut next = 1;
    let doc = read_text_file(src, &mut next);
    let mut p = ordinance("시험 조례", WorkKind::Partial, "");
    p.current = doc.clone();
    p.revised = doc;
    p.next_id = next;
    let p = set_in_addendum(&p, 0, |q| {
        ops::set_text(
            q,
            q.revised.body[1].children[0].id,
            "이 조례는 2029년 12월 31일까지 효력을 가진다.",
        )
    });
    assert_eq!(
        generate(&p, &Settings::default()).sentences[0].text(),
        "조례 제1966호 시험 조례 부칙(조례 제2155호 시험 조례 일부개정조례에 의하여 개정된 내용을 포함한다) 제2조 중 “2026년”을 “2029년”으로 한다."
    );
}

/// 별표 한 칸만 고치기[기준 p.771]. 칸을 못 가리키면 지금처럼 별표 전체.
#[test]
fn annex_one_cell() {
    use crate::annex_text::{AnnexText, Cell, Table};
    let cell = |row, col, text: &str| Cell {
        row,
        col,
        row_span: 1,
        col_span: 1,
        text: text.into(),
    };
    let text = |file: &str, fee: &str| AnnexText {
        file: file.into(),
        readable: true,
        paras: vec!["[별표 1] 사용료(제7조 관련)".into()],
        tables: vec![Table {
            rows: 2,
            cols: 2,
            cells: vec![
                cell(0, 0, "시 설"),
                cell(0, 1, "사 용 료"),
                cell(1, 0, "대 강 당"),
                cell(1, 1, fee),
            ],
        }],
    };
    let mut p = ordinance(
        "시험 조례",
        WorkKind::Partial,
        "제1조(목적) 이 조례는 시험한다.",
    );
    let (q, id) = ops::add_annex(
        &p,
        AnnexKind::Byeolpyo,
        Num::new(1, 0),
        "사용료",
        Some("a.hwpx".into()),
    );
    p = q.clone();
    p.current = q.revised.clone();
    p.current.annexes[0].content = Some(text("a.hwpx", "5,000원"));
    p.revised.annexes[0].content = Some(text("a.hwpx", "5,000원"));
    let mut r = ops::replace_annex_file(&p, id, "b.hwpx".into()).unwrap();
    r.revised.annexes[0].content = Some(text("b.hwpx", "7,000원"));
    assert_eq!(
        generate(&r, &Settings::default()).sentences[0].text(),
        "별표 1의 대강당의 사용료란 중 “5,000원”을 “7,000원”으로 한다."
    );
    r.revised.annexes[0].content.as_mut().unwrap().tables[0].rows = 3;
    assert_eq!(
        generate(&r, &Settings::default()).sentences[0].text(),
        "별표 1을 별지와 같이 한다."
    );
}
