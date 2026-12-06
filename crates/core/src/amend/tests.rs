//! 개정문 시험. 예문은 법제처 「법령 입안·심사 기준」(`docs/amendment-rules.md`의 [기준 p.N]).

use super::{Settings, generate};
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

/// 현행 번호로 노드 찾기: [(조,3), (항,2)].
fn id(p: &Project, path: &[(Kind, u32)]) -> NodeId {
    let mut list = &p.current.body;
    let mut found = None;
    for (k, n) in path {
        // 조는 장 아래에 있을 수 있어 깊이 찾는다
        let mut hit = None;
        walk(list, &mut |x, _| {
            if hit.is_none()
                && &x.kind == k
                && x.number.map(|v| v.main) == Some(*n)
                && x.number.unwrap().branch == 0
            {
                hit = Some(x);
            }
        });
        let x = hit.unwrap_or_else(|| panic!("{k:?} {n} 없음"));
        found = Some(x.id);
        list = &x.children;
    }
    found.unwrap()
}

fn jo(n: u32) -> (Kind, u32) {
    (Kind::Jo, n)
}
fn hang(n: u32) -> (Kind, u32) {
    (Kind::Hang, n)
}
fn ho(n: u32) -> (Kind, u32) {
    (Kind::Ho, n)
}

fn text(p: &Project) -> Vec<String> {
    let a = generate(p, &Settings::default());
    assert!(a.warnings.is_empty(), "{:?}", a.warnings);
    a.plain().lines().skip(2).map(String::from).collect()
}

const BASE: &str = "\
제1조(목적) 이 법은 시험을 목적으로 한다.
제2조(정의) ① 사업자는 시장에게 신고한다.
② 운영자는 다음 각 호와 같다.
1. 시장이 지정한 자
2. 그 밖의 자
제3조(등록) 사업자는 시장에게 등록하여야 한다.
제4조(점검) 사업자는 매월 점검하여야 한다. 다만, 새 자전거는 3개월 동안 점검하지 아니할 수 있다.
제5조(보고) ① 첫째 항이다.
② 둘째 항이다.
③ 셋째 항이다.
제6조(위임) 필요한 사항은 대통령령으로 정한다.";

#[test]
fn title_and_lead() {
    let a = generate(&law(BASE), &Settings::default());
    assert_eq!(a.title, "시험법 일부개정법률안");
    assert_eq!(a.lead, "시험법 일부를 다음과 같이 개정한다.");
    assert!(a.sentences.is_empty());
}

#[test]
fn word_change_strips_josa() {
    let p = law(BASE);
    let h = id(&p, &[jo(3), hang(1)]);
    let p = ops::set_text(&p, h, "사업자는 구청장에게 등록하여야 한다.").unwrap();
    assert_eq!(text(&p), ["제3조 중 “시장”을 “구청장”으로 한다."]);
}

#[test]
fn proviso_part() {
    let p = law(BASE);
    let h = id(&p, &[jo(4), hang(1)]);
    let p = ops::set_text(
        &p,
        h,
        "사업자는 매월 점검하여야 한다. 다만, 새 자전거는 6개월 동안 점검하지 아니할 수 있다.",
    )
    .unwrap();
    assert_eq!(text(&p), ["제4조 단서 중 “3개월”을 “6개월”로 한다."]);
}

#[test]
fn jo_title() {
    let p = law(BASE);
    let p = ops::set_title(&p, id(&p, &[jo(3)]), Some("신고")).unwrap();
    assert_eq!(text(&p), ["제3조의 제목 “(등록)”을 “(신고)”로 한다."]);
}

#[test]
fn new_jo_between() {
    let p = law(BASE);
    let (p, j) = ops::insert_after(&p, id(&p, &[jo(3)]), Kind::Jo).unwrap();
    let p = ops::set_title(&p, j, Some("점검")).unwrap();
    let h = find(&p.revised.body, j).unwrap().children[0].id;
    let p = ops::set_text(&p, h, "시장은 점검한다.").unwrap();
    assert_eq!(
        text(&p),
        [
            "제3조의2를 다음과 같이 신설한다.",
            "제3조의2(점검) 시장은 점검한다."
        ]
    );
}

