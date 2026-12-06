//! 대비표 시험. 예문은 `docs/comparison-table-rules.md`.

use crate::amend::Settings;
use crate::compare::table;
use crate::import::text::parse_lines;
use crate::model::*;
use crate::ops;

fn law(src: &str) -> Project {
    let mut next = 1;
    let body = parse_lines(src.lines(), &mut next);
    let doc = Doc {
        title: "시험법".into(),
        body,
        ..Default::default()
    };
    Project::new(
        WorkKind::Partial,
        LawKind::Statute("법률".into()),
        "시험법".into(),
        doc.clone(),
        doc,
        next,
    )
}

fn node_id(p: &Project, jo: u32, hang: Option<u32>) -> NodeId {
    let j = p
        .current
        .body
        .iter()
        .find(|n| n.number.map(|x| x.main) == Some(jo))
        .unwrap();
    match hang {
        None => j.id,
        Some(h) => {
            j.children
                .iter()
                .find(|c| c.number.map(|x| x.main) == Some(h))
                .unwrap()
                .id
        }
    }
}

fn rows(p: &Project) -> Vec<(String, String)> {
    table(p, &Settings::default()).plain()
}

const BASE: &str = "\
제3조(점검) 사업자는 매월 자전거를 점검하여야 한다. 다만, 새 자전거는 3개월 동안 점검하지 아니할 수 있다.
제5조(보고) ① 첫째 항이다.
② 둘째 항은 시장에게 낸다.
③ 셋째 항이다.
제6조(위임) 필요한 사항은 대통령령으로 정한다.";

#[test]
fn underline_and_dashes() {
    // 6절 예시. 줄표 수: 바뀐 글자가 현행 칸과 같은 줄, 넘지 않는 가로 위치에서 시작하도록(칸 폭 21261 어림)
    let p = law(BASE);
    let h = node_id(&p, 3, Some(1));
    let t = find(&p.revised.body, h)
        .unwrap()
        .text
        .replace("매월", "매주")
        .replace("3개월", "6개월");
    let p = ops::set_text(&p, h, &t).unwrap();
    assert_eq!(
        rows(&p),
        [(
            "제3조(점검) 사업자는 _매월_ 자전거를 점검하여야 한다. 다만, 새 자전거는 _3개월_ 동안 점검하지 아니할 수 있다.".to_string(),
            "제3조(점검) ------ _매주_ -----------------------. 다만, ------- _6개월_ --------------------------.".to_string()
        )]
    );
}

#[test]
fn unchanged_neighbors_grouped() {
    let p = law(BASE);
    let p = ops::set_text(&p, node_id(&p, 5, Some(2)), "둘째 항은 구청장에게 낸다.").unwrap();
    assert_eq!(
        rows(&p),
        [
            (
                "제5조(보고) ① (생  략)".to_string(),
                "제5조(보고) ① (현행과 같음)".to_string()
            ),
            (
                "② 둘째 항은 _시장_에게 낸다.".to_string(),
                "② ------- _구청장_-------.".to_string()
            ),
            ("③ (생  략)".to_string(), "③ (현행과 같음)".to_string()),
        ]
    );
}

#[test]
fn jo_deleted_shows_only_mark() {
    let p = law(BASE);
    let p = ops::delete(&p, node_id(&p, 6, None)).unwrap();
    assert_eq!(
        rows(&p),
        [(
            "_제6조(위임) 필요한 사항은 대통령령으로 정한다._".to_string(),
            "_<삭  제>_".to_string()
        )]
    );
}

#[test]
fn new_hang_and_pushed_number() {
    let p = law(BASE);
    let (p, h) = ops::insert_after(&p, node_id(&p, 5, Some(2)), Kind::Hang).unwrap();
    let p = ops::set_text(&p, h, "새 항이다.").unwrap();
    assert_eq!(
        rows(&p),
        [
            (
                "제5조(보고) ①ㆍ② (생  략)".to_string(),
                "제5조(보고) ①ㆍ② (현행과 같음)".to_string()
            ),
            ("_<신  설>_".to_string(), "_③ 새 항이다._".to_string()),
            (
                "_③_ (생  략)".to_string(),
                "_④_ (현행 제3항과 같음)".to_string()
            ),
        ]
    );
}

