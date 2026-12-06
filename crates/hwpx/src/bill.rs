//! 의회에 내는 조례안 의안 한 파일: 의안 머리(제목ㆍ의안번호 상자ㆍ제안이유ㆍ주요내용ㆍ참고사항) → 조례안 → 대비표 또는 현행 전문.
//! 글은 `ordinance_core::bill`이 만든다. 조례안 부분은 입법예고 서류와 같다.

use ordinance_core::amend::Settings;
use ordinance_core::bill::{self, BillInfo, BillText};
use ordinance_core::model::Project;

use crate::law::{self, blank_line, para};
use crate::ordinance::{center, draft_fills};
use crate::{Block, Error, Fill, Fills, Look, Para, Run};

/// 상자 칸 너비: 「의안 번호」 : 번호 : 제출ㆍ발의 줄(견본 삼척ㆍ영등포 비슷).
const BOX_RATIOS: [u32; 3] = [12, 18, 70];

pub fn template() -> Result<Vec<u8>, Error> {
    let marks = [
        "{{의안머리}}",
        "{{개정문}}",
        "{{부칙}}",
        "{{현행전문}}",
        "{{대비표}}",
    ];
    law::template_with(&marks.map(|m| (m, Look::Normal)))
}

fn cell(lines: &[&str], center: bool) -> Vec<Para> {
    lines
        .iter()
        .map(|l| Para {
            center,
            ..Para::new(Some("주석_표"), vec![Run::plain(*l)])
        })
        .collect()
}

fn head_blocks(b: &BillText) -> Vec<Block> {
    let mut v = vec![center(&b.title, Look::Title)];
    v.extend(b.proposer.iter().map(|l| center(l, Look::Normal)));
    v.push(blank_line(false));
    let right: Vec<&str> = b.box_lines.iter().map(String::as_str).collect();
    v.push(Block::Box {
        cells: vec![
            cell(&["의 안", "번 호"], true),
            cell(&[&b.bill_no], true),
            cell(&right, false),
        ],
        ratios: BOX_RATIOS.to_vec(),
    });
    v.push(blank_line(false));
    v.extend(b.items.iter().map(|l| para("법령기본스타일", l.clone())));
    v
}

/// 작업 내용과 의안 정보로 빈칸 값들. `today`는 부칙 날짜 검사용(yyyyMMdd).
pub fn fills(p: &Project, s: &Settings, info: &BillInfo, today: &str) -> (Fills, Vec<String>) {
    let b = bill::generate(p, s, info);
    let (mut f, mut warnings) = draft_fills(p, s, today, &b.ordinance_no);
    warnings.extend(b.warnings.iter().cloned());
    f.map
        .insert("의안머리".into(), Fill::Blocks(head_blocks(&b)));
    f.required = ["의안머리", "개정문", "부칙"].map(String::from).to_vec();
    (f, warnings)
}