#[test]
fn new_hang_at_end() {
    let p = law(BASE);
    let (p, h) = ops::insert_after(&p, id(&p, &[jo(5), hang(3)]), Kind::Hang).unwrap();
    let p = ops::set_text(&p, h, "넷째 항이다.").unwrap();
    assert_eq!(
        text(&p),
        ["제5조에 제4항을 다음과 같이 신설한다.", "④ 넷째 항이다."]
    );
}

#[test]
fn new_hang_in_middle_pushes_back() {
    // [기준 p.756] 제5조제3항을 제4항으로 하고, 같은 조에 제3항을 다음과 같이 신설한다.
    let p = law(BASE);
    let (p, h) = ops::insert_after(&p, id(&p, &[jo(5), hang(2)]), Kind::Hang).unwrap();
    let p = ops::set_text(&p, h, "새 항이다.").unwrap();
    assert_eq!(
        text(&p),
        [
            "제5조제3항을 제4항으로 하고, 같은 조에 제3항을 다음과 같이 신설한다.",
            "③ 새 항이다."
        ]
    );
}

#[test]
fn hidden_first_hang_gets_second() {
    // [기준 p.753]
    let p = law(BASE);
    let (p, h) = ops::insert_after(&p, id(&p, &[jo(6), hang(1)]), Kind::Hang).unwrap();
    let p = ops::set_text(&p, h, "새 항이다.").unwrap();
    assert_eq!(
        text(&p),
        [
            "제6조 제목 외의 부분을 제1항으로 하고, 같은 조에 제2항을 다음과 같이 신설한다.",
            "② 새 항이다."
        ]
    );
}

#[test]
fn neighbor_deletes_one_sentence() {
    // [기준 p.759] 제2조부터 제4조까지 및 제6조를 각각 삭제한다.
    let mut p = law(BASE);
    for n in [2, 3, 4, 6] {
        p = ops::delete(&p, id(&p, &[jo(n)])).unwrap();
    }
    assert_eq!(text(&p), ["제2조부터 제4조까지 및 제6조를 각각 삭제한다."]);
}

#[test]
fn same_change_two_places_in_jo() {
    // [기준 p.752] 같은 치환은 위치를 모아 「각각」
    let p = law(BASE);
    let a = id(&p, &[jo(2), hang(1)]);
    let b = id(&p, &[jo(2), hang(2), ho(1)]);
    let p = ops::set_text(&p, a, "사업자는 구청장에게 신고한다.").unwrap();
    let p = ops::set_text(&p, b, "구청장이 지정한 자").unwrap();
    assert_eq!(
        text(&p),
        ["제2조제1항 및 같은 조 제2항제1호 중 “시장”을 각각 “구청장”으로 한다."]
    );
}

#[test]
fn two_kinds_in_one_jo_alternate_connectives() {
    // [기준 p.749] 구절마다 「같은 조」: …로 하고, 같은 조 제2항 중 …로 하며, 같은 조 제3항 중 …
    let p = law(BASE);
    let p = ops::set_title(&p, id(&p, &[jo(5)]), Some("보고 등")).unwrap();
    let p = ops::delete(&p, id(&p, &[jo(5), hang(2)])).unwrap();
    let p = ops::set_text(&p, id(&p, &[jo(5), hang(3)]), "셋째 항이 바뀌었다.").unwrap();
    assert_eq!(
        text(&p),
        [
            "제5조의 제목 “(보고)”를 “(보고 등)”으로 하고, 같은 조 제2항을 삭제하며, 같은 조 제3항 중 “항이다”를 “항이 바뀌었다”로 한다."
        ]
    );
}

