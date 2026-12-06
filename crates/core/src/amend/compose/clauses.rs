//! 조 하나의 구절들: 번호 바꾸기ㆍ제목ㆍ자구ㆍ전부ㆍ삭제ㆍ신설.

use super::*;

impl Composer<'_, '_> {
    /// 조 하나의 구절들.
    fn with_last(&self, mut r: Raw) -> Raw {
        r.last = r.ids.last().map(|&i| Loc::plain(self.ctx.loc_ref(i)));
        r
    }

    pub(super) fn bucket_clauses(&mut self, b: &Bucket) -> Vec<Raw> {
        let ctx = self.ctx;
        let mut raws: Vec<Raw> = Vec::new();
        // 구절 첫 위치는 앞 구절의 마지막 위치를 기준으로 줄여 쓴다(「같은 조」, 「제3항」).
        // 길어서 문장이 나뉘는 자리(max_clauses마다)에서는 처음부터 쓴다.
        let max = ctx.s.max_clauses.max(1);
        let same = |raws: &Vec<Raw>| {
            if raws.len().is_multiple_of(max) {
                None
            } else {
                raws.last().and_then(|r| r.last.clone())
            }
        };

        // 0. 조 자신의 이동·번호 변경: 뒤 구절이 새 번호로 가리키므로 맨 앞.
        // 옮겨 가는 자리의 조들을 함께 밀면 그 밀림을 먼저 쓴다(먼저 옮기면 같은 번호가 둘 생긴다).
        let hosts_jos = b.items.iter().any(|i| {
            i.id != b.jo
                && matches!(i.kind, ItemKind::Renumber { .. })
                && ctx.rev[&i.id].node.kind == Kind::Jo
        });
        if hosts_jos {
            self.renumber_clauses(b, &mut raws, Some(true));
        }
        for it in &b.items {
            if let ItemKind::Renumber { to, .. } = it.kind
                && it.id == b.jo
            {
                let from = self.with_eul(self.locs(&[Loc::plain(ctx.loc_cur(it.id))], None));
                let to =
                    self.with_euro(self.locs(&[Loc::plain(vec![Comp::new(Kind::Jo, to)])], None));
                // 뒤 구절은 「같은 조」 대신 「제2조의2(종전의 제5조)」로 다시 쓴다.
                raws.push(Raw::new(format!("{from} {to}"), Verb::Ha, vec![it.id]));
            }
        }
        // 1. 조 제목
        for it in &b.items {
            if let ItemKind::Title { from, to } = &it.kind {
                let at = self.locs(&[Loc::plain(ctx.loc_ref(it.id))], same(&raws).as_ref());
                let from = self.with_eul(format!("{at}의 제목 “{from}”"));
                let to = self.with_euro(format!("“{to}”"));
                raws.push(self.with_last(Raw::new(format!("{from} {to}"), Verb::Ha, vec![it.id])));
            }
        }
        // 1-2. 번호가 밀리는 자리를 지우기: 번호를 바꾸기 전에 현행 번호로 먼저 지운다.
        // 뒤에 쓰면 「제3항을 삭제한다」가 밀려 온 옛 제2항을 가리킨다.
        // ponytail: 조 자신(새로 지운 조 앞에 조를 넣고 뒤 번호 밀기)은 빠진다. 그 조는 앞 새 조 문장과 따로 놓인다.
        let renumbered = |id: NodeId| {
            b.items
                .iter()
                .any(|i| i.id == id && matches!(i.kind, ItemKind::Renumber { .. }))
        };
        let early: Vec<&Item> = b
            .items
            .iter()
            .filter(|i| i.kind == ItemKind::Delete && i.id != b.jo && renumbered(i.id))
            .collect();
        if !early.is_empty() {
            let raw = self.clause(&early, same(&raws).as_ref());
            raws.push(self.with_last(raw));
        }
        // 2. 번호 변경(조 밀림은 위에서 썼으면 뺀다)
        self.renumber_clauses(b, &mut raws, hosts_jos.then_some(false));
        // 3. 제목 외의 부분을 제1항으로
        for it in b.items.iter().filter(|i| i.kind == ItemKind::FirstHang) {
            let at = self.locs(&[Loc::plain(ctx.loc_ref(it.id))], same(&raws).as_ref());
            raws.push(self.with_last(Raw::new(
                format!("{at} 제목 외의 부분을 제1항으로"),
                Verb::Ha,
                vec![it.id],
            )));
        }
        // 4. 나머지: 개정안 위치 순서, 같은 위치면 자구·전부·삭제·신설
        let rank = |k: &ItemKind| match k {
            ItemKind::Replace { .. } => 0,
            ItemKind::Full => 1,
            ItemKind::Delete => 2,
            _ => 3,
        };
        let mut rest: Vec<&Item> = b
            .items
            .iter()
            .filter(|i| {
                matches!(
                    i.kind,
                    ItemKind::Replace { .. }
                        | ItemKind::Full
                        | ItemKind::Delete
                        | ItemKind::Insert
                        | ItemKind::InsertAllHo
                        | ItemKind::AddTail { .. }
                ) && !early.iter().any(|e| e.id == i.id && e.kind == i.kind)
            })
            .collect();
        rest.sort_by_key(|i| {
            (
                ctx.order.get(&i.id).copied().unwrap_or(usize::MAX),
                rank(&i.kind),
            )
        });
        let mut used = vec![false; rest.len()];
        for i in 0..rest.len() {
            if used[i] {
                continue;
            }
            used[i] = true;
            let it = rest[i];
            // 같이 묶을 짝 찾기
            let mut group = vec![it];
            for j in i + 1..rest.len() {
                if !used[j] && self.groupable(it, rest[j]) {
                    used[j] = true;
                    group.push(rest[j]);
                }
            }
            let raw = self.clause(&group, same(&raws).as_ref());
            raws.push(self.with_last(raw));
        }
        raws
    }

