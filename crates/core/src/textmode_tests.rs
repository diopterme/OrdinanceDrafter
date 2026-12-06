//! 글 모드 시험: 실제 조례(봉화군 노인건강증진비 지원 조례, 구로구 주차장 설치 및 관리 조례).

use crate::amend::{Settings, generate};
use crate::import::web::read_page;
use crate::model::*;
use crate::status::{Change, statuses};
use crate::textmode::{from_text, law_marks, normalize, tidy_chars, to_text};

fn elder() -> Project {
    read_page(
        include_str!("import/testdata/ordin_bonghwa_elder.html"),
        "1992585",
        "2248636",
        "1",
    )
    .unwrap()
    .project
}

fn guro() -> Project {
    read_page(
        include_str!("import/testdata/ordin_guro_parking.html"),
        "2081129",
        "2074462",
        "1",
    )
    .unwrap()
    .project
}

/// 현행과 다른 칸만: (ID, 상태).
fn changes(p: &Project) -> Vec<(NodeId, Change)> {
    let mut v: Vec<_> = statuses(&p.current, &p.revised)
        .into_iter()
        .filter(|(_, c)| {
            *c != Change::Kept {
                modified: false,
                moved: false,
            }
        })
        .collect();
    v.sort_by_key(|x| x.0);
    v
}

fn sentences(p: &Project) -> Vec<String> {
    generate(p, &Settings::default())
        .sentences
        .iter()
        .map(|s| s.text())
        .collect()
}

/// 글에서 「제N조」 한 덩어리(다음 조 머리 앞까지) 줄 범위.
fn jo_block(lines: &[&str], n: u32) -> std::ops::Range<usize> {
    let head = |l: &str, k: u32| {
        l.starts_with(&format!("제{k}조(")) || l.starts_with(&format!("제{k}조 "))
    };
    let a = lines.iter().position(|l| head(l, n)).unwrap();
    let b = lines[a + 1..]
        .iter()
        .position(|l| {
            l.starts_with('제') && l.contains('조') && (l.contains("조(") || l.contains("조 "))
        })
        .map_or(lines.len(), |k| a + 1 + k);
    a..b
}

#[test]
fn same_text_back_changes_nothing() {
    for p in [elder(), guro()] {
        let t = to_text(&p);
        let a = from_text(&p, &t);
        assert!(a.notes.is_empty(), "{:?}", a.notes);
        assert_eq!(a.project.revised, p.revised, "{}", p.current.title);
        assert_eq!(to_text(&a.project), t);
    }
}

#[test]
fn moved_jo_is_a_move_and_moving_back_is_nothing() {
    let p = elder();
    let t = to_text(&p);
    let lines: Vec<&str> = t.lines().collect();
    let r = jo_block(&lines, 2);
    let mut moved: Vec<&str> = lines[r.clone()].to_vec();
    moved.extend(
        lines
            .iter()
            .enumerate()
            .filter(|(i, _)| !r.contains(i))
            .map(|(_, l)| *l),
    );
    let a = from_text(&p, &moved.join("\n"));
    // 제2조를 맨 앞으로 = 제1조를 제2조 뒤로(같은 순서). 칸 편집의 위로 단추와 같은 답.
    let ch = changes(&a.project);
    assert_eq!(ch.len(), 1, "{ch:?}");
    assert!(
        matches!(
            ch[0].1,
            Change::Kept {
                modified: false,
                moved: true
            }
        ),
        "{ch:?}"
    );
    assert_eq!(
        sentences(&a.project).len(),
        1,
        "{:?}",
        sentences(&a.project)
    );

    // 다시 제자리로: 바뀐 것 없음.
    let b = from_text(&a.project, &t);
    assert_eq!(b.project.revised, p.revised);
    assert!(sentences(&b.project).is_empty());
}

#[test]
fn one_word_edit_is_one_line() {
    let p = elder();
    let t = to_text(&p).replace("70세 이상", "65세 이상");
    let a = from_text(&p, &t);
    let hang = p.current.body[2].children[0].id;
    assert_eq!(
        changes(&a.project),
        vec![(
            hang,
            Change::Kept {
                modified: true,
                moved: false
            }
        )]
    );
    // 제3조는 단서가 있어 「본문 중」.
    assert_eq!(
        sentences(&a.project),
        vec!["제3조 본문 중 “70세”를 “65세”로 한다."]
    );
}

#[test]
fn removed_jo_becomes_deleted_and_new_jo_is_new() {
    let p = elder();
    let t = to_text(&p);
    let lines: Vec<&str> = t.lines().collect();
    let r = jo_block(&lines, 13);
    let mut edited: Vec<&str> = lines
        .iter()
        .enumerate()
        .filter(|(i, _)| !r.contains(i))
        .map(|(_, l)| *l)
        .collect();
    edited.push("제15조(포상) 군수는 우수 가맹점을 포상할 수 있다.");
    let a = from_text(&p, &edited.join("\n"));
    let ch = changes(&a.project);
    let jo13 = p.current.body[12].id;
    assert!(ch.contains(&(jo13, Change::Deleted)), "{ch:?}");
    assert_eq!(
        ch.iter().filter(|c| c.1 == Change::New).count(),
        2,
        "새 조와 그 항: {ch:?}"
    );
    assert_eq!(ch.len(), 3, "{ch:?}");
    // 지운 조는 제자리에 남는다.
    assert_eq!(a.project.revised.body[12].id, jo13);
}

