//! 고치는 칸 명령: 넣기ㆍ지우기ㆍ옮기기ㆍ글 고치기ㆍ모두 바꾸기.

use super::annex::annex_file;
use super::*;

impl Session {
    pub(super) fn edit(&mut self, cmd: &str, a: &Value) -> Res {
        match cmd {
            "save" => return self.save(a.get("path").and_then(Value::as_str)),
            "undo" | "redo" => {
                let w = self.work()?;
                w.typing = None;
                if cmd == "undo" {
                    w.hist.undo()
                } else {
                    w.hist.redo()
                };
                return self.view();
            }
            "annex_open" => return self.annex_open(arg_id(a)?),
            "annex_check" => return self.annex_check(),
            _ => {}
        }
        let w = self.work()?;
        let p = w.hist.current();
        // 예전 부칙 안 칸이면 그 부칙을 본문 자리에 놓고 같은 조작을 한 뒤 돌려 넣는다.
        let holder = arg_id(a).ok().and_then(|id| old_addenda::holder(p, id));
        let whole = p;
        let in_addendum = holder.and_then(|h| old_addenda::view(p, h));
        let p = in_addendum.as_ref().unwrap_or(p);
        let mut focus = None;
        let typing = match cmd {
            "set_text" | "set_title" | "item_set" | "addendum_label" => {
                Some(format!("{cmd}:{}", arg_id(a)?))
            }
            "proposal" => Some(format!("{cmd}:{}", a.get("reason").is_some())),
            "set_law_title" => Some(cmd.to_string()),
            "doc_set" => Some(format!("{cmd}:{}", arg_str(a, "key")?)),
            _ => None,
        };
        let next = if cmd == "doc_set" {
            Some(crate::docs::set(
                p,
                arg_str(a, "key")?,
                arg_str(a, "value")?,
            ))
        } else if let Some(r) = parts::edit(p, cmd, a) {
            let (next, f) = r?;
            focus = f;
            next
        } else if cmd == "annex_replace" || cmd == "annex_add" {
            let (next, f) = annex_file(p, &mut w.files, cmd, a)?;
            focus = f;
            Some(next)
        } else {
            match cmd {
                // 붙여 넣은 비슷한 글자(키보드 가운뎃점, 전각 괄호, ❶ …)는 현행 글 모양에 맞춘다.
                "set_text" => {
                    ops::set_text(p, arg_id(a)?, &tidy_chars(arg_str(a, "text")?, &p.current))
                }
                "set_title" => {
                    let t = tidy_chars(arg_str(a, "title")?, &p.current);
                    ops::set_title(p, arg_id(a)?, (!t.is_empty()).then_some(t.as_str()))
                }
                "set_law_title" => {
                    let mut out = p.clone();
                    out.revised.title = arg_str(a, "title")?.to_string();
                    if out.meta.work_kind == WorkKind::Enactment {
                        out.meta.law_name = out.revised.title.clone();
                        out.current.title = out.revised.title.clone();
                    }
                    Some(out)
                }
                "insert" => {
                    let kind = kind_of(arg_str(a, "kind")?).ok_or("모르는 단계입니다")?;
                    // 화면의 넣기ㆍ엔터는 shift: 가지번호 대신 새 번호, 뒤 조ㆍ호 번호를 민다(사용자 결정). 가지번호로 넣는 길은 나중에 단축키로.
                    let shift = a.get("shift").and_then(Value::as_bool).unwrap_or(false)
                        && matches!(kind, Kind::Jo | Kind::Ho);
                    insert(p, arg_id(a)?, kind).and_then(|(p, id)| {
                        focus = Some(id);
                        if shift {
                            ops::set_shift_after(&p, id, true)
                        } else {
                            Some(p)
                        }
                    })
                }
                "insert_first" => ops::insert_first_jo(p).map(|(p, id)| {
                    focus = Some(id);
                    p
                }),
                "delete" => ops::delete(p, arg_id(a)?),
                "restore" => ops::restore(p, arg_id(a)?),
                "up" => ops::move_up(p, arg_id(a)?),
                "down" => ops::move_down(p, arg_id(a)?),
                "demote" | "promote" => {
                    let id = arg_id(a)?;
                    let next = if cmd == "demote" {
                        ops::demote(p, id)
                    } else {
                        ops::promote(p, id)
                    };
                    next.inspect(|q| focus = Some(moved_to(p, q, id)))
                }
                "shift" => ops::set_shift_after(
                    p,
                    arg_id(a)?,
                    a.get("on").and_then(Value::as_bool).unwrap_or(false),
                ),
                "addendum_label" => {
                    let (id, t) = (arg_id(a)?, arg_str(a, "label")?.trim().to_string());
                    let mut out = p.clone();
                    if t.is_empty() {
                        out.choices.addendum_labels.remove(&id)
                    } else {
                        out.choices.addendum_labels.insert(id, t)
                    };
                    Some(out)
                }
                "rewrite" => {
                    let id = arg_id(a)?;
                    let mut out = p.clone();
                    match arg_str(a, "mode")? {
                        "Words" => out.choices.rewrite.insert(id, Rewrite::Words),
                        "Full" => out.choices.rewrite.insert(id, Rewrite::Full),
                        _ => out.choices.rewrite.remove(&id),
                    };
                    Some(out)
                }
                _ => return Err(format!("모르는 명령: {cmd}")),
            }
        };
        let Some(next) = next else {
            return Err(refusal(cmd).into());
        };
        let next = match holder {
            Some(h) => old_addenda::put_back(whole, h, &next),
            None => next,
        };
        let w = self.work()?;
        let next = annex_text::fill(&next, &w.files);
        if next != *w.project() {
            if typing.is_some() && typing == w.typing {
                // 이어 치기: 바로 앞 판을 바꿔 끼운다.
                w.hist.undo();
            }
            w.hist.push(next);
            w.typing = typing;
        }
        let mut v = self.view()?;
        if let Some(id) = focus {
            v["focus"] = json!(id);
        }
        Ok(v)
    }
    /// 찾아 모두 바꾸기(② 7번). `bulk`면 개정문을 한 문장(일괄 변경)으로 모은다.
    pub(super) fn replace_all(&mut self, a: &Value) -> Res {
        let from = arg_str(a, "from")?.to_string();
        let to = arg_str(a, "to")?.to_string();
        if from.is_empty() || from == to {
            return Err("찾을 말과 바꿀 말을 적어 주세요".into());
        }
        let w = self.work()?;
        let mut p = w.project().clone();
        let mut ids = Vec::new();
        walk(&p.revised.body, &mut |n, _| {
            if !n.deleted
                && (n.text.contains(&from) || n.title.as_ref().is_some_and(|t| t.contains(&from)))
            {
                ids.push(n.id);
            }
        });
        for &id in &ids {
            let n = find(&p.revised.body, id)
                .cloned()
                .ok_or("칸을 찾지 못했습니다")?;
            p = ops::set_text(&p, id, &n.text.replace(&from, &to))
                .ok_or("글을 바꾸지 못했습니다")?;
            if let Some(t) = &n.title {
                p = ops::set_title(&p, id, Some(&t.replace(&from, &to)))
                    .ok_or("제목을 바꾸지 못했습니다")?;
            }
        }
        if a.get("bulk").and_then(Value::as_bool).unwrap_or(false) && !ids.is_empty() {
            p.choices.bulk.push(BulkTerm {
                from: from.clone(),
                to: to.clone(),
            });
        }
        if !ids.is_empty() {
            w.hist.push(p);
            w.typing = None;
        }
        let mut v = self.view()?;
        v["said"] = json!([format!("{}곳을 바꿨습니다", ids.len())]);
        Ok(v)
    }
}