    /// 번호 변경: 같은 부모끼리, 이어진 번호·같은 폭으로 묶고 뒤 묶음부터.
    /// `jo_level`: Some(true)면 조 번호만, Some(false)면 조 아래 번호만, None이면 모두.
    fn renumber_clauses(&mut self, b: &Bucket, raws: &mut Vec<Raw>, jo_level: Option<bool>) {
        let ctx = self.ctx;
        let max = ctx.s.max_clauses.max(1);
        let same = |raws: &Vec<Raw>| {
            if raws.len().is_multiple_of(max) {
                None
            } else {
                raws.last().and_then(|r| r.last.clone())
            }
        };
        let mut by_parent: BTreeMap<Option<NodeId>, Vec<(NodeId, Num, Num)>> = BTreeMap::new();
        for it in &b.items {
            if let ItemKind::Renumber { from, to } = it.kind
                && it.id != b.jo
            {
                let parent = if ctx.rev[&it.id].node.kind == Kind::Jo {
                    None
                } else {
                    ctx.rev[&it.id].parent
                };
                if jo_level.is_none_or(|j| j == parent.is_none()) {
                    by_parent.entry(parent).or_default().push((it.id, from, to));
                }
            }
        }
        for (_, mut v) in by_parent {
            v.sort_by_key(|x| x.1);
            let mut groups: Vec<Vec<(NodeId, Num, Num)>> = Vec::new();
            // 번호끼리 돌아가며 바꾸면 한 구절로: 「제7조 및 제10조를 각각 제10조 및 제7조로」 [기준 p.764],
            // 「제8조부터 제11조까지를 각각 제9조, 제10조, 제11조 및 제8조로」. 나눠 쓰면 앞 구절 뒤에 같은 번호가 둘 생긴다.
            let cyc = cycle_members(&v.iter().map(|x| (x.1, x.2)).collect());
            let (in_cycle, rest): (Vec<_>, Vec<_>) =
                v.into_iter().partition(|x| cyc.contains(&x.1));
            v = rest;
            if !in_cycle.is_empty() {
                groups.push(in_cycle);
            }
            for x in v {
                let joins = groups.last().and_then(|g| g.last()).is_some_and(|l| {
                    l.1.branch == 0
                        && x.1.branch == 0
                        && x.1.main == l.1.main + 1
                        && x.2.main as i64 - x.1.main as i64 == l.2.main as i64 - l.1.main as i64
                });
                if joins {
                    groups.last_mut().unwrap().push(x);
                } else {
                    groups.push(vec![x]);
                }
            }
            for (n, g) in groups.into_iter().rev().enumerate() {
                let froms: Vec<Loc> = g.iter().map(|x| Loc::plain(ctx.loc_own_cur(x.0))).collect();
                let kind = ctx.rev[&g[0].0].node.kind.clone();
                let tos: Vec<Loc> = g
                    .iter()
                    .map(|x| Loc::plain(vec![Comp::new(kind.clone(), x.2)]))
                    .collect();
                let before = same(raws);
                let at = if n > 0 {
                    list_chained(&froms, self.range_min(), before.as_ref())
                } else {
                    self.locs(&froms, before.as_ref())
                };
                let from = self.with_eul(at);
                let to = self.with_euro(self.locs(&tos, None));
                let each = if g.len() > 1 { "각각 " } else { "" };
                raws.push(self.with_last(Raw::new(
                    format!("{from} {each}{to}"),
                    Verb::Ha,
                    g.iter().map(|x| x.0).collect(),
                )));
            }
        }
    }

