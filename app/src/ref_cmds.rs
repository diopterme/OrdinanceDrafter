//! 결과 칸 「참고」 탭: 개정 이력(`ordinance_core::import::revisions`, 인터넷 필요).
//!
//! 판 목록을 받고(`rev_list`), 판 본문을 하나씩 받아 두면(`rev_fetch`) 고른 줄의 조가 바뀐 판을 바로 보인다(`rev_article`).
//! 하나씩 받는 것은 화면이 진행 막대와 「중지」를 그리고, 받는 사이에 다른 명령이 기다리지 않게 하려는 것.

use ordinance_core::date::dotted;
use ordinance_core::import::revisions::{Revision, article_history, fetch_list};
use ordinance_core::import::web::fetch_seq;
use ordinance_core::label::label;
use ordinance_core::model::{Doc, Kind, Node, NodeId, Num, Project};
use serde_json::{Value, json};

use crate::session::{NO_WORK, Session};

type Res = Result<Value, String>;

/// 받아 둔 판들. 새 판이 앞.
pub(crate) struct Revs {
    serial: String,
    list: Vec<Revision>,
    docs: Vec<Doc>,
}

fn serial(p: &Project) -> Result<String, String> {
    p.meta
        .source
        .as_ref()
        .map(|s| s.serial.clone())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "국가법령정보센터에서 받은 조례만 개정 이력을 볼 수 있습니다".to_string())
}

fn row(r: &Revision) -> Value {
    json!({ "date": dotted(&r.promulgated), "effective": dotted(&r.effective), "how": r.how, "kind": r.kind, "number": r.number })
}

/// 본문에서 `id` 칸이 든 조의 번호.
pub(crate) fn jo_of(nodes: &[Node], id: NodeId) -> Option<Num> {
    fn has(n: &Node, id: NodeId) -> bool {
        n.id == id || n.children.iter().any(|c| has(c, id))
    }
    for n in nodes {
        if !has(n, id) {
            continue;
        }
        if n.kind == Kind::Jo {
            return n.number;
        }
        return jo_of(&n.children, id);
    }
    None
}

impl Session {
    pub(crate) fn ref_call(&mut self, cmd: &str, a: &Value) -> Option<Res> {
        match cmd {
            "rev_list" => Some(self.rev_list()),
            "rev_fetch" => Some(self.rev_fetch()),
            "rev_article" => Some(
                a.get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| "고른 줄이 없습니다".to_string())
                    .and_then(|id| self.rev_article(id as NodeId)),
            ),
            _ => None,
        }
    }

    fn rev_list(&mut self) -> Res {
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let serial = serial(w.project())?;
        let list = fetch_list(&serial)
            .map_err(|e| format!("국가법령정보센터에서 개정 이력을 받지 못했습니다: {e}"))?;
        let rows: Vec<Value> = list.iter().map(row).collect();
        self.revs = Some(Revs {
            serial,
            list,
            docs: Vec::new(),
        });
        Ok(json!({ "list": rows }))
    }

    /// 다음 판 본문 하나를 받는다. 받은 수를 돌려준다.
    fn rev_fetch(&mut self) -> Res {
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let serial = serial(w.project())?;
        let today = self.today.clone();
        let r = self
            .revs
            .as_mut()
            .filter(|r| r.serial == serial)
            .ok_or("개정 이력을 먼저 받아 주세요")?;
        if let Some(next) = r.list.get(r.docs.len()) {
            let doc = fetch_seq(&next.seq, &today)
                .map_err(|e| format!("{} 판을 받지 못했습니다: {e}", dotted(&next.promulgated)))?
                .project
                .current;
            r.docs.push(doc);
        }
        Ok(json!({ "done": r.docs.len(), "total": r.list.len() }))
    }

    /// 고른 줄이 든 조가 바뀐 판과 그 전후 글. 판 본문을 다 받기 전이면 `ready: false`.
    fn rev_article(&self, id: NodeId) -> Res {
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let p = w.project();
        let Some(no) = jo_of(&p.current.body, id) else {
            return Ok(json!({ "jo": null }));
        };
        let jo = label(&Kind::Jo, no);
        let s = serial(p).ok();
        let Some(r) = self.revs.as_ref().filter(|r| {
            Some(&r.serial) == s.as_ref() && r.docs.len() == r.list.len() && !r.list.is_empty()
        }) else {
            return Ok(json!({ "jo": jo, "ready": false }));
        };
        let versions: Vec<(Revision, Doc)> =
            r.list.iter().cloned().zip(r.docs.iter().cloned()).collect();
        let changes: Vec<Value> = article_history(&versions, no)
            .into_iter()
            .map(|(i, c)| json!({ "rev": row(&r.list[i]), "before": c.before, "after": c.after }))
            .collect();
        Ok(
            json!({ "jo": jo, "ready": true, "changes": changes, "oldest": row(r.list.last().expect("빈 목록은 위에서 걸렀다")) }),
        )
    }
}