/// 단계를 바꿔 옮긴 칸의 새 ID. 현행 칸은 옛 자리에 「삭제」를 남기고 새 ID 사본으로 옮겨 가고(`ops::demote`),
/// 남긴 자리로 되돌아오면 그 자리 ID다.
pub(super) fn moved_to(before: &Project, after: &Project, id: NodeId) -> NodeId {
    if after.next_id > before.next_id {
        return before.next_id;
    }
    if ordinance_core::model::find(&after.revised.body, id).is_some() {
        return id;
    }
    let mut back = id;
    walk(&after.revised.body, &mut |n, _| {
        if !n.deleted
            && ordinance_core::model::find(&before.revised.body, n.id).is_some_and(|b| b.deleted)
        {
            back = n.id;
        }
    });
    back
}

pub(super) fn refusal(cmd: &str) -> &'static str {
    match cmd {
        "insert" => "이 자리에는 그 단계를 넣을 수 없습니다",
        "up" | "down" => "더 옮길 자리가 없습니다",
        "demote" => "한 단계 내릴 수 없습니다(바로 위에 지우지 않은 같은 단계 칸이 있어야 합니다)",
        "promote" => "한 단계 올릴 수 없습니다",
        "restore" => "현행에 없던 칸이라 되살릴 것이 없습니다",
        _ => "할 수 없는 일입니다",
    }
}
/// 고른 칸 기준으로 넣을 자리를 찾는다.
/// 고른 칸 아래 단계면 그 안에(편ㆍ장ㆍ절ㆍ관은 맨 앞, 그 밖은 맨 뒤), 아니면 그 단계가 설 수 있는 가장 가까운 윗칸 바로 뒤.
pub(super) fn insert(p: &Project, id: NodeId, kind: Kind) -> Option<(Project, NodeId)> {
    let mut chain = Vec::new();
    let mut at = Some(id);
    while let Some(i) = at {
        chain.push(i);
        at = parent_of(&p.revised.body, i);
    }
    let sel = find(&p.revised.body, id)?;
    if sel.kind != kind && rules::can_be_child(&kind, Some(&sel.kind)) {
        let place = sel.kind.is_place();
        let index = if place { 0 } else { sel.children.len() };
        return ops::insert_at(p, Some(id), index, kind);
    }
    for (k, &i) in chain.iter().enumerate() {
        let parent_kind = chain
            .get(k + 1)
            .and_then(|&pid| find(&p.revised.body, pid))
            .map(|n| n.kind.clone());
        if rules::can_be_child(&kind, parent_kind.as_ref()) {
            return ops::insert_after(p, i, kind);
        }
    }
    None
}

pub(super) fn parent_of(nodes: &[Node], id: NodeId) -> Option<NodeId> {
    let mut out = None;
    walk(nodes, &mut |n, parent| {
        if n.id == id {
            out = parent.map(|x| x.id);
        }
    });
    out
}