#[test]
fn law_name_first() {
    let mut p = law(BASE);
    p.revised.title = "새시험법".into();
    assert_eq!(text(&p), ["제명 “시험법”을 “새시험법”으로 한다."]);
}

#[test]
fn bulk_term_one_sentence_at_first_jo() {
    // [기준 p.752] 제2조제1항, 제3조 및 제6조 중 “A”를 각각 “B”로 한다.
    let mut p = law(BASE);
    p.choices.bulk.push(BulkTerm {
        from: "사업자".into(),
        to: "운영사".into(),
    });
    for path in [
        vec![jo(2), hang(1)],
        vec![jo(3), hang(1)],
        vec![jo(4), hang(1)],
    ] {
        let h = id(&p, &path);
        let t = find(&p.revised.body, h)
            .unwrap()
            .text
            .replace("사업자", "운영사");
        p = ops::set_text(&p, h, &t).unwrap();
    }
    assert_eq!(
        text(&p),
        ["제2조제1항, 제3조 및 제4조 본문 중 “사업자”를 각각 “운영사”로 한다."]
    );
}

#[test]
fn shift_jo_pushes_next() {
    // [기준 p.756] 제4조 및 제5조를 각각 제5조 및 제6조로 하고, 제4조를 다음과 같이 신설한다.
    let p = law(BASE);
    let (p, j) = ops::insert_after(&p, id(&p, &[jo(3)]), Kind::Jo).unwrap();
    let p = ops::set_shift_after(&p, j, true).unwrap();
    let p = ops::set_title(&p, j, Some("새 조")).unwrap();
    let h = find(&p.revised.body, j).unwrap().children[0].id;
    let p = ops::set_text(&p, h, "새 내용이다.").unwrap();
    assert_eq!(
        text(&p),
        [
            "제4조부터 제6조까지를 각각 제5조부터 제7조까지로 하고, 제4조를 다음과 같이 신설한다.",
            "제4조(새 조) 새 내용이다."
        ]
    );
}

#[test]
fn move_jo() {
    let p = law(BASE);
    let j5 = id(&p, &[jo(5)]);
    let p = ops::move_to(&p, j5, None, 2).unwrap();
    assert_eq!(text(&p), ["제5조를 제2조의2로 한다."]);
}

#[test]
fn full_rewrite_by_ratio() {
    let p = law(BASE);
    let p = ops::set_text(
        &p,
        id(&p, &[jo(5), hang(2)]),
        "완전히 다른 새 문장으로 바꾼다.",
    )
    .unwrap();
    assert_eq!(
        text(&p),
        [
            "제5조제2항을 다음과 같이 한다.",
            "② 완전히 다른 새 문장으로 바꾼다."
        ]
    );
}

const HO3: &str = "제1조(지원) 다음 각 호의 사람을 지원한다.\n1. 가\n2. 나\n3. 다";

fn rewrite_jo1(mut p: Project) -> Project {
    let j = id(&p, &[jo(1)]);
    p.choices.rewrite.insert(j, Rewrite::Full);
    p
}

#[test]
fn full_rewrite_renumbers_moved_ho_from_one() {
    // 호 순서를 바꾸고 조 전체를 새로 쓰면 인용한 호는 1부터 다시 센다(가지번호·빈 번호 없음).
    let p = law(HO3);
    let h1 = id(&p, &[jo(1), hang(1), ho(1)]);
    let p = ops::move_down(&ops::move_down(&p, h1).unwrap(), h1).unwrap();
    assert_eq!(
        text(&rewrite_jo1(p)),
        [
            "제1조를 다음과 같이 한다.",
            "제1조(지원) 다음 각 호의 사람을 지원한다.",
            "1. 나",
            "2. 다",
            "3. 가"
        ]
    );

    let p = law(HO3);
    let h2 = id(&p, &[jo(1), hang(1), ho(2)]);
    let p = ops::move_up(&p, h2).unwrap();
    assert_eq!(
        text(&rewrite_jo1(p)),
        [
            "제1조를 다음과 같이 한다.",
            "제1조(지원) 다음 각 호의 사람을 지원한다.",
            "1. 나",
            "2. 가",
            "3. 다"
        ]
    );
}

