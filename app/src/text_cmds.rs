//! 글 모드 명령: 개정안 본문을 글로 꺼내기, 고친 글을 칸으로 되돌리기(`ordinance_core::textmode`).

use ordinance_core::model::{Kind, walk};
use ordinance_core::status::{Change, statuses};
use ordinance_core::textmode::{from_text, to_text};
use serde_json::{Value, json};

use crate::session::{NO_WORK, Session};

type Res = Result<Value, String>;

impl Session {
    /// 이 모듈 명령이면 Some.
    pub(crate) fn text_call(&mut self, cmd: &str, a: &Value) -> Option<Res> {
        match cmd {
            "text_get" => Some(self.text_get()),
            "text_apply" => Some(match a.get("text").and_then(Value::as_str) {
                Some(t) => {
                    self.text_apply(t, a.get("force").and_then(Value::as_bool).unwrap_or(false))
                }
                None => Err("값 「text」이 없습니다".into()),
            }),
            _ => None,
        }
    }

    fn text_get(&mut self) -> Res {
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        Ok(json!({ "text": to_text(w.project()) }))
    }

    /// 칸으로 되돌리기는 되돌리기 한 번에 묶인다.
    /// 적은 번호가 겹치거나 빠졌으면 `force` 없이는 칸에 넣지 않고 그 목록만 돌려준다.
    fn text_apply(&mut self, text: &str, force: bool) -> Res {
        let w = self.work.as_mut().ok_or(NO_WORK)?;
        let applied = from_text(w.project(), text);
        let p = &applied.project;
        // 조 머리를 하나도 읽지 못하면(빈 글, 조 없는 글) 모든 조가 삭제 자리로 바뀌므로 받지 않는다.
        let live_jo = |doc: &ordinance_core::model::Doc| {
            let mut any = false;
            walk(&doc.body, &mut |n, _| {
                any |= n.kind == Kind::Jo && !n.deleted
            });
            any
        };
        if !live_jo(&p.revised) && live_jo(&w.project().revised) {
            return Err("조문을 하나도 읽지 못했습니다. 「제1조(목적) …」처럼 조 머리가 있는지 확인해 주세요".into());
        }
        if !force && !applied.numbers.is_empty() {
            return Ok(json!({ "numbers": applied.numbers }));
        }
        let mut said = applied.notes.clone();
        said.push(summary(p));
        if p != w.project() {
            w.clear_typing();
            w.hist.push(applied.project);
        }
        let mut v = self.view()?;
        v["said"] = json!(said);
        Ok(v)
    }
}

/// 현행과 견준 조 단위 요약.
fn summary(p: &ordinance_core::model::Project) -> String {
    let st = statuses(&p.current, &p.revised);
    let (mut new, mut del, mut moved) = (0, 0, 0);
    let mut changed = std::collections::HashSet::new();
    walk(&p.revised.body, &mut |n, _| match st.get(&n.id) {
        Some(Change::New) if n.kind == Kind::Jo => new += 1,
        Some(Change::Deleted) if n.kind == Kind::Jo => del += 1,
        Some(Change::Kept { moved: true, .. }) if n.kind == Kind::Jo => moved += 1,
        _ => {}
    });
    // 고친 조: 조 글이 바뀌었거나, 조 아래 어느 줄이든 고치거나 넣거나 지우거나 옮긴 조.
    for jo in jos(&p.revised.body) {
        let mut hit = false;
        walk(std::slice::from_ref(jo), &mut |n, _| {
            hit |= match st.get(&n.id) {
                Some(Change::Kept { modified, .. }) if n.id == jo.id => *modified,
                Some(c) => {
                    *c != Change::Kept {
                        modified: false,
                        moved: false,
                    }
                }
                None => false,
            }
        });
        if hit {
            changed.insert(jo.id);
        }
    }
    format!(
        "칸으로 나눴습니다. 현행과 견주어 고친 조 {} · 새 조 {new} · 지운 조 {del} · 옮긴 조 {moved}",
        changed.len()
    )
}

fn jos(nodes: &[ordinance_core::model::Node]) -> Vec<&ordinance_core::model::Node> {
    let mut out = Vec::new();
    walk(nodes, &mut |n, _| {
        if n.kind == Kind::Jo {
            out.push(n);
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use ordinance_core::import::web::read_page;
    use ordinance_core::textmode::{from_text, to_text};

    #[test]
    fn swapped_ho_counts_as_changed_jo() {
        let p = read_page(
            include_str!("../../crates/core/src/import/testdata/ordin_bonghwa_elder.html"),
            "1992585",
            "2248636",
            "1",
        )
        .unwrap()
        .project;
        let t = to_text(&p);
        let mut lines: Vec<&str> = t.lines().collect();
        let i = lines
            .iter()
            .position(|l| l.starts_with("1. 지원대상이 아닌"))
            .unwrap();
        lines.swap(i, i + 1);
        let a = from_text(&p, &lines.join("\n"));
        assert!(
            super::summary(&a.project).contains("고친 조 1 "),
            "{}",
            super::summary(&a.project)
        );
    }
}
