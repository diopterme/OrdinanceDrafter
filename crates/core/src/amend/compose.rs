//! ③ 묶기·순서, ④ 위치, ⑤ 문장 조립. `docs/amendment-rules.md` 2, 6–10절.

use std::collections::BTreeMap;

use super::changes::{AnnexChange, ChangeList, Item, ItemKind, collect};
use super::diff::{Part, Rep};
use super::josa;
use super::locate::{Comp, Loc, list, list_chained};
use super::quote::render;
use super::{AmendmentText, Clause, Ctx, Quote, Sentence, Settings};
use crate::model::{Kind, LawKind, NodeId, Num, Project, WorkKind};
use crate::status::Change;

mod clauses;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verb {
    Ha,
    Sinseol,
    Sakje,
}

impl Verb {
    fn end(self) -> &'static str {
        match self {
            Verb::Ha => "한다.",
            Verb::Sinseol => "신설한다.",
            Verb::Sakje => "삭제한다.",
        }
    }

    fn stem(self) -> &'static str {
        match self {
            Verb::Ha => "하",
            Verb::Sinseol => "신설하",
            Verb::Sakje => "삭제하",
        }
    }
}

/// 맺기 전 구절: 「제3조 중 “A”를 “B”로」 + 동사.
struct Raw {
    body: String,
    verb: Verb,
    ids: Vec<NodeId>,
    quotes: Vec<NodeId>,
    /// 이 구절의 마지막 위치. 다음 구절 위치를 줄여 쓰는 기준.
    last: Option<Loc>,
}

impl Raw {
    fn new(body: String, verb: Verb, ids: Vec<NodeId>) -> Self {
        Self {
            body,
            verb,
            ids,
            quotes: vec![],
            last: None,
        }
    }

    /// 고친 칸 글을 그대로 따옴(「다음과 같이」).
    fn quoting(body: String, verb: Verb, ids: Vec<NodeId>) -> Self {
        Self {
            quotes: ids.clone(),
            ..Self::new(body, verb, ids)
        }
    }
}

/// 조 하나의 묶음.
struct Bucket {
    key: (Num, u8),
    jo: NodeId,
    items: Vec<Item>,
}

fn law_kind_word(k: &LawKind) -> String {
    match k {
        LawKind::Statute(n) if n == "법률" || n.is_empty() => "법률안".into(),
        LawKind::Statute(_) => "령안".into(),
        LawKind::Local(n) | LawKind::AdminRule(n) => {
            format!("{}안", if n.is_empty() { "규칙" } else { n })
        }
    }
}

struct Composer<'c, 'a> {
    ctx: &'c Ctx<'a>,
    warnings: Vec<String>,
    /// 노드 전체 대신 이 글만 인용할 노드(단서·후단 신설).
    tail_quotes: std::collections::HashMap<NodeId, String>,
}