#[test]
fn full_rewrite_drops_deleted_ho() {
    let p = law(HO3);
    let p = ops::delete(&p, id(&p, &[jo(1), hang(1), ho(2)])).unwrap();
    assert_eq!(
        text(&rewrite_jo1(p)),
        [
            "제1조를 다음과 같이 한다.",
            "제1조(지원) 다음 각 호의 사람을 지원한다.",
            "1. 가",
            "2. 다"
        ]
    );
}

#[test]
fn text_with_lower_items_is_outside_part() {
    let p = law(BASE);
    let p = ops::set_text(&p, id(&p, &[jo(2), hang(2)]), "관리자는 다음 각 호와 같다.").unwrap();
    assert_eq!(
        text(&p),
        ["제2조제2항 각 호 외의 부분 중 “운영자”를 “관리자”로 한다."]
    );
}

#[test]
fn two_renumber_groups_back_first() {
    // [기준 p.756] 제○조제6항을 제8항으로 하고, 제3항부터 제5항까지를 각각 제4항부터 제6항까지로 하며,
    // 같은 조에 제3항 및 제7항을 각각 다음과 같이 신설한다.
    let p = law("제1조(시험) ① 가\n② 나\n③ 다\n④ 라\n⑤ 마\n⑥ 바");
    let (p, a) = ops::insert_after(&p, id(&p, &[jo(1), hang(2)]), Kind::Hang).unwrap();
    let (p, b) = ops::insert_after(&p, id(&p, &[jo(1), hang(5)]), Kind::Hang).unwrap();
    let p = ops::set_text(&ops::set_text(&p, a, "새 다").unwrap(), b, "새 사").unwrap();
    assert_eq!(
        text(&p),
        [
            "제1조제6항을 제8항으로 하고, 제3항부터 제5항까지를 각각 제4항부터 제6항까지로 하며, 같은 조에 제3항 및 제7항을 각각 다음과 같이 신설한다.",
            "③ 새 다",
            "⑦ 새 사"
        ]
    );
}

#[test]
fn first_ho_all_new() {
    // [기준 p.754] 제3조에 각 호를 다음과 같이 신설한다.
    let p = law(BASE);
    let h = id(&p, &[jo(3), hang(1)]);
    let (p, x) = ops::insert_at(&p, Some(h), 0, Kind::Ho).unwrap();
    let (p, y) = ops::insert_after(&p, x, Kind::Ho).unwrap();
    let p = ops::set_text(&ops::set_text(&p, x, "상호").unwrap(), y, "주소").unwrap();
    assert_eq!(
        text(&p),
        [
            "제3조에 각 호를 다음과 같이 신설한다.",
            "1. 상호",
            "2. 주소"
        ]
    );
}

#[test]
fn moved_then_changed_refers_new_number() {
    // [기준 p.760] 제5조를 제2조의2로 하고, 제2조의2(종전의 제5조) 중 …
    let p = law(BASE);
    let j5 = id(&p, &[jo(5)]);
    let p = ops::move_to(&p, j5, None, 2).unwrap();
    let p = ops::set_title(&p, j5, Some("보고 등")).unwrap();
    assert_eq!(
        text(&p),
        ["제5조를 제2조의2로 하고, 제2조의2(종전의 제5조)의 제목 “(보고)”를 “(보고 등)”으로 한다."]
    );
}