#[test]
fn title_only_change() {
    let p = law(BASE);
    let p = ops::set_title(&p, node_id(&p, 6, None), Some("위임 등")).unwrap();
    assert_eq!(
        rows(&p),
        [(
            "제6조(_위임_) (생  략)".to_string(),
            "제6조(_위임 등_) (현행과 같음)".to_string()
        )]
    );
}

#[test]
fn proviso_added() {
    let p = law(BASE);
    let h = node_id(&p, 6, Some(1));
    let p = ops::set_text(
        &p,
        h,
        "필요한 사항은 대통령령으로 정한다. 다만, 긴급한 경우는 그러하지 아니하다.",
    )
    .unwrap();
    assert_eq!(
        rows(&p),
        [(
            "제6조(위임) 필요한 사항은 대통령령으로 정한다. _<단서 신설>_".to_string(),
            "제6조(위임) ------------------------------. _다만, 긴급한 경우는 그러하지 아니하다._"
                .to_string()
        )]
    );
}

#[test]
fn not_for_full_rewrite_work() {
    let mut p = law(BASE);
    p.meta.work_kind = WorkKind::Full;
    assert!(rows(&p).is_empty());
}

/// 봉화군 노인건강증진비 지원 조례 일부개정(사용자 견본 입법예고문)의 바뀐 조. 생략된 항·호는 아무 글.
const ELDER: &str = "\
제3조(지원대상자) 노인건강증진비 지원대상자는 지원기준일 현재 봉화군(이하 “군”이라 한다)에 주민등록을 두고 거주하는 70세 이상의 군민으로 한다. 다만, 사회복지시설 입소자는 제외한다.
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

#[test]
fn ordinance_elder_like_human() {
    let mut p = law(ELDER);
    p.meta.law_kind = LawKind::Local("조례".into());
    let edit = |p: &Project, id: NodeId, from: &str, to: &str| {
        let t = find(&p.revised.body, id).unwrap().text.replace(from, to);
        ops::set_text(p, id, &t).unwrap()
    };
    let p = edit(
        &p,
        node_id(&p, 3, Some(1)),
        "봉화군(이하 “군”이라 한다)",
        "봉화군",
    );
    let p = edit(
        &p,
        node_id(&p, 7, Some(1)),
        "목욕장업소 및 이ㆍ미용업소",
        "목욕장업소, 이ㆍ미용업소 및 세탁업소",
    );
    let p = edit(
        &p,
        node_id(&p, 9, Some(1)),
        "목욕장업소 및 이ㆍ미용업소",
        "목욕장업소, 이ㆍ미용업소 및 세탁업소",
    );
    let p = edit(&p, node_id(&p, 11, Some(2)), "별지 제5호의", "별지 제5호");
    let j12 = node_id(&p, 12, None);
    let ho2 = find(&p.current.body, j12).unwrap().children[0].children[1].id;
    let p = edit(&p, ho2, "목욕 및 이ㆍ미용", "목욕, 이ㆍ미용 및 세탁");
    // 사람이 쓴 개정문(견본 입법예고문)과 글자까지 같다
    let a = crate::amend::generate(&p, &Settings::default());
    let got: Vec<String> = a.sentences.iter().map(|s| s.text()).collect();
    assert_eq!(
        got,
        [
            "제3조 본문 중 “봉화군(이하 “군”이라 한다)”을 “봉화군”으로 한다.",
            "제7조제1항 중 “목욕장업소 및 이ㆍ미용업소”를 “목욕장업소, 이ㆍ미용업소 및 세탁업소”로 한다.",
            "제9조제1항 중 “목욕장업소 및 이ㆍ미용업소”를 “목욕장업소, 이ㆍ미용업소 및 세탁업소”로 한다.",
            "제11조제2항 중 “별지 제5호의”를 “별지 제5호”로 한다.",
            "제12조제2호 중 “목욕 및 이ㆍ미용”을 “목욕, 이ㆍ미용 및 세탁”으로 한다.",
        ]
    );
    // 대비표: 밑줄 글은 사람 표와 같고, 줄표 수는 사람 표와 2개 안(제3조는 「다만,」을 남기는 우리 규칙이라 첫 덩어리만 본다)
    let human: [(&str, &[usize]); 5] = [
        ("봉화군", &[37]),
        ("목욕장업소, 이ㆍ미용업소 및 세탁업소", &[29, 29]),
        ("목욕장업소, 이ㆍ미용업소 및 세탁업소", &[5, 149]),
        ("별지 제5호", &[41, 69]),
        ("목욕, 이ㆍ미용 및 세탁", &[44]),
    ];
    let revised: Vec<String> = rows(&p)
        .into_iter()
        .map(|(_, r)| r)
        .filter(|r| r.contains('_') && r.contains('-'))
        .collect();
    assert_eq!(revised.len(), human.len(), "{revised:?}");
    for (r, (under, dashes)) in revised.iter().zip(human) {
        assert!(r.contains(&format!("_{under}_")), "{r}");
        let got: Vec<usize> = r
            .split(|c: char| c != '-')
            .filter(|x| !x.is_empty())
            .map(str::len)
            .collect();
        for (g, h) in got.iter().zip(dashes) {
            assert!(g.abs_diff(*h) <= 2, "{r}: 우리 {got:?} 사람 {dashes:?}");
        }
    }
}