#[test]
fn rewritten_in_place_is_a_change_not_delete_and_insert() {
    let p = elder();
    let t = to_text(&p).replace(
        "군수는 카드 가맹점, 관리시스템 및 운영 전문업체 등이 지원 목적대로 운영하였는지에 대하여 지도·감독할 수 있다.",
        "군수는 필요하면 관계 공무원에게 현장을 점검하게 하여야 한다.",
    );
    let a = from_text(&p, &t);
    let hang = p.current.body[12].children[0].id;
    assert_eq!(
        changes(&a.project),
        vec![(
            hang,
            Change::Kept {
                modified: true,
                moved: false
            }
        )]
    );
}

#[test]
fn pasted_from_another_hangul_file() {
    let p = elder();
    let t = to_text(&p);
    // 다른 한글 파일에서 복사한 모양: 제목 줄, 탭ㆍ전각 빈칸, 다른 가운뎃점, 곧은 따옴표, 부칙까지.
    let pasted = format!(
        "봉화군 노인건강증진비 지원 조례\r\n{}\r\n부      칙\r\n이 조례는 공포한 날부터 시행한다.",
        t.replace('·', "ㆍ")
            .replace(['“', '”'], "\"")
            .replace("제1조(목적) ", "제1조(목적)\t")
            .replace("다음 각 호와 같다.", "다음\u{3000}각  호와 같다.")
            .replace('\n', "\r\n")
    );
    let a = from_text(&p, &pasted);
    assert_eq!(a.project.revised, p.revised);
    assert_eq!(a.notes.len(), 2, "{:?}", a.notes);
}

#[test]
fn moved_jo_under_another_jang_is_found() {
    let p = guro();
    let t = to_text(&p);
    let lines: Vec<&str> = t.lines().collect();
    let r = jo_block(&lines, 3);
    let block: Vec<&str> = lines[r.clone()].to_vec();
    let rest: Vec<&str> = lines
        .iter()
        .enumerate()
        .filter(|(i, _)| !r.contains(i))
        .map(|(_, l)| *l)
        .collect();
    let at = rest.iter().position(|l| l.starts_with("제2장")).unwrap() + 1;
    let mut moved = rest[..at].to_vec();
    moved.extend(block);
    moved.extend(&rest[at..]);
    let a = from_text(&p, &moved.join("\n"));
    let ch = changes(&a.project);
    assert_eq!(ch.len(), 1, "{ch:?}");
    assert!(
        matches!(
            ch[0].1,
            Change::Kept {
                modified: false,
                moved: true
            }
        ),
        "{ch:?}"
    );
}

#[test]
fn shapes_follow_current_text() {
    let mut d = Doc::default();
    let mut n = Node::new(1, Kind::Text);
    n.text = "읍·면장은 “군수”라 한다".into();
    d.body.push(n);
    assert_eq!(
        normalize("읍ㆍ면장은\t\"군수\"라  한다", &d),
        "읍·면장은 “군수”라 한다"
    );
    // 현행이 두 모양을 섞어 쓰면 그 모양은 그대로.
    d.body[0].text.push_str(" \"구청장\"");
    assert_eq!(normalize("\"군수\"", &d), "\"군수\"");
    assert_eq!(normalize("┌─┬─┐  \n│ 가  │", &d), "┌─┬─┐\n│ 가  │");
}

#[test]
fn renumbered_in_text_means_push_back() {
    let p = elder();
    let t = to_text(&p);
    // 새 조를 제3조로 넣고 뒤 조 번호를 하나씩 민 글.
    let mut lines: Vec<String> = Vec::new();
    for l in t.lines() {
        let l = (3..=14).rev().fold(l.to_string(), |l, k| {
            match l.strip_prefix(&format!("제{k}조(")) {
                Some(rest) => format!("제{}조({rest}", k + 1),
                None => l,
            }
        });
        if l.starts_with("제4조(지원대상자)") {
            lines.push("제3조(정의) 이 조례에서 「노인」이란 70세 이상인 사람을 말한다.".into());
        }
        lines.push(l);
    }
    let a = from_text(&p, &lines.join("\n"));
    let nums = crate::numbering::revised_numbers(
        &a.project.current,
        &a.project.revised,
        a.project.meta.work_kind,
    );
    let body = &a.project.revised.body;
    assert_eq!(body[2].title.as_deref(), Some("정의"));
    assert_eq!(nums[&body[2].id], Num::new(3, 0));
    assert_eq!(nums[&body[3].id], Num::new(4, 0), "옛 제3조는 제4조로");
    assert_eq!(to_text(&a.project), lines.join("\n"));
}