#[test]
fn long_sentence_splits() {
    let mut p = law("제1조(시험) ① 가 나 다 라 마\n② 바 사 아 자 차\n③ 카 타 파 하 거");
    for (n, from, to) in [(1, "나", "너"), (2, "사", "서"), (3, "타", "터")] {
        let h = id(&p, &[jo(1), hang(n)]);
        let t = find(&p.revised.body, h).unwrap().text.replace(from, to);
        p = ops::set_text(&p, h, &t).unwrap();
    }
    let s = Settings {
        max_clauses: 2,
        ..Settings::default()
    };
    let a = generate(&p, &s);
    assert_eq!(a.sentences.len(), 2, "{}", a.plain());
    // [기준 p.749] 「…로 하고, 같은 조 제4항 중 …」
    assert_eq!(
        a.sentences[0].text(),
        "제1조제1항 중 “나”를 “너”로 하고, 같은 조 제2항 중 “사”를 “서”로 한다."
    );
    // 나뉜 둘째 문장은 위치를 처음부터 쓴다
    assert_eq!(a.sentences[1].text(), "제1조제3항 중 “타”를 “터”로 한다.");
}

#[test]
fn annex_and_kinds() {
    let mut p = law(BASE);
    let (q, _) = ops::add_annex(
        &p,
        AnnexKind::Byeolpyo,
        Num::new(2, 2),
        "기준",
        Some("a.hwpx".into()),
    );
    p = q;
    assert_eq!(text(&p), ["별표 2의2를 별지와 같이 신설한다."]);
    p.meta.law_kind = LawKind::Statute("대통령령".into());
    assert_eq!(
        generate(&p, &Settings::default()).title,
        "시험법 일부개정령안"
    );
    p.meta.law_kind = LawKind::Local("조례".into());
    p.meta.work_kind = WorkKind::Repeal;
    let a = generate(&p, &Settings::default());
    assert_eq!(
        (a.title.as_str(), a.lead.as_str()),
        ("시험법 폐지조례안", "시험법은 이를 폐지한다.")
    );
}

#[test]
fn enactment_quotes_whole_body() {
    let mut p = law(BASE);
    p.meta.work_kind = WorkKind::Enactment;
    let a = generate(&p, &Settings::default());
    assert_eq!(a.title, "시험법안");
    let lines: Vec<String> = a.plain().lines().map(String::from).collect();
    assert_eq!(lines[1], "제1조(목적) 이 법은 시험을 목적으로 한다.");
    assert_eq!(lines[2], "제2조(정의) ① 사업자는 시장에게 신고한다.");
}

#[test]
fn proviso_and_back_added() {
    // [기준 p.754] 제3조에 단서를 다음과 같이 신설한다.
    let p = law(BASE);
    let h = id(&p, &[jo(3), hang(1)]);
    let p = ops::set_text(
        &p,
        h,
        "사업자는 시장에게 등록하여야 한다. 다만, 국가는 그러하지 아니하다.",
    )
    .unwrap();
    assert_eq!(
        text(&p),
        [
            "제3조에 단서를 다음과 같이 신설한다.",
            "다만, 국가는 그러하지 아니하다."
        ]
    );
    let p = ops::set_text(
        &p,
        h,
        "사업자는 시장에게 등록하여야 한다. 이 경우 서류를 낸다.",
    )
    .unwrap();
    assert_eq!(
        text(&p),
        [
            "제3조에 후단을 다음과 같이 신설한다.",
            "이 경우 서류를 낸다."
        ]
    );
}

const HO_LONG: &str = "제1조(정의) 이 법에서 사용하는 용어의 뜻은 다음과 같다.
1. “서비스”란 가사노동의 부담을 줄이기 위하여 청소, 세탁, 설거지 등을 지원하는 것을 말한다.
2. “관리사”란 가사노동의 부담을 줄이기 위하여 청소, 세탁, 설거지 등을 지원하는 사람을 말한다.
3. “비용”이란 가사노동의 부담을 줄이기 위하여 청소, 세탁, 설거지 등에 드는 돈을 말한다.";

#[test]
fn swapped_ho_is_not_a_full_rewrite() {
    // 순서만 바꾼 것은 글 고침이 아니다. 기본은 옮기기(가지번호).
    let p = law(HO_LONG);
    let p = ops::move_up(&p, id(&p, &[jo(1), ho(2)])).unwrap();
    assert_eq!(text(&p), ["제1조제1호를 제2호의2로 한다."]);
}