/// 이미 삭제된 조가 뒤 번호 밀기로 번호만 바뀌면 대비표에도 행이 있다(개정문 「제4조를 제5조로」와 같은 조).
#[test]
fn already_deleted_jo_renumbered_has_row() {
    let p = law("제3조(점검) 점검한다.\n제4조 삭제\n제5조(위임) 위임한다.");
    let (p, new) = ops::insert_after(&p, node_id(&p, 3, None), Kind::Jo).unwrap();
    let p = ops::set_shift_after(&p, new, true).unwrap();
    let h = find(&p.revised.body, new).unwrap().children[0].id;
    let p = ops::set_text(&p, h, "넣은 조다.").unwrap();
    let r = rows(&p);
    assert!(
        r.contains(&("_제4조_ 삭  제".to_string(), "_제5조_ 삭  제".to_string())),
        "{r:?}"
    );
    let a = crate::amend::generate(&p, &Settings::default());
    assert!(
        crate::amend::crosscheck::check_table(&p, &a).is_empty(),
        "{:?}",
        crate::amend::crosscheck::check_table(&p, &a)
    );
}

#[test]
fn first_ho_rows_are_new() {
    // 항에 호를 처음 달면 새 호는 「<신  설>」 행이어야 한다(번호 없는 「(생  략)」 행이 아님).
    let p =
        law("제1조(목적) 목적이다.\n제3조(등록) 사업자는 다음 사항을 시장에게 등록하여야 한다.");
    let h = node_id(&p, 3, None);
    let h = p.current.body.iter().find(|n| n.id == h).unwrap().children[0].id;
    let (p, x) = ops::insert_at(&p, Some(h), 0, Kind::Ho).unwrap();
    let (p, y) = ops::insert_after(&p, x, Kind::Ho).unwrap();
    let p = ops::set_text(&ops::set_text(&p, x, "상호").unwrap(), y, "주소").unwrap();
    assert_eq!(
        rows(&p),
        [
            (
                "제3조(등록) (생  략)".to_string(),
                "제3조(등록) (현행과 같음)".to_string()
            ),
            (
                "_<신  설>_".to_string(),
                "_1. 상호_ / _2. 주소_".to_string()
            ),
        ]
    );
}
