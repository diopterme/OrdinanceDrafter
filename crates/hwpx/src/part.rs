//! 화면에서 바로 저장하는 한 부분. 서류 값을 채우지 않은 안이어도 만든다:
//! 개정문(제정이면 조례안, 폐지면 폐지조례안)+부칙, 신ㆍ구조문대비표, 고친 뒤 조례 전문.

use ordinance_core::amend::{self, Settings};
use ordinance_core::model::{Project, WorkKind};

use crate::law::{self, law_lines, title};
use crate::ordinance::doc_lines;
use crate::{Block, Error, Fill, Fills, Look, Output};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Amend,
    Table,
    Text,
}

/// 실을 문단들과 알림. 실을 것이 없으면(고친 곳 없음) 빈 목록.
pub fn blocks(p: &Project, s: &Settings, today: &str, part: Part) -> (Vec<Block>, Vec<String>) {
    if part == Part::Text {
        if p.revised.body.is_empty() {
            return (vec![], vec![]);
        }
        let mut v = vec![title(&p.revised.title, Look::Title, false)];
        v.extend(law_lines(doc_lines(p, &p.revised, s)));
        return (v, vec![]);
    }
    if part == Part::Amend
        && p.meta.work_kind == WorkKind::Partial
        && amend::generate(p, s).sentences.is_empty()
    {
        return (vec![], vec![]);
    }
    let (f, warnings) = law::fills(p, s, today);
    let get = |k: &str| match f.map.get(k) {
        Some(Fill::Blocks(b)) => b.clone(),
        _ => vec![],
    };
    let v = if part == Part::Amend {
        [get("개정문"), get("부칙")].concat()
    } else {
        get("대비표")
    };
    (trim_head(v), warnings)
}

/// 서류 안에서는 앞에 쪽 나눔ㆍ빈 줄을 두지만, 홀로 된 파일은 첫 줄부터 글이 나온다.
fn trim_head(v: Vec<Block>) -> Vec<Block> {
    let mut out: Vec<Block> = v
        .into_iter()
        .skip_while(|b| matches!(b, Block::Para(x) if x.runs.is_empty()))
        .collect();
    if let Some(Block::Para(x)) = out.first_mut() {
        x.page_break = false;
    }
    out
}

/// `body_font`: 개정문ㆍ부칙 본문 글꼴(`Fills::body_font`).
pub fn make(blocks: Vec<Block>, body_font: Option<String>) -> Result<Output, Error> {
    let template = law::template_with(&[("{{개정문}}", Look::Normal)])?;
    let mut f = Fills {
        body_font,
        ..Default::default()
    };
    f.map.insert("개정문".into(), Fill::Blocks(blocks));
    f.required = vec!["개정문".into()];
    crate::fill(&template, &f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package;
    use ordinance_core::import::text::parse_lines;
    use ordinance_core::model::*;

    fn project() -> Project {
        let mut next = 1;
        let body = parse_lines(
            "제1조(목적) 목적이다.\n제2조(지원) 군수는 지원할 수 있다.".lines(),
            &mut next,
        );
        let doc = Doc {
            title: "○○군 시험 조례".into(),
            body,
            ..Default::default()
        };
        Project::new(
            WorkKind::Partial,
            LawKind::Local("조례".into()),
            doc.title.clone(),
            doc.clone(),
            doc,
            next,
        )
    }

    fn text_of(bytes: &[u8]) -> String {
        package::read(bytes)
            .unwrap()
            .iter()
            .filter(|e| e.name.starts_with("Contents/section"))
            .map(|e| String::from_utf8_lossy(&e.data).into_owned())
            .collect()
    }

    #[test]
    fn nothing_to_save_before_any_change() {
        let s = Settings::default();
        assert!(blocks(&project(), &s, "20261128", Part::Amend).0.is_empty());
        assert!(blocks(&project(), &s, "20261128", Part::Table).0.is_empty());
    }

    #[test]
    fn saves_each_part_without_document_values() {
        let s = Settings::default();
        let p = project();
        let id = p.revised.body[1].children[0].id;
        let p = ordinance_core::ops::set_text(&p, id, "군수는 지원하여야 한다.").unwrap();
        for (part, want) in [
            (Part::Amend, "일부개정조례"),
            (Part::Table, "신ㆍ구조문대비표"),
            (Part::Text, "지원하여야 한다"),
        ] {
            let (b, _) = blocks(&p, &s, "20261128", part);
            assert!(
                matches!(&b[0], Block::Para(x) if !x.page_break && !x.runs.is_empty()),
                "{part:?}: 첫 줄부터 글"
            );
            let out = make(b, None).unwrap();
            assert!(text_of(&out.bytes).contains(want), "{part:?}");
        }
    }
}