#[test]
fn swapped_ho_with_shift_is_exchange() {
    // [기준 p.764] 제7조 및 제10조를 각각 제10조 및 제7조로 한다. — 호에 맞춤
    let p = law(HO_LONG);
    let h1 = id(&p, &[jo(1), ho(1)]);
    let p = ops::move_up(&p, id(&p, &[jo(1), ho(2)])).unwrap();
    let p = ops::set_shift_after(&p, h1, true).unwrap();
    assert_eq!(
        text(&p),
        ["제1조제1호 및 제2호를 각각 제2호 및 제1호로 한다."]
    );
}

/// 되짚기(개정문을 현행에 적용 = 개정안)와 대비표 검사가 모두 깨끗한가.
fn round_trip_clean(p: &Project) {
    let a = generate(p, &Settings::default());
    let mut bad = super::replay::check(p);
    bad.extend(super::crosscheck::check_table(p, &a));
    assert!(bad.is_empty(), "{bad:?}\n{}", a.plain());
}

/// 항 하나뿐인 조(호가 딸림)의 글을 통째로 바꾸면 조째 인용한다. 항만 인용하면 조 머리 없는 「① …」이 된다.
#[test]
fn hidden_hang_with_ho_full_rewrite_quotes_jo() {
    let p = law(
        "제2조(정의) 이 조례에서 사용하는 용어의 뜻은 다음과 같다.\n1. 시장이 지정한 자\n2. 그 밖의 자",
    );
    let h = p.current.body[0].children[0].id;
    let p = ops::set_text(&p, h, "이 줄은 시험을 위하여 새로 쓴 문장으로 한다.").unwrap();
    assert_eq!(
        text(&p),
        [
            "제2조를 다음과 같이 한다.",
            "제2조(정의) 이 줄은 시험을 위하여 새로 쓴 문장으로 한다.",
            "1. 시장이 지정한 자",
            "2. 그 밖의 자"
        ]
    );
    round_trip_clean(&p);
}

/// 항을 지우고 그 앞에 새 항을 넣으면: 먼저 현행 번호로 지우고, 지운 자리를 밀고, 새 항을 넣는다.
#[test]
fn delete_then_insert_before_hang() {
    let p = law(BASE);
    let j5 = id(&p, &[jo(5)]);
    let p = ops::delete(&p, id(&p, &[jo(5), hang(3)])).unwrap();
    let (p, new) = ops::insert_after(&p, id(&p, &[jo(5), hang(1)]), Kind::Hang).unwrap();
    let p = ops::set_text(&p, new, "넣은 항이다.").unwrap();
    assert_eq!(
        text(&p),
        [
            "제5조제3항을 삭제하고, 같은 조 제2항 및 제3항을 각각 제3항 및 제4항으로 하며, 같은 조에 제2항을 다음과 같이 신설한다.",
            "② 넣은 항이다."
        ]
    );
    round_trip_clean(&p);
    let _ = j5;
}

/// 제목을 달고 온 삭제 조(「제12조(사용허가) 삭제」)는 글 모드로 그대로 넣어도 바뀐 것이 없다.
#[test]
fn deleted_jo_with_title_unchanged_through_text_mode() {
    let p = law(
        "제1조(목적) 목적이다.\n제12조(사용허가) 삭제 <2023.9.13.>\n제13조(사용료) 삭제 <2023.9.13.>\n제14조(보조) 보조한다.",
    );
    let back = crate::textmode::from_text(&p, &crate::textmode::to_text(&p)).project;
    assert!(generate(&back, &Settings::default()).sentences.is_empty());
    let mut untitled = p.clone();
    untitled.revised.body[1].title = None;
    assert!(
        generate(&untitled, &Settings::default())
            .sentences
            .is_empty()
    );
}