    /// 한 구절로 묶을 수 있는가.
    fn groupable(&self, a: &Item, b: &Item) -> bool {
        let ctx = self.ctx;
        let parent = |i: &Item| ctx.rev[&i.id].parent;
        match (&a.kind, &b.kind) {
            (ItemKind::Replace { reps: ra, .. }, ItemKind::Replace { reps: rb, .. }) => {
                ra.len() == 1 && rb.len() == 1 && ra[0].from == rb[0].from && ra[0].to == rb[0].to
            }
            (ItemKind::Full, ItemKind::Full)
            | (ItemKind::Delete, ItemKind::Delete)
            | (ItemKind::Insert, ItemKind::Insert) => parent(a) == parent(b),
            _ => false,
        }
    }

    pub(super) fn clause(&mut self, group: &[&Item], same_jo: Option<&Loc>) -> Raw {
        let ctx = self.ctx;
        let ids: Vec<NodeId> = group.iter().map(|i| i.id).collect();
        let each = if group.len() > 1 { "각각 " } else { "" };
        let locs: Vec<Loc> = group
            .iter()
            .map(|i| Loc::plain(ctx.loc_ref(i.id)))
            .collect();
        match &group[0].kind {
            ItemKind::Replace { reps, .. } => {
                let locs: Vec<Loc> = group
                    .iter()
                    .map(|i| {
                        let p = match &i.kind {
                            ItemKind::Replace { part, .. } => *part,
                            _ => Part::Whole,
                        };
                        Loc {
                            comps: ctx.loc_ref(i.id),
                            suffix: self.suffix(i.id, p),
                        }
                    })
                    .collect();
                let at = self.locs(&locs, same_jo);
                let qs: Vec<String> = reps
                    .iter()
                    .map(|r| self.quoted(r, group.len() > 1))
                    .collect();
                Raw::new(format!("{at} 중 {}", qs.join(", ")), Verb::Ha, ids)
            }
            ItemKind::Full => {
                // 조째 고칠 때는 「같은 조」로 쓰지 않는다.
                let same_jo = if ctx.rev[&group[0].id].node.kind == Kind::Jo {
                    None
                } else {
                    same_jo
                };
                let at = self.with_eul(self.locs(&locs, same_jo));
                Raw::quoting(format!("{at} {each}다음과 같이"), Verb::Ha, ids)
            }
            ItemKind::Delete => {
                let same_jo = if ctx.rev[&group[0].id].node.kind == Kind::Jo {
                    None
                } else {
                    same_jo
                };
                // 지우는 자리는 현행 번호로 가리킨다.
                let locs: Vec<Loc> = group
                    .iter()
                    .map(|i| Loc::plain(ctx.loc_own_cur(i.id)))
                    .collect();
                let at = self.with_eul(self.locs(&locs, same_jo));
                Raw::new(format!("{at} {each}"), Verb::Sakje, ids)
            }
            ItemKind::AddTail { part, tail } => {
                let at = self.locs(&locs, same_jo);
                self.tail_quotes.insert(group[0].id, tail.clone());
                let what = self.with_eul(part.word().to_string());
                Raw::quoting(format!("{at}에 {what} 다음과 같이"), Verb::Sinseol, ids)
            }
            ItemKind::InsertAllHo => {
                let at = self.locs(&[Loc::plain(ctx.loc_ref(group[0].id))], same_jo);
                let hos: Vec<NodeId> = ctx.rev[&group[0].id]
                    .node
                    .children
                    .iter()
                    .filter(|c| c.kind == Kind::Ho)
                    .map(|c| c.id)
                    .collect();
                Raw {
                    quotes: hos,
                    ..Raw::new(format!("{at}에 각 호를 다음과 같이"), Verb::Sinseol, ids)
                }
            }
            _ => {
                // 신설
                // 조는 「제3조의2를」, 항·호·목은 「제3조에 제3항을」
                let parent = ctx.rev[&group[0].id].parent.filter(|p| {
                    let k = &ctx.rev[p].node.kind;
                    k.is_numbered() && !k.is_place()
                });
                let Some(parent) = parent else {
                    let at = self.with_eul(self.locs(&locs, None));
                    return Raw::quoting(format!("{at} {each}다음과 같이"), Verb::Sinseol, ids);
                };
                let at = self.locs(&[Loc::plain(ctx.loc_ref(parent))], same_jo);
                let shorts: Vec<Loc> = group
                    .iter()
                    .map(|i| {
                        Loc::plain(vec![Comp::new(
                            ctx.rev[&i.id].node.kind.clone(),
                            ctx.num[&i.id],
                        )])
                    })
                    .collect();
                let new = self.with_eul(self.locs(&shorts, None));
                Raw::quoting(
                    format!("{at}에 {new} {each}다음과 같이"),
                    Verb::Sinseol,
                    ids,
                )
            }
        }
    }
}
