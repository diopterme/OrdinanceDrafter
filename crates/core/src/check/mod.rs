//! 검사 도구. 고친 본문에서 틀리기 쉬운 곳을 찾아 알린다(고치지는 않는다).

pub mod abbr;
pub mod basis;
pub mod cites;
pub mod ease;
pub mod numbers;
pub mod order;
pub mod refs;
pub mod spacing;

use std::collections::HashMap;

use crate::model::{Kind, Node, NodeId, Project, WorkKind, walk};
use crate::status::{Change, statuses};

/// 앞 가리킴과 이 말로 이어지면 같은 쪽을 가리킨다(「「법」 제3조 및 제5조」, 「제3조제1항과 제5항」).
const JOINERS: [&str; 8] = ["및", ",", "ㆍ", "·", "또는", "부터", "와", "과"];

/// 알릴 것 하나: 어느 칸, 무슨 말, 기준 책 근거(찾은 것만), 고칠 말이 정해졌으면 그것.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub id: NodeId,
    pub text: String,
    pub basis: Option<&'static basis::Basis>,
    pub fix: Option<Fix>,
}

/// 바꾸기 단추로 고칠 것: 칸 글의 `start`(바이트)부터 `found`를 `to`로.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub start: usize,
    pub found: String,
    pub to: String,
}

/// 여러 칸에서 같은 글을 모두 바꾼다(되돌리기 한 번). 그 글이 없는 칸이 있으면 None(그사이 글이 바뀌었다).
pub fn replace_in(p: &Project, ids: &[NodeId], found: &str, to: &str) -> Option<Project> {
    let mut out = p.clone();
    for &id in ids {
        let n = crate::model::find(&out.revised.body, id)?;
        if found.is_empty() || !n.text.contains(found) {
            return None;
        }
        let text = n.text.replace(found, to);
        out = crate::ops::set_text(&out, id, &text)?;
    }
    Some(out)
}

/// 검사할 칸과 그 칸의 현행 글: 새로 넣거나 고친 칸(제정ㆍ전부개정은 모든 칸). 지운 칸ㆍ표는 뺀다.
/// 현행 글이 있으면 현행에도 있던 것은 알리지 않는 데 쓴다.
pub fn edited(p: &Project) -> Vec<(&Node, Option<&str>)> {
    let all = matches!(p.meta.work_kind, WorkKind::Enactment | WorkKind::Full);
    let st = statuses(&p.current, &p.revised);
    let mut cur: HashMap<NodeId, &Node> = HashMap::new();
    walk(&p.current.body, &mut |n, _| {
        cur.insert(n.id, n);
    });
    let mut out = Vec::new();
    walk(&p.revised.body, &mut |n, _| {
        let changed = match st.get(&n.id) {
            Some(Change::New) => true,
            Some(Change::Kept { modified, .. }) => *modified,
            _ => false,
        };
        if n.deleted || n.kind == Kind::Table || !(all || changed) {
            return;
        }
        out.push((
            n,
            if all {
                None
            } else {
                cur.get(&n.id).map(|o| o.text.as_str())
            },
        ));
    });
    out
}