/// 호를 한 단계 내리면 옛 호 자리는 「삭제」로 남고 앞 호에 목이 생긴다. 번호가 비지 않는다.
#[test]
fn demoted_ho_leaves_deleted_slot() {
    let p = law(BASE);
    let p = ops::demote(&p, id(&p, &[jo(2), hang(2), ho(2)])).unwrap();
    assert_eq!(
        text(&p),
        [
            "제2조제2항제1호에 가목을 다음과 같이 신설하고, 같은 항 제2호를 삭제한다.",
            "가. 그 밖의 자"
        ]
    );
    round_trip_clean(&p);
    let back = ops::promote(&p, p.revised.body[1].children[1].children[0].children[0].id).unwrap();
    assert_eq!(back.revised, back.current);
}

/// 장 제목 고침: 「제2장의 제목 “A”를 “B”로 한다.」 [자치법규 입안 길라잡이(2022) p.377]. 그 장 첫 조 문장보다 앞.
#[test]
fn jang_title_change() {
    let p = law(
        "제1장 총칙\n제1조(목적) 목적이다.\n제2장 지방보조금관리위원회\n제2조(설치) 지방보조금관리위원회를 둔다.",
    );
    let jang = p.current.body[1].id;
    let p = ops::set_title(&p, jang, Some("지방보조금등관리위원회")).unwrap();
    let h = p.current.body[1].children[0].children[0].id;
    let p = ops::set_text(&p, h, "지방보조금등관리위원회를 둔다.").unwrap();
    assert_eq!(
        text(&p),
        [
            "제2장의 제목 “지방보조금관리위원회”를 “지방보조금등관리위원회”로 한다.",
            "제2조 중 “지방보조금관리위원회”를 “지방보조금등관리위원회”로 한다."
        ]
    );
    round_trip_clean(&p);
    let rows = crate::compare::table(&p, &Settings::default()).plain();
    assert_eq!(
        rows[0],
        (
            "제2장 _지방보조금관리위원회_".to_string(),
            "제2장 _지방보조금등관리위원회_".to_string()
        )
    );
}

/// 딸린 호가 모두 삭제 자리인 숨은 ① 조(구리시 하수도 사용 조례 제11조)나, 둘째 항이 삭제 자리인 조(광명시 물가안정 시행규칙
/// 제2조)를 통째로 고쳐도 대비표 개정안 칸이 개정문 인용과 같다.
#[test]
fn full_jo_with_deleted_slots_table_matches() {
    for src in [
        "제11조(공사시행) 시장은 공사를 시행할 수 있다.\n1. 삭제\n2. 삭제",
        "제2조(대상업종) ① 대상업종은 숙박업에 한한다.\n② 삭제",
    ] {
        let p = law(src);
        let h = p.current.body[0].children[0].id;
        let p = ops::set_text(&p, h, "옮겼다 돌아온 조의 글을 고쳤다.").unwrap();
        round_trip_clean(&p);
    }
}

/// 경기도 행정기구 및 정원 조례: 제2조를 한 칸 내리면 뒤 가지번호 조가 장 경계를 넘어 줄줄이 밀린다.
#[test]
fn move_jo_cascade_across_jang() {
    let p = law(
        "제1장 총칙\n제1조(목적) 목적이다.\n제2조(직급) 직급이다.\n제3조(설치) 설치한다.\n제3조의2 삭제\n제2장 본청\n제3조의3(실) 실을 둔다.\n제3조의4(대변인) 대변인을 둔다.\n제4조(기획) 기획한다.",
    );
    let j2 = id(&p, &[jo(2)]);
    let p = ops::move_down(&p, j2).unwrap();
    // 옮겨 갈 자리의 조들을 뒤에서부터 먼저 민다. 앞에서부터 쓰면 「제3조의2」가 둘 생긴다.
    assert_eq!(
        text(&p),
        [
            "제3조의4를 제3조의5로 하고, 제3조의3을 제3조의4로 하며, 제3조의2를 제3조의3으로 하고, 제2조를 제3조의2로 한다."
        ]
    );
    round_trip_clean(&p);
}