impl Composer<'_, '_> {
    fn eul(&mut self, s: &str) -> &'static str {
        josa::eul(s).unwrap_or_else(|| {
            self.warnings
                .push(format!("「{s}」 뒤 조사(을/를)를 확인하세요"));
            "을"
        })
    }

    fn euro(&mut self, s: &str) -> &'static str {
        josa::euro(s).unwrap_or_else(|| {
            self.warnings
                .push(format!("「{s}」 뒤 조사(으로/로)를 확인하세요"));
            "으로"
        })
    }

    /// `X`를 붙여 「X을」/「X를」.
    fn with_eul(&mut self, s: String) -> String {
        let j = self.eul(&s);
        s + j
    }

    fn with_euro(&mut self, s: String) -> String {
        let j = self.euro(&s);
        s + j
    }

    fn range_min(&self) -> usize {
        self.ctx.s.range_min
    }

    fn locs(&self, locs: &[Loc], before: Option<&Loc>) -> String {
        list(locs, self.range_min(), before)
    }

    /// 「 각 호 외의 부분 단서」 같은 뒤말.
    fn suffix(&self, id: NodeId, part: Part) -> String {
        let cur = self.ctx.cur.get(&id).map(|e| e.node);
        let lower = cur.and_then(|n| {
            n.children
                .iter()
                .find(|c| matches!(c.kind, Kind::Ho | Kind::Mok))
                .map(|c| c.kind.clone())
        });
        let mut s = String::new();
        if let Some(k) = lower {
            s.push_str(if k == Kind::Ho {
                " 각 호 외의 부분"
            } else {
                " 각 목 외의 부분"
            });
        }
        if part != Part::Whole {
            s.push(' ');
            s.push_str(part.word());
        }
        s
    }

    fn quoted(&mut self, r: &Rep, each: bool) -> String {
        let from = self.with_eul(format!("“{}”", r.from));
        let to = self.with_euro(format!("“{}”", r.to));
        if each || r.each {
            format!("{from} 각각 {to}")
        } else {
            format!("{from} {to}")
        }
    }

    /// 구절들을 맺어 문장으로. 길면 나눈다.
    fn finish(&mut self, raws: Vec<Raw>, out: &mut Vec<Sentence>) {
        let max = self.ctx.s.max_clauses.max(1);
        for chunk in raws.chunks(max) {
            let mut s = Sentence::default();
            for (i, r) in chunk.iter().enumerate() {
                let body = r.body.trim_end();
                let end = if i + 1 == chunk.len() {
                    r.verb.end().to_string()
                } else {
                    format!(
                        "{}{}",
                        r.verb.stem(),
                        if i % 2 == 0 { "고," } else { "며," }
                    )
                };
                s.clauses.push(Clause {
                    text: format!("{body} {end}"),
                    node_ids: r.ids.clone(),
                });
                for &q in &r.quotes {
                    let lines = match self.tail_quotes.get(&q) {
                        Some(t) => vec![t.clone()],
                        None => render(self.ctx, self.ctx.rev[&q].node),
                    };
                    s.quotes.push(Quote { node_id: q, lines });
                }
            }
            out.push(s);
        }
    }

    /// 조 없이 글만 있는 예전 부칙(「이 조례는 …까지 효력을 가진다.」). 자구만 바뀌면 「…부칙 중 “A”를 “B”로 한다.」,
    /// 그 밖에는 부칙을 다시 쓴다(「…부칙을 다음과 같이 한다.」)[길라잡이 p.379].
    fn plain_addendum(&mut self, q: &Project, id: NodeId, label: &str) -> Sentence {
        let list = collect(&Ctx::new(q, self.ctx.s));
        let reps: Option<Vec<Rep>> = list
            .items
            .iter()
            .map(|it| match &it.kind {
                ItemKind::Replace { reps, .. } => Some(reps.clone()),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
            .map(|v| v.concat());
        if let Some(reps) = reps.filter(|r| !r.is_empty()) {
            let parts: Vec<String> = reps.iter().map(|r| self.quoted(r, false)).collect();
            let text = format!("{label} 중 {} 한다.", parts.join(" 하고, "));
            return Sentence {
                clauses: vec![Clause {
                    text,
                    node_ids: vec![id],
                }],
                quotes: vec![],
            };
        }
        let head = self.with_eul(label.to_string());
        let lines = q
            .revised
            .body
            .iter()
            .filter(|n| !n.deleted)
            .map(|n| n.text.clone())
            .collect();
        Sentence {
            clauses: vec![Clause {
                text: format!("{head} 다음과 같이 한다."),
                node_ids: vec![id],
            }],
            quotes: vec![Quote { node_id: id, lines }],
        }
    }

    fn buckets(&self, items: Vec<Item>) -> Vec<Bucket> {
        let ctx = self.ctx;
        let mut map: BTreeMap<NodeId, Vec<Item>> = BTreeMap::new();
        // 뒤 번호 밀기로 번호만 바뀐 조는 바로 앞 새 조의 문장에 넣는다.
        let mut host: BTreeMap<NodeId, NodeId> = BTreeMap::new();
        let mut last_new: Option<NodeId> = None;
        let mut jos: Vec<NodeId> = Vec::new();
        crate::model::walk(&ctx.p.revised.body, &mut |n, _| {
            if n.kind == Kind::Jo {
                jos.push(n.id);
            }
        });
        // 조 번호가 돌아가며 바뀌면(제11조를 제8조로 옮겨 제8조부터 제10조까지 밀림) 그 번호 바꾸기를 모두 한 구절에 모아
        // 그 조들 문장보다 앞에 둔다. 새 조 문장에 나눠 넣으면 번호가 꼬인다.
        let renum: BTreeMap<Num, Num> = jos
            .iter()
            .filter(|&&j| !ctx.is_new(j) && ctx.renumbered(j))
            .map(|&j| (ctx.cur_num(j).unwrap(), ctx.num[&j]))
            .collect();
        let cyc = cycle_members(&renum);
        let in_cycle = |j: NodeId| {
            !ctx.is_new(j) && ctx.renumbered(j) && ctx.cur_num(j).is_some_and(|c| cyc.contains(&c))
        };
        let mut cycle_items: Vec<Item> = Vec::new();
        for &j in &jos {
            if in_cycle(j) {
                last_new = None;
                continue;
            }
            match ctx.status[&j] {
                // 옮긴 조가 뒤 조 번호를 밀어내면(제2조를 제3조의2로 옮겨 제3조의2부터 밀림) 새 조처럼 그 밀림을 한 문장에 담는다.
                Change::New => last_new = Some(j),
                Change::Kept { moved: true, .. } if ctx.renumbered(j) => last_new = Some(j),
                Change::Kept { moved: false, .. } if ctx.renumbered(j) => {
                    if let Some(h) = last_new {
                        host.insert(j, h);
                    }
                }
                _ => last_new = None,
            }
        }
        for it in items {
            // 장ㆍ절 제목은 `place_titles`가 따로 쓴다.
            let Some(jo) = ctx.jo_of(it.id) else { continue };
            if matches!(it.kind, ItemKind::Renumber { .. }) && it.id == jo && in_cycle(jo) {
                cycle_items.push(it);
                continue;
            }
            let target = match it.kind {
                ItemKind::Renumber { .. } if it.id == jo => host.get(&jo).copied().unwrap_or(jo),
                _ => jo,
            };
            map.entry(target).or_default().push(it);
        }
        let mut out: Vec<Bucket> = map
            .into_iter()
            .map(|(jo, items)| {
                let key = match ctx.cur_num(jo).filter(|_| !ctx.is_new(jo)) {
                    Some(c) => (c, 1),
                    None => (ctx.num.get(&jo).copied().unwrap_or_default(), 0),
                };
                Bucket { key, jo, items }
            })
            .collect();
        if let Some(&first) = cyc.iter().next() {
            // 어느 조 자신의 묶음도 아니다: 모든 조 번호 변경이 「다른 조」로 쓰이게 없는 노드 번호를 둔다.
            out.push(Bucket {
                key: (first, 0),
                jo: NodeId::MAX,
                items: cycle_items,
            });
        }
        out.sort_by_key(|b| b.key);
        out
    }

    /// 이웃 조의 같은 종류 변경(전부 고침·신설·삭제)이 그 조의 유일한 변경이면 한 문장으로.
    fn merge_neighbors(&mut self, buckets: &[Bucket]) -> Vec<((Num, u8), Vec<Raw>)> {
        let sole = |b: &Bucket| match b.items.as_slice() {
            [it] if it.id == b.jo
                && matches!(
                    it.kind,
                    ItemKind::Full | ItemKind::Insert | ItemKind::Delete
                ) =>
            {
                Some(it.kind.clone())
            }
            _ => None,
        };
        let mut out = Vec::new();
        let mut i = 0;
        while i < buckets.len() {
            let mut j = i;
            if let Some(k) = sole(&buckets[i]) {
                while j + 1 < buckets.len() && sole(&buckets[j + 1]).as_ref() == Some(&k) {
                    j += 1;
                }
            }
            if j > i {
                let items: Vec<&Item> = buckets[i..=j].iter().map(|b| &b.items[0]).collect();
                out.push((buckets[i].key, vec![self.clause(&items, None)]));
            } else {
                out.push((buckets[i].key, self.bucket_clauses(&buckets[i])));
            }
            i = j + 1;
        }
        out
    }

    /// 편ㆍ장ㆍ절ㆍ관 제목 문장. 자리는 그 아래 첫 조 앞(같은 번호 조 문장보다 먼저).
    fn place_titles(&mut self, items: &[Item]) -> Vec<((Num, u8), Vec<Raw>)> {
        let ctx = self.ctx;
        let mut out = Vec::new();
        for it in items {
            let ItemKind::Title { from, to } = &it.kind else {
                continue;
            };
            let Some(e) = ctx.cur.get(&it.id).filter(|_| ctx.jo_of(it.id).is_none()) else {
                continue;
            };
            let n = e.node;
            let mut first = None;
            crate::model::walk(std::slice::from_ref(n), &mut |d, _| {
                if first.is_none() && d.kind == Kind::Jo {
                    first = d.number;
                }
            });
            let at = crate::label::label(&n.kind, n.number.unwrap_or_default());
            let f = self.with_eul(format!("{at}의 제목 “{from}”"));
            let t = self.with_euro(format!("“{to}”"));
            let raw = Raw::new(format!("{f} {t}"), Verb::Ha, vec![it.id]);
            out.push(((first.unwrap_or_default(), 0), vec![raw]));
        }
        out
    }

    fn bulk_sentence(&mut self, term: usize, ids: &[NodeId]) -> Raw {
        let t = &self.ctx.p.choices.bulk[term];
        let josa = self.ctx.josa();
        let locs: Vec<Loc> = ids
            .iter()
            .map(|&id| {
                let cur = self.ctx.cur.get(&id).map_or("", |e| e.node.text.as_str());
                let part = super::diff::diff_text(cur, &cur.replace(&t.from, &t.to), &josa)
                    .map_or(Part::Whole, |d| d.part);
                Loc {
                    comps: self.ctx.loc_ref(id),
                    suffix: self.suffix(id, part),
                }
            })
            .collect();
        let at = self.locs(&locs, None);
        let many = ids.len() > 1
            || self
                .ctx
                .cur
                .get(&ids[0])
                .is_some_and(|e| e.node.text.matches(&t.from).count() > 1);
        let r = Rep {
            from: t.from.clone(),
            to: t.to.clone(),
            each: many,
        };
        let q = self.quoted(&r, false);
        Raw::new(format!("{at} 중 {q}"), Verb::Ha, ids.to_vec())
    }

    /// 별표 파일에서 몇 칸만 바뀌었으면 칸마다 「별표 1의 대강당의 사용료란 중 “A”를 “B”로 한다.」[기준 p.771].
    fn annex_cells(&mut self, id: NodeId, ch: &AnnexChange) -> Option<Vec<Raw>> {
        let p = self.ctx.p;
        let rev = p.revised.annexes.iter().find(|a| a.id == id)?;
        let cur = p.current.annexes.iter().find(|a| a.id == id)?;
        if *ch != AnnexChange::Replaced
            || rev.kind != crate::model::AnnexKind::Byeolpyo
            || (&cur.title, cur.number) != (&rev.title, rev.number)
        {
            return None;
        }
        let edits = crate::annex_text::edits(
            cur.content.as_ref()?,
            rev.content.as_ref()?,
            &self.ctx.josa(),
            self.ctx.s.max_clauses,
        )?;
        let at = crate::label::annex_label(&cur.kind, cur.number);
        Some(
            edits
                .iter()
                .map(|e| {
                    let quotes: Vec<String> =
                        e.reps.iter().map(|r| self.quoted(r, false)).collect();
                    let place = e
                        .place
                        .as_ref()
                        .map_or(at.clone(), |pl| format!("{at}의 {pl}"));
                    Raw::new(
                        format!("{place} 중 {}", quotes.join(", ")),
                        Verb::Ha,
                        vec![id],
                    )
                })
                .collect(),
        )
    }

    fn annex_sentence(&mut self, id: NodeId, ch: &AnnexChange) -> Raw {
        let p = self.ctx.p;
        let a = p.revised.annexes.iter().find(|a| a.id == id).unwrap();
        let num = match ch {
            AnnexChange::New => a.number,
            _ => p
                .current
                .annexes
                .iter()
                .find(|x| x.id == id)
                .map_or(a.number, |x| x.number),
        };
        let at = self.with_eul(crate::label::annex_label(&a.kind, num));
        match ch {
            AnnexChange::New => Raw::new(format!("{at} 별지와 같이"), Verb::Sinseol, vec![id]),
            AnnexChange::Replaced => Raw::new(format!("{at} 별지와 같이"), Verb::Ha, vec![id]),
            AnnexChange::Deleted => Raw::new(at, Verb::Sakje, vec![id]),
        }
    }
}

/// 번호 바꾸기(현행 → 개정) 가운데 돌고 도는 것(제8조→제9조→…→제8조)에 든 현행 번호.
fn cycle_members(map: &BTreeMap<Num, Num>) -> std::collections::BTreeSet<Num> {
    map.keys()
        .copied()
        .filter(|&start| {
            let mut at = start;
            for _ in 0..map.len() {
                match map.get(&at) {
                    Some(&n) if n == start => return true,
                    Some(&n) => at = n,
                    None => return false,
                }
            }
            false
        })
        .collect()
}

impl Composer<'_, '_> {
    /// 제명과 첫 줄(「… 일부를 다음과 같이 개정한다.」).
    fn title_and_lead(&mut self, p: &Project, law: &str) -> (String, String) {
        let kind = law_kind_word(&p.meta.law_kind);
        match p.meta.work_kind {
            WorkKind::Partial => (
                format!("{law} 일부개정{kind}"),
                format!("{law} 일부를 다음과 같이 개정한다."),
            ),
            WorkKind::Full => (
                format!("{law} 전부개정{kind}"),
                format!("{law} 전부를 다음과 같이 개정한다."),
            ),
            WorkKind::Enactment => (format!("{}안", p.revised.title), String::new()),
            // 조례는 「…조례는 이를 폐지한다.」(봉화군 견본, 자치법규 관행). 법령은 그대로 둔다.
            WorkKind::Repeal if matches!(p.meta.law_kind, LawKind::Local(_)) => {
                let j = josa::eun(law).unwrap_or_else(|| {
                    self.warnings
                        .push(format!("「{law}」 뒤 조사(은/는)를 확인하세요"));
                    "은"
                });
                (
                    format!("{law} 폐지{kind}"),
                    format!("{law}{j} 이를 폐지한다."),
                )
            }
            WorkKind::Repeal => {
                let j = self.eul(law);
                (format!("{law} 폐지{kind}"), format!("{law}{j} 폐지한다."))
            }
        }
    }

    /// 일부개정 문장들: 제명, 조마다, 일괄 변경, 별표, 예전 부칙.
    fn partial(&mut self, p: &Project, s: &Settings, sentences: &mut Vec<Sentence>) {
        let list = collect(self.ctx);
        if let Some((from, to)) = &list.title {
            let f = self.with_eul(format!("제명 “{from}”"));
            let t = self.with_euro(format!("“{to}”"));
            self.finish(
                vec![Raw::new(format!("{f} {t}"), Verb::Ha, vec![])],
                sentences,
            );
        }
        let buckets = self.buckets(list.items.clone());
        let mut groups = self.merge_neighbors(&buckets);
        groups.extend(self.place_titles(&list.items));
        groups.sort_by_key(|g| g.0);
        let bulk = self.bulk_slots(&list);
        let mut pending = bulk.into_iter().peekable();
        for (key, raws) in groups {
            while let Some((_, term, ids)) = pending.next_if(|b| b.0 < key) {
                let r = self.bulk_sentence(term, &ids);
                self.finish(vec![r], sentences);
            }
            self.finish(raws, sentences);
        }
        for (_, term, ids) in pending {
            let r = self.bulk_sentence(term, &ids);
            self.finish(vec![r], sentences);
        }
        for (id, ch) in &list.annexes {
            match self.annex_cells(*id, ch) {
                Some(raws) => raws
                    .into_iter()
                    .for_each(|r| self.finish(vec![r], sentences)),
                None => {
                    let r = self.annex_sentence(*id, ch);
                    self.finish(vec![r], sentences);
                }
            }
        }
        self.old_addenda(p, s, sentences);
    }

    /// 일괄 변경 문장은 그 용어가 처음 나오는 조의 자리(그 조 문장 뒤)에 둔다.
    fn bulk_slots(&self, list: &ChangeList) -> Vec<((Num, u8), usize, Vec<NodeId>)> {
        let mut bulk: Vec<((Num, u8), usize, Vec<NodeId>)> = Vec::new();
        for term in 0..self.ctx.p.choices.bulk.len() {
            let mut ids: Vec<NodeId> = list
                .bulk
                .iter()
                .filter(|h| h.term == term)
                .map(|h| h.id)
                .collect();
            ids.sort_by_key(|id| self.ctx.order.get(id).copied());
            let Some(key) = ids
                .iter()
                .filter_map(|&id| self.ctx.jo_of(id))
                .filter_map(|jo| self.ctx.cur_num(jo))
                .min()
            else {
                continue;
            };
            bulk.push(((key, 1), term, ids));
        }
        bulk
    }

    /// 예전 부칙은 별표 뒤[기준 p.768 4)]. 부칙마다 본문 규칙으로 만들고 위치 앞에 그 부칙을 붙인다.
    fn old_addenda(&mut self, p: &Project, s: &Settings, sentences: &mut Vec<Sentence>) {
        for (a, q) in crate::old_addenda::changed(p) {
            let label = crate::old_addenda::label(p, a.id);
            if !q
                .revised
                .body
                .iter()
                .chain(&q.current.body)
                .any(|n| n.kind == Kind::Jo)
            {
                sentences.push(self.plain_addendum(&q, a.id, &label));
                continue;
            }
            let t = generate(&q, s);
            self.warnings.extend(t.warnings);
            for mut st in t.sentences {
                for (i, cl) in st.clauses.iter_mut().enumerate() {
                    if i == 0 {
                        cl.text = format!("{label} {}", cl.text);
                    } else if cl.text.starts_with('제') {
                        cl.text = format!("같은 부칙 {}", cl.text);
                    }
                }
                sentences.push(st);
            }
        }
    }
}

/// 개정문을 만든다.
pub fn generate(p: &Project, s: &Settings) -> AmendmentText {
    let ctx = Ctx::new(p, s);
    let mut c = Composer {
        ctx: &ctx,
        warnings: Vec::new(),
        tail_quotes: Default::default(),
    };
    let law = [&p.meta.law_name, &p.current.title, &p.revised.title]
        .into_iter()
        .find(|t| !t.is_empty())
        .cloned()
        .unwrap_or_default();
    let (title, lead) = c.title_and_lead(p, &law);
    let mut sentences = Vec::new();
    match p.meta.work_kind {
        WorkKind::Partial => c.partial(p, s, &mut sentences),
        WorkKind::Enactment | WorkKind::Full => {
            let quotes = p
                .revised
                .body
                .iter()
                .filter(|n| !n.deleted)
                .map(|n| Quote {
                    node_id: n.id,
                    lines: render(&ctx, n),
                })
                .collect();
            sentences.push(Sentence {
                clauses: vec![],
                quotes,
            });
        }
        WorkKind::Repeal => {}
    }
    AmendmentText {
        title,
        lead,
        sentences,
        warnings: c.warnings,
    }
}
