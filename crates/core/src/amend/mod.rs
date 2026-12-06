//! 개정문. `docs/amendment-rules.md`.

pub mod changes;
pub mod compose;
pub mod crosscheck;
pub mod diff;
pub mod josa;
pub mod locate;
pub mod quote;
pub mod replay;

use std::collections::HashMap;

use crate::model::{Doc, Kind, Node, NodeId, Num, Project};
use crate::numbering::revised_numbers;
use crate::status::{Change, statuses};

/// 설정값. `docs/amendment-rules.md` 11절.
#[derive(Clone, Debug)]
pub struct Settings {
    pub full_rewrite_ratio: f64,
    pub full_rewrite_replacements: usize,
    pub max_clauses: usize,
    pub range_min: usize,
    pub josa_list: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        let josa = "으로서 로서 으로써 로써 에게서 에게 에서 으로 부터 까지 보다 처럼 이나 이며 은 는 이 가 을 를 의 에 로 와 과 도 만 나 며";
        Self {
            full_rewrite_ratio: 0.67,
            full_rewrite_replacements: 5,
            max_clauses: 12,
            range_min: 3,
            josa_list: josa.split(' ').map(String::from).collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AmendmentText {
    pub title: String,
    pub lead: String,
    pub sentences: Vec<Sentence>,
    /// 조사를 정하지 못한 곳 등 사람이 볼 곳.
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sentence {
    pub clauses: Vec<Clause>,
    pub quotes: Vec<Quote>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause {
    pub text: String,
    pub node_ids: Vec<NodeId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quote {
    pub node_id: NodeId,
    pub lines: Vec<String>,
}

impl Sentence {
    pub fn text(&self) -> String {
        self.clauses
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl AmendmentText {
    /// 사람이 읽는 한 덩어리 글(시험·미리보기용).
    pub fn plain(&self) -> String {
        let mut out = vec![self.title.clone()];
        if !self.lead.is_empty() {
            out.push(self.lead.clone());
        }
        for s in &self.sentences {
            if !s.clauses.is_empty() {
                out.push(s.text());
            }
            out.extend(s.quotes.iter().flat_map(|q| q.lines.iter().cloned()));
        }
        out.join("\n")
    }
}

/// 노드 하나와 그 부모(같은 문서 안).
pub(crate) struct Entry<'a> {
    pub parent: Option<NodeId>,
    pub node: &'a Node,
}

fn index(doc: &Doc) -> HashMap<NodeId, Entry<'_>> {
    let mut out = HashMap::new();
    crate::model::walk(&doc.body, &mut |n, p| {
        out.insert(
            n.id,
            Entry {
                parent: p.map(|p| p.id),
                node: n,
            },
        );
    });
    out
}

/// `n` 아래 번호 있는 줄을 (부모, 단계)마다 1부터. 삭제 자리는 번호를 지운다.
fn fresh_numbers(n: &Node, num: &mut HashMap<NodeId, Num>) {
    let mut count: HashMap<Kind, u32> = HashMap::new();
    for c in &n.children {
        if c.kind.is_numbered() {
            if c.deleted {
                num.remove(&c.id);
            } else {
                let k = count.entry(c.kind.clone()).or_default();
                *k += 1;
                num.insert(c.id, Num::new(*k, 0));
            }
        }
        fresh_numbers(c, num);
    }
}

/// 통째 인용에서 빠지는 줄: 번호를 받지 못한 삭제 자리(전부 고침 안, 제정ㆍ전부개정).
pub(crate) fn dropped(ctx: &Ctx, n: &Node) -> bool {
    n.deleted && n.kind.is_numbered() && !ctx.num.contains_key(&n.id)
}

/// 개정안의 노드별 번호. 일부개정에서 전부 고치거나 신설해 통째 인용하는 노드 아래는 1부터 다시 센 번호다.
/// 개정문ㆍ대비표와 같은 번호를 화면에 보일 때 쓴다.
pub fn numbers(p: &Project, s: &Settings) -> HashMap<NodeId, Num> {
    Ctx::new(p, s).num
}

/// 계산에 쓰는 것을 한곳에.
pub(crate) struct Ctx<'a> {
    pub p: &'a Project,
    pub cur: HashMap<NodeId, Entry<'a>>,
    pub rev: HashMap<NodeId, Entry<'a>>,
    pub status: HashMap<NodeId, Change>,
    /// 개정안 번호.
    pub num: HashMap<NodeId, Num>,
    /// 개정안 미리 순서(위치 정렬용).
    pub order: HashMap<NodeId, usize>,
    pub s: &'a Settings,
}

impl<'a> Ctx<'a> {
    pub fn new(p: &'a Project, s: &'a Settings) -> Self {
        let mut order = HashMap::new();
        crate::model::walk(&p.revised.body, &mut |n, _| {
            let k = order.len();
            order.insert(n.id, k);
        });
        let mut ctx = Self {
            p,
            cur: index(&p.current),
            rev: index(&p.revised),
            status: statuses(&p.current, &p.revised),
            num: revised_numbers(&p.current, &p.revised, p.meta.work_kind),
            order,
            s,
        };
        ctx.renumber_quoted();
        ctx
    }

    /// 전부 고침ㆍ신설로 통째 인용하는 노드 아래는 새로 쓰는 글이다. 일부개정 번호(가지번호ㆍ제자리 번호ㆍ삭제 자리)를
    /// 버리고 단계마다 1부터 다시 센다. 삭제 자리는 번호에서 뺀다(`quote::render`가 건너뛴다).
    fn renumber_quoted(&mut self) {
        if self.p.meta.work_kind != crate::model::WorkKind::Partial {
            return;
        }
        let roots: Vec<NodeId> = changes::collect(self)
            .items
            .iter()
            .filter(|it| matches!(it.kind, changes::ItemKind::Full | changes::ItemKind::Insert))
            .map(|it| it.id)
            .collect();
        for id in roots {
            let node: &'a Node = self.rev[&id].node;
            fresh_numbers(node, &mut self.num);
        }
    }

    pub fn josa(&self) -> Vec<&str> {
        self.s.josa_list.iter().map(String::as_str).collect()
    }

    pub fn is_new(&self, id: NodeId) -> bool {
        self.status.get(&id) == Some(&Change::New)
    }

    pub fn cur_num(&self, id: NodeId) -> Option<Num> {
        self.cur.get(&id).and_then(|e| e.node.number)
    }

    pub fn renumbered(&self, id: NodeId) -> bool {
        match (self.cur_num(id), self.num.get(&id)) {
            (Some(c), Some(&r)) => c != r,
            _ => false,
        }
    }

    /// 조 안 항 자리 수.
    fn hang_slots(n: &Node) -> usize {
        n.children.iter().filter(|c| c.kind == Kind::Hang).count()
    }

    /// 항이 하나뿐이라 「제3조」로 가리키는 조인가.
    pub fn hidden_hang_cur(&self, jo: NodeId) -> bool {
        self.cur
            .get(&jo)
            .is_some_and(|e| Self::hang_slots(e.node) == 1)
    }

    pub fn hidden_hang_rev(&self, jo: NodeId) -> bool {
        self.rev
            .get(&jo)
            .is_some_and(|e| Self::hang_slots(e.node) == 1)
    }

    /// 노드가 속한 조.
    pub fn jo_of(&self, id: NodeId) -> Option<NodeId> {
        let mut at = Some(id);
        while let Some(i) = at {
            let e = self.rev.get(&i).or_else(|| self.cur.get(&i))?;
            if e.node.kind == Kind::Jo {
                return Some(i);
            }
            at = e.parent;
        }
        None
    }

    /// 개정 후 위치(개정안 번호). 부칙에서 「제3조의2의 개정규정」처럼 쓴다.
    pub fn loc_rev(&self, id: NodeId) -> Vec<locate::Comp> {
        let mut out = Vec::new();
        let mut at = Some(id);
        while let Some(i) = at {
            let Some(e) = self.rev.get(&i) else { break };
            let n = e.node;
            let hidden = n.kind == Kind::Hang && e.parent.is_some_and(|p| self.hidden_hang_rev(p));
            let place_kind = n.kind.is_place();
            if n.kind.is_numbered() && !hidden && !place_kind {
                out.push(locate::Comp::new(
                    n.kind.clone(),
                    self.num.get(&i).copied().unwrap_or_default(),
                ));
            }
            at = e.parent;
        }
        out.reverse();
        out
    }

    /// 번호를 바꾸거나 지우는 자리: 자기 칸은 현행 번호, 위 칸은 다시 가리키는 꼴.
    /// 앞 문장에서 조 번호를 이미 바꿨으면 「제11조(종전의 제10조)제1항제3호」다.
    pub fn loc_own_cur(&self, id: NodeId) -> Vec<locate::Comp> {
        let mut v = self.loc_ref(id);
        let kind = self
            .rev
            .get(&id)
            .or_else(|| self.cur.get(&id))
            .map(|e| e.node.kind.clone());
        if let (Some(last), Some(c)) = (v.last_mut(), self.cur_num(id))
            && Some(&last.kind) == kind.as_ref()
        {
            *last = locate::Comp::new(last.kind.clone(), c);
        }
        v
    }

    /// 현행 위치(현행 번호). 숨은 제1항은 빼고, 편·장·절·관은 위치에 쓰지 않는다.
    pub fn loc_cur(&self, id: NodeId) -> Vec<locate::Comp> {
        self.loc(id, false)
    }

    /// 다시 가리키는 위치: 번호가 바뀐 칸은 새 번호에 「(종전의 …)」를 붙인다. 새 노드는 새 번호.
    pub fn loc_ref(&self, id: NodeId) -> Vec<locate::Comp> {
        self.loc(id, true)
    }

    fn loc(&self, id: NodeId, refer: bool) -> Vec<locate::Comp> {
        let mut out = Vec::new();
        let mut at = Some(id);
        while let Some(i) = at {
            let in_cur = self.cur.contains_key(&i) && !self.is_new(i);
            let e = if in_cur { &self.cur[&i] } else { &self.rev[&i] };
            let n = e.node;
            // 다시 가리킬 때는 개정안에서도 항이 하나일 때만 숨긴다. 「제목 외의 부분을 제1항으로」 한 뒤에는
            // 「같은 조 제1항 중」이다[기준 p.747].
            let hidden = n.kind == Kind::Hang
                && e.parent.is_some_and(|p| {
                    if in_cur {
                        self.hidden_hang_cur(p) && (!refer || self.hidden_hang_rev(p))
                    } else {
                        self.hidden_hang_rev(p)
                    }
                });
            let place_kind = n.kind.is_place();
            if n.kind.is_numbered() && !hidden && !place_kind {
                let cur = n.number.filter(|_| in_cur);
                let new = self.num.get(&i).copied();
                let comp = match (refer, cur, new) {
                    (true, Some(c), Some(r)) if c != r => locate::Comp {
                        kind: n.kind.clone(),
                        num: r,
                        old: Some(c),
                    },
                    (_, Some(c), _) => locate::Comp::new(n.kind.clone(), c),
                    (_, None, Some(r)) => locate::Comp::new(n.kind.clone(), r),
                    _ => locate::Comp::new(n.kind.clone(), Num::default()),
                };
                out.push(comp);
            }
            at = e.parent;
        }
        out.reverse();
        out
    }
}

pub use compose::generate;

#[cfg(test)]
mod tests;