/// 2026-12-03 기존 법령안편집기 결과와 견주어 고친 것들.
mod like_old_drafter {
    use super::*;

    #[test]
    fn moved_jo_cycle_renumbers_first_in_one_clause() {
        let p = law(BASE);
        let j6 = id(&p, &[jo(6)]);
        let p = ops::move_to(&p, j6, None, 1).unwrap();
        let p = ops::set_shift_after(&p, j6, true).unwrap();
        let p = ops::set_text(
            &p,
            id(&p, &[jo(3), hang(1)]),
            "사업자는 군수에게 등록하여야 한다.",
        )
        .unwrap();
        assert_eq!(
            text(&p),
            [
                "제2조부터 제6조까지를 각각 제3조부터 제6조까지 및 제2조로 한다.",
                "제4조(종전의 제3조) 중 “시장”을 “군수”로 한다."
            ]
        );
    }

    #[test]
    fn hidden_first_hang_cited_as_first_after_split() {
        let p = law(BASE);
        let p = ops::set_text(
            &p,
            id(&p, &[jo(6), hang(1)]),
            "필요한 사항은 조례로 정한다.",
        )
        .unwrap();
        let (p, h) = ops::insert_after(&p, id(&p, &[jo(6), hang(1)]), Kind::Hang).unwrap();
        let p = ops::set_text(&p, h, "새 항이다.").unwrap();
        assert_eq!(
            text(&p),
            [
                "제6조 제목 외의 부분을 제1항으로 하고, 같은 조 제1항 중 “대통령령으로”를 “조례로”로 하며, 같은 조에 제2항을 다음과 같이 신설한다.",
                "② 새 항이다."
            ]
        );
    }

    #[test]
    fn main_and_proviso_cited_apart() {
        let p = law(BASE);
        let h = id(&p, &[jo(4), hang(1)]);
        let p = ops::set_text(
            &p,
            h,
            "사업자는 매주 점검하여야 한다. 다만, 새 자전거는 6개월 동안 점검하지 아니할 수 있다.",
        )
        .unwrap();
        assert_eq!(
            text(&p),
            ["제4조 본문 중 “매월”을 “매주”로 하고, 같은 조 단서 중 “3개월”을 “6개월”로 한다."]
        );
    }

    #[test]
    fn ho_with_first_mok_rewritten_whole() {
        let p = law(BASE);
        let h = id(&p, &[jo(2), hang(2), ho(1)]);
        let p = ops::set_text(&p, h, "군수가 지정한 자").unwrap();
        let (p, m) = ops::insert_at(&p, Some(h), 0, Kind::Mok).unwrap();
        let p = ops::set_text(&p, m, "법인").unwrap();
        assert_eq!(
            text(&p),
            [
                "제2조제2항제1호를 다음과 같이 한다.",
                "1. 군수가 지정한 자",
                "가. 법인"
            ]
        );
    }

    #[test]
    fn ho_renumber_in_renumbered_jo_uses_new_jo_number() {
        let p = law(BASE);
        let j6 = id(&p, &[jo(6)]);
        let p = ops::move_to(&p, j6, None, 1).unwrap();
        let p = ops::set_shift_after(&p, j6, true).unwrap();
        let (p, h) = ops::insert_at(&p, Some(id(&p, &[jo(2), hang(2)])), 0, Kind::Ho).unwrap();
        let p = ops::set_text(&p, h, "새 자").unwrap();
        assert_eq!(
            text(&p),
            [
                "제2조부터 제6조까지를 각각 제3조부터 제6조까지 및 제2조로 한다.",
                "제3조(종전의 제2조)제2항제1호 및 제2호를 각각 제2호 및 제3호로 하고, 같은 항에 제1호를 다음과 같이 신설한다.",
                "1. 새 자"
            ]
        );
    }
}
