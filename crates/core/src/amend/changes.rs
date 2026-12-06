//! ① 변경 목록과 ② 흡수. `docs/amendment-rules.md` 4–5절.
//!
//! 대비표(`comparison-table-rules.md`)도 이 목록에서 만든다.

use std::collections::HashSet;

use super::Ctx;
use super::diff::{Part, Rep, TextDiff, apply, diff_text, diff_text_words};
use crate::model::{Kind, Node, NodeId, Num, Rewrite};
use crate::status::Change;

#[derive(Clone, Debug, PartialEq)]
pub enum ItemKind {
    /// 조 제목 바꿈.
    Title {
        from: String,
        to: String,
    },
    /// 자구 변경.
    Replace {
        part: Part,
        reps: Vec<Rep>,
    },
    /// 전부 고침(아래 줄 포함).
    Full,
    /// 신설(아래 줄 포함).
    Insert,
    /// 처음 생기는 호 전부를 「각 호」로 신설. id = 부모.
    InsertAllHo,
    /// 숨은 제1항 조에 새 항: 「제목 외의 부분을 제1항으로」. id = 조.
    FirstHang,
    Delete,
    /// 단서·후단 신설: 현행 글 뒤에 문장이 붙었다. `tail`은 붙은 문장.
    AddTail {
        part: Part,
        tail: String,
    },
    /// 번호만 바뀜(이동 포함).
    Renumber {
        from: Num,
        to: Num,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: NodeId,
    pub kind: ItemKind,
}

/// 일괄 변경 용어가 들어간 노드.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulkHit {
    pub term: usize,
    pub id: NodeId,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AnnexChange {
    New,
    Replaced,
    Deleted,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangeList {
    /// 제명 (현행, 개정안).
    pub title: Option<(String, String)>,
    /// 개정안 순서.
    pub items: Vec<Item>,
    pub bulk: Vec<BulkHit>,
    pub annexes: Vec<(NodeId, AnnexChange)>,
}

fn all_ids(n: &Node, out: &mut HashSet<NodeId>) {
    out.insert(n.id);
    for c in &n.children {
        all_ids(c, out);
    }
}

fn subtree_text(n: &Node) -> String {
    let mut s = format!("{} {}", n.title.as_deref().unwrap_or(""), n.text);
    for c in &n.children {
        s.push(' ');
        s.push_str(&subtree_text(c));
    }
    s
}

/// 개정안 글을 현행 순서로 늘어놓는다. 순서만 바꾼 것은 글 고침으로 세지 않는다(번호 변경으로 따로 쓴다).
fn subtree_text_in_cur_order(rev: &Node, cur: &Node) -> String {
    let mut s = format!("{} {}", rev.title.as_deref().unwrap_or(""), rev.text);
    let at = |c: &Node| {
        cur.children
            .iter()
            .position(|x| x.id == c.id)
            .unwrap_or(usize::MAX)
    };
    let mut kids: Vec<&Node> = rev.children.iter().collect();
    kids.sort_by_key(|c| at(c));
    for c in kids {
        s.push(' ');
        match cur.children.iter().find(|x| x.id == c.id) {
            Some(cc) => s.push_str(&subtree_text_in_cur_order(c, cc)),
            None => s.push_str(&subtree_text(c)),
        }
    }
    s
}

struct Collector<'c, 'a> {
    ctx: &'c Ctx<'a>,
    out: ChangeList,
    absorbed: HashSet<NodeId>,
    /// 기호 없는 글(Text·표)이 바뀌어 전부 고침으로 쓸 노드.
    force_full: HashSet<NodeId>,
    first_hang_done: HashSet<NodeId>,
    all_ho_done: HashSet<NodeId>,
}

impl Collector<'_, '_> {
    fn override_of(&self, id: NodeId) -> Option<Rewrite> {
        self.ctx.p.choices.rewrite.get(&id).copied()
    }

    /// 현행 글에 일괄 변경을 먼저 적용한 글과, 걸린 용어 번호들.
    fn bulk_applied(&self, cur: &str, rev: &str) -> (String, Vec<usize>) {
        let mut text = cur.to_string();
        let mut hits = Vec::new();
        for (i, t) in self.ctx.p.choices.bulk.iter().enumerate() {
            if !t.from.is_empty() && text.contains(&t.from) && rev.contains(&t.to) {
                text = text.replace(&t.from, &t.to);
                hits.push(i);
            }
        }
        (text, hits)
    }

    /// 자구 변경으로 쓸 수 있으면 그 결과, 전부 고침이면 None.
    fn words_or_full(&self, id: NodeId, cur: &str, rev: &str) -> Option<TextDiff> {
        if self.force_full.contains(&id) {
            return None;
        }
        match self.override_of(id) {
            Some(Rewrite::Full) => None,
            Some(Rewrite::Words) => diff_text_words(cur, rev, &self.ctx.josa()),
            None => diff_text(cur, rev, &self.ctx.josa()).filter(|d| {
                d.ratio < self.ctx.s.full_rewrite_ratio
                    && d.reps.len() < self.ctx.s.full_rewrite_replacements
            }),
        }
    }

    fn jo_is_full(&self, jo: &Node) -> bool {
        if self.force_full.contains(&jo.id) {
            return true;
        }
        match self.override_of(jo.id) {
            Some(Rewrite::Full) => return true,
            Some(Rewrite::Words) => return false,
            None => {}
        }
        let Some(cur) = self.ctx.cur.get(&jo.id).map(|e| e.node) else {
            return false;
        };
        // 이미 삭제된 조는 그대로 삭제 자리다(제목을 달고 온 「제12조(사용허가) 삭제」의 제목이 빠져도).
        if cur.deleted && jo.deleted {
            return false;
        }
        // 항 하나뿐인 조의 그 항 글을 전부 고치면 조째 고친다. 그 항은 「제2조」로 가리키므로
        // 항만 인용하면 조 머리 없는 「① …」이 된다. 딸린 호가 있어도 같다(호는 조 인용에 그대로 들어간다).
        if let ([ch], [rh]) = (cur.children.as_slice(), jo.children.as_slice())
            && ch.id == rh.id
            && ch.kind == Kind::Hang
            && rh.kind == Kind::Hang
            && ch.text != rh.text
        {
            // 사용자가 그 항을 「자구 고침」으로 골랐으면 조째 고치지 않는다.
            if self.override_of(rh.id) == Some(Rewrite::Words) {
                return false;
            }
            let (c, _) = self.bulk_applied(&ch.text, &rh.text);
            if c != rh.text && self.words_or_full(rh.id, &c, &rh.text).is_none() {
                return true;
            }
            if rh.children.is_empty() && ch.children.is_empty() {
                return false;
            }
        }
        let (a, b) = (subtree_text(cur), subtree_text_in_cur_order(jo, cur));
        a != b
            && diff_text(&a, &b, &self.ctx.josa())
                .is_none_or(|d| d.ratio >= self.ctx.s.full_rewrite_ratio)
    }

    fn absorb(&mut self, n: &Node) {
        all_ids(n, &mut self.absorbed);
    }

    fn push(&mut self, id: NodeId, kind: ItemKind) {
        self.out.items.push(Item { id, kind });
    }

    fn visit(&mut self, n: &Node) {
        if self.absorbed.contains(&n.id) {
            return;
        }
        let ctx = self.ctx;
        let status = ctx.status[&n.id];
        let place_kind = n.kind.is_place();
        match status {
            Change::New if !place_kind => return self.new_node(n),
            Change::Deleted if !place_kind => {
                self.push(n.id, ItemKind::Delete);
                // 앞에 새 칸이 들어가 지운 자리 번호도 밀리면(②를 지우고 ① 뒤에 새 항) 그 번호 변경도 쓴다.
                // 지우는 구절이 먼저 현행 번호로 가리키고(`compose`), 그 자리가 뒤로 밀린다.
                if n.kind.is_numbered() && ctx.renumbered(n.id) {
                    self.push(
                        n.id,
                        ItemKind::Renumber {
                            from: ctx.cur_num(n.id).unwrap(),
                            to: ctx.num[&n.id],
                        },
                    );
                }
                return;
            }
            Change::Kept { modified, .. } if !place_kind => {
                if n.kind.is_numbered() && ctx.renumbered(n.id) {
                    self.push(
                        n.id,
                        ItemKind::Renumber {
                            from: ctx.cur_num(n.id).unwrap(),
                            to: ctx.num[&n.id],
                        },
                    );
                }
                if n.kind == Kind::Jo {
                    if self.jo_is_full(n) {
                        self.push(n.id, ItemKind::Full);
                        return self.absorb(n);
                    }
                    let cur_title = ctx.cur[&n.id].node.title.clone().unwrap_or_default();
                    let rev_title = n.title.clone().unwrap_or_default();
                    if cur_title != rev_title && !n.deleted {
                        self.push(
                            n.id,
                            ItemKind::Title {
                                from: format!("({cur_title})"),
                                to: format!("({rev_title})"),
                            },
                        );
                    }
                }
                // 글을 고치면서 처음으로 목을 단 호는 호째 새로 쓴다(기존 법령안편집기와 같음).
                if modified && n.kind == Kind::Ho && self.override_of(n.id) != Some(Rewrite::Words)
                {
                    let cur = ctx.cur[&n.id].node;
                    if cur.children.is_empty()
                        && !n.children.is_empty()
                        && self.bulk_applied(&cur.text, &n.text).0 != n.text
                    {
                        self.push(n.id, ItemKind::Full);
                        return self.absorb(n);
                    }
                }
                if (modified || self.force_full.contains(&n.id)) && n.kind != Kind::Jo {
                    self.modified(n);
                    if self.absorbed.contains(&n.id) {
                        return;
                    }
                }
            }
            // 편·장·절·관의 제목 개정: 「제2장의 제목 “A”를 “B”로 한다.」 [자치법규 입안 길라잡이(2022) p.377]
            Change::Kept { .. } if !n.deleted && ctx.cur[&n.id].node.title != n.title => {
                let from = ctx.cur[&n.id].node.title.clone().unwrap_or_default();
                self.push(
                    n.id,
                    ItemKind::Title {
                        from,
                        to: n.title.clone().unwrap_or_default(),
                    },
                );
            }
            // 편·장·절·관의 신설·삭제는 첫 판에서 뺀다(13절).
            _ => {}
        }
        for c in &n.children {
            self.visit(c);
        }
    }

    fn modified(&mut self, n: &Node) {
        let cur = &self.ctx.cur[&n.id].node.text;
        let (applied, hits) = self.bulk_applied(cur, &n.text);
        if applied == n.text && !self.force_full.contains(&n.id) {
            self.out
                .bulk
                .extend(hits.into_iter().map(|term| BulkHit { term, id: n.id }));
            return;
        }
        // 「제3조에 단서를 다음과 같이 신설한다」 [기준 p.754]
        let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let (a, r) = (norm(&applied), norm(&n.text));
        if a.ends_with('.')
            && let Some(tail) = r.strip_prefix(&a).map(str::trim)
            && !tail.is_empty()
            && self.override_of(n.id) != Some(Rewrite::Full)
        {
            self.out
                .bulk
                .extend(hits.into_iter().map(|term| BulkHit { term, id: n.id }));
            let part = if tail.starts_with("다만,") {
                Part::Proviso
            } else {
                Part::Back
            };
            return self.push(
                n.id,
                ItemKind::AddTail {
                    part,
                    tail: tail.to_string(),
                },
            );
        }
        match self.words_or_full(n.id, &applied, &n.text) {
            Some(d)
                if apply(&applied, &d.reps)
                    .split_whitespace()
                    .eq(n.text.split_whitespace()) =>
            {
                self.out
                    .bulk
                    .extend(hits.into_iter().map(|term| BulkHit { term, id: n.id }));
                match self
                    .split_proviso(n.id, &applied, &n.text)
                    .filter(|_| d.part == Part::Whole)
                {
                    Some(parts) => {
                        for (part, reps) in parts {
                            self.push(n.id, ItemKind::Replace { part, reps });
                        }
                    }
                    None => self.push(
                        n.id,
                        ItemKind::Replace {
                            part: d.part,
                            reps: d.reps,
                        },
                    ),
                }
            }
            _ => {
                self.push(n.id, ItemKind::Full);
                self.absorb(n);
            }
        }
    }

    /// 본문과 단서 양쪽을 고쳤으면 따로 인용한다: 「제1항 본문 중 …로 하고, 같은 항 단서 중 …로」(4.2절 5번).
    /// 나눠 지을 수 없거나 한쪽 인용 글이 다른 쪽에도 있어 자리가 헷갈리면 None.
    fn split_proviso(&self, id: NodeId, cur: &str, rev: &str) -> Option<Vec<(Part, Vec<Rep>)>> {
        let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let (cur, rev) = (norm(cur), norm(rev));
        let cut = |s: &str| s.find(". 다만, ").map(|i| i + 1);
        let (ic, ir) = (cut(&cur)?, cut(&rev)?);
        let mut out = Vec::new();
        for (part, c, r) in [
            (Part::Main, &cur[..ic], &rev[..ir]),
            (Part::Proviso, cur[ic..].trim(), rev[ir..].trim()),
        ] {
            if c == r {
                continue;
            }
            let d = match self.override_of(id) {
                Some(Rewrite::Words) => diff_text_words(c, r, &self.ctx.josa()),
                _ => diff_text(c, r, &self.ctx.josa()),
            }?;
            if d.reps
                .iter()
                .any(|x| cur.matches(&x.from).count() != c.matches(&x.from).count())
            {
                return None;
            }
            out.push((part, d.reps));
        }
        (out.len() == 2).then_some(out)
    }

    fn new_node(&mut self, n: &Node) {
        let ctx = self.ctx;
        let parent = ctx.rev[&n.id].parent;
        let parent_existing = parent.filter(|p| ctx.cur.contains_key(p) && !ctx.is_new(*p));
        if let Some(p) = parent_existing {
            let cur_parent = ctx.cur[&p].node;
            let rev_parent = ctx.rev[&p].node;
            let ho_new: Vec<&Node> = rev_parent
                .children
                .iter()
                .filter(|c| c.kind == Kind::Ho)
                .collect();
            let first_ho = n.kind == Kind::Ho
                && !cur_parent.children.iter().any(|c| c.kind == Kind::Ho)
                && ho_new.iter().all(|c| ctx.is_new(c.id));
            if first_ho {
                if self.all_ho_done.insert(p) {
                    self.push(p, ItemKind::InsertAllHo);
                    for h in ho_new {
                        self.absorb(h);
                    }
                }
                return;
            }
            if n.kind == Kind::Hang && ctx.hidden_hang_cur(p) && self.first_hang_done.insert(p) {
                self.push(p, ItemKind::FirstHang);
            }
        }
        self.push(n.id, ItemKind::Insert);
        self.absorb(n);
    }
}

/// 기호 없는 줄이 바뀐 곳은 가장 가까운 번호 있는 조상을 전부 고침으로.
fn force_full_targets(ctx: &Ctx) -> HashSet<NodeId> {
    let mut out = HashSet::new();
    crate::model::walk(&ctx.p.revised.body, &mut |n, _| {
        let changed = match ctx.status[&n.id] {
            Change::Kept { modified, .. } => modified,
            _ => true,
        };
        if n.kind.is_numbered() || !changed {
            return;
        }
        let mut at = ctx.rev[&n.id].parent;
        while let Some(p) = at {
            if ctx.rev[&p].node.kind.is_numbered() {
                // 항 하나뿐인 조의 그 항이면 조째 고친다(「제4조」로 가리키는 항만 인용하면 「① …」이 된다).
                let jo = ctx.rev[&p].parent.filter(|&j| {
                    ctx.rev[&p].node.kind == Kind::Hang
                        && ctx.hidden_hang_cur(j)
                        && ctx.hidden_hang_rev(j)
                });
                out.insert(jo.unwrap_or(p));
                break;
            }
            at = ctx.rev[&p].parent;
        }
    });
    out
}

pub(crate) fn collect(ctx: &Ctx) -> ChangeList {
    let mut c = Collector {
        ctx,
        out: ChangeList::default(),
        absorbed: HashSet::new(),
        force_full: force_full_targets(ctx),
        first_hang_done: HashSet::new(),
        all_ho_done: HashSet::new(),
    };
    let (cur, rev) = (&ctx.p.current, &ctx.p.revised);
    if cur.title != rev.title {
        c.out.title = Some((cur.title.clone(), rev.title.clone()));
    }
    for n in &rev.body {
        c.visit(n);
    }
    for a in &rev.annexes {
        let old = cur.annexes.iter().find(|x| x.id == a.id);
        let change = match old {
            None => Some(AnnexChange::New),
            Some(o) if a.deleted && !o.deleted => Some(AnnexChange::Deleted),
            Some(o) if !a.deleted && (o.file != a.file || o.title != a.title) => {
                Some(AnnexChange::Replaced)
            }
            _ => None,
        };
        if let Some(ch) = change {
            c.out.annexes.push((a.id, ch));
        }
    }
    c.out
}

/// 변경 목록만 밖에서 쓸 때(대비표).
pub fn changes(p: &crate::model::Project, s: &super::Settings) -> ChangeList {
    collect(&Ctx::new(p, s))
}