/// 「1. 지원대상이 아닌 자…」와 「2. 전출 또는 사망…」 두 줄을 맞바꾼 글. renumber면 번호도 1, 2로 다시 적는다.
fn swap_ho(t: &str, renumber: bool) -> String {
    let mut lines: Vec<String> = t.lines().map(String::from).collect();
    let i = lines
        .iter()
        .position(|l| l.starts_with("1. 지원대상이 아닌"))
        .unwrap();
    lines.swap(i, i + 1);
    if renumber {
        lines[i] = lines[i].replacen("2.", "1.", 1);
        lines[i + 1] = lines[i + 1].replacen("1.", "2.", 1);
    }
    lines.join("\n")
}

#[test]
fn swapped_ho_with_new_numbers_is_exchange() {
    let p = elder();
    let a = from_text(&p, &swap_ho(&to_text(&p), true));
    let s = sentences(&a.project);
    assert_eq!(s.len(), 1, "{s:?}");
    assert!(
        s[0].ends_with("제1호 및 제2호를 각각 제2호 및 제1호로 한다."),
        "{s:?}"
    );
    assert_eq!(to_text(&a.project), swap_ho(&to_text(&p), true));
}

#[test]
fn swapped_ho_keeping_old_numbers_is_a_move() {
    let p = elder();
    let a = from_text(&p, &swap_ho(&to_text(&p), false));
    let s = sentences(&a.project);
    assert_eq!(s.len(), 1, "{s:?}");
    assert!(s[0].ends_with("제1호를 제2호의2로 한다."), "{s:?}");
}

/// 받은 원문 모양(2026-11-28 받은 조례들): 삭제된 장 아래 삭제 조, 삭제 호 아래 삭제 목, 전각 괄호.
/// 글로 꺼내 그대로 넣으면 바뀐 것이 없다.
#[test]
fn deleted_jang_children_and_wide_parens_round_trip() {
    let mut next = 1;
    let src = "시험 조례\n제1장 총칙\n제1조(목적) 목적이다.\n1. 주차요금（「주차장법」 제9조 관련）\n2. 삭제 <2026.10.30.>\n가. 삭제 <2026.10.30.>\n제2장 삭제\n제2조 삭제 <2022. 11. 2.>\n제3조 삭제 <2022. 11. 2.>\n제3장 보칙\n제4조(위임) 위임한다.";
    let doc = crate::import::text::read_text_file(src, &mut next);
    let p = Project::new(
        WorkKind::Partial,
        LawKind::Local("조례".into()),
        "시험 조례".into(),
        doc.clone(),
        doc,
        next,
    );
    let a = from_text(&p, &to_text(&p));
    assert_eq!(a.project.revised, p.revised, "{}", to_text(&p));
}

/// 번호 검사: 받은 글을 그대로 넣으면 알릴 것이 없고, 새 조를 넣으며 번호를 겹치게 적으면 알린다.
#[test]
fn typed_numbers_are_checked() {
    for p in [elder(), guro()] {
        assert!(
            from_text(&p, &to_text(&p)).numbers.is_empty(),
            "{}",
            p.current.title
        );
    }
    let p = elder();
    let t = to_text(&p).replacen("제3조(", "제3조(정의) 뜻.\n제3조(", 1);
    assert_eq!(from_text(&p, &t).numbers, vec!["번호가 겹칩니다: 제3조"]);
}

/// 비슷한 글자: 현행에 없는 모양만 법령 글자로. 현행이 쓰는 글자는 그대로 둔다.
#[test]
fn look_alike_characters() {
    let empty = Doc::default();
    assert_eq!(
        tidy_chars("보건·복지 지원 대상（노인） ❶ ⓫ ｢법｣ 【별표】", &empty),
        "보건ㆍ복지 지원 대상(노인) ① ⑪ 「법」 [별표]"
    );
    let mut d = Doc::default();
    let mut n = Node::new(1, Kind::Text);
    n.text = "보건·복지 ❶".into();
    d.body.push(n);
    assert_eq!(
        tidy_chars("의료ㆍ요양 ❶", &d),
        "의료·요양 ❶",
        "현행 가운뎃점(·)에 맞추고, 현행이 쓰는 ❶은 둔다"
    );
    assert_eq!(
        tidy_chars("『월간』 〔1+2〕 37°30′", &empty),
        "『월간』 〔1+2〕 37°30′",
        "뜻이 바뀔 수 있는 것은 그대로"
    );
}

#[test]
fn law_marks_fixes_dots_and_quotes_without_touching_input() {
    let mut n = Node::new(1, Kind::Jo);
    n.text = "가·나 \"다\"".into();
    let doc = Doc {
        body: vec![n],
        ..Default::default()
    };
    let out = law_marks(&doc);
    assert_eq!(out.body[0].text, "가ㆍ나 “다”");
    assert_eq!(doc.body[0].text, "가·나 \"다\"");
}
