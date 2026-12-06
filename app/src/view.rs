//! 화면에 보일 것 전부. 고칠 때마다 통째로 다시 만든다(조례는 수십 조라 충분히 빠르다).

use std::collections::HashMap;

use ordinance_core::addenda;
use ordinance_core::amend::{self, Settings};
use ordinance_core::compare::{self, Row, Span};
use ordinance_core::label::label;
use ordinance_core::layout;
use ordinance_core::model::*;
use ordinance_core::status::{Change, statuses};
use serde_json::{Value, json};

use crate::parts::{ITEM_KINDS, annex_kind_name, eff_json, item_kind_name};
use crate::session::Work;
use ordinance_core::label::annex_label;

pub fn kind_name(k: &Kind) -> &'static str {
    match k {
        Kind::Pyeon => "Pyeon",
        Kind::Jang => "Jang",
        Kind::Jeol => "Jeol",
        Kind::Gwan => "Gwan",
        Kind::Jo => "Jo",
        Kind::Hang => "Hang",
        Kind::Ho => "Ho",
        Kind::Mok => "Mok",
        Kind::Sub1 => "Sub1",
        Kind::Sub2 => "Sub2",
        Kind::Sub3 => "Sub3",
        Kind::Sub4 => "Sub4",
        Kind::Text => "Text",
        Kind::Table => "Table",
        Kind::Image(_) => "Image",
        Kind::Free(_) => "Free",
    }
}

fn work_name(w: WorkKind) -> &'static str {
    match w {
        WorkKind::Enactment => "Enactment",
        WorkKind::Partial => "Partial",
        WorkKind::Full => "Full",
        WorkKind::Repeal => "Repeal",
    }
}

fn status_name(c: Option<&Change>) -> &'static str {
    match c {
        Some(Change::New) => "new",
        Some(Change::Deleted) => "del",
        Some(Change::Kept {
            modified: true,
            moved: true,
        }) => "modmove",
        Some(Change::Kept { modified: true, .. }) => "mod",
        Some(Change::Kept { moved: true, .. }) => "move",
        _ => "same",
    }
}

/// 항이 하나뿐인 조의 항은 번호를 보이지 않는다.
fn single_hang(jo: &Node) -> bool {
    jo.kind == Kind::Jo && jo.children.iter().filter(|c| c.kind == Kind::Hang).count() == 1
}

fn line_label(n: &Node, num: Option<Num>, parent: Option<&Node>) -> String {
    if !n.kind.is_numbered() || (n.kind == Kind::Hang && parent.is_some_and(single_hang)) {
        return match &n.kind {
            Kind::Free(sym) => sym.clone(),
            _ => String::new(),
        };
    }
    num.map(|v| label(&n.kind, v)).unwrap_or_default()
}

struct Ctx<'a> {
    p: &'a Project,
    nums: HashMap<NodeId, Num>,
    status: HashMap<NodeId, Change>,
}

impl Ctx<'_> {
    fn line(&self, n: &Node, parent: Option<&Node>, depth: usize) -> Value {
        let st = self.status.get(&n.id);
        let fresh_or_moved = matches!(st, Some(Change::New | Change::Kept { moved: true, .. }));
        let modified = matches!(st, Some(Change::Kept { modified: true, .. }));
        let rewrite = match self.p.choices.rewrite.get(&n.id) {
            Some(Rewrite::Words) => "Words",
            Some(Rewrite::Full) => "Full",
            None => "Auto",
        };
        json!({
            "id": n.id,
            "kind": kind_name(&n.kind),
            "label": line_label(n, self.nums.get(&n.id).copied(), parent),
            "title": n.title,
            "text": n.text,
            "depth": depth,
            "status": status_name(st),
            "deleted": n.deleted,
            "rewrite": rewrite,
            "canRewrite": modified && matches!(n.kind, Kind::Jo | Kind::Hang | Kind::Ho),
            "shift": n.shift_after,
            "canShift": fresh_or_moved && matches!(n.kind, Kind::Jo | Kind::Ho),
            "was": self.was(n, modified),
        })
    }

    /// 고친 줄의 현행 글: 빠진 어절(x)과 새 어절(x)을 표시한 두 줄.
    fn was(&self, n: &Node, modified: bool) -> Value {
        if !modified {
            return Value::Null;
        }
        let Some(c) = find(&self.p.current.body, n.id) else {
            return Value::Null;
        };
        let (cur, rev) = word_diff(&c.text, &n.text);
        let title = (c.title != n.title).then(|| c.title.clone().unwrap_or_default());
        json!({ "cur": cur, "rev": rev, "title": title })
    }

    fn lines(&self, n: &Node, parent: Option<&Node>, depth: usize, out: &mut Vec<Value>) {
        out.push(self.line(n, parent, depth));
        for c in &n.children {
            self.lines(c, Some(n), depth + 1, out);
        }
    }

    /// 조ㆍ장 하나씩 한 덩어리. 편ㆍ장ㆍ절ㆍ관은 머리 줄만 덩어리가 되고 그 아래는 따로 덩어리.
    fn blocks(&self, nodes: &[Node], parent: Option<&Node>, out: &mut Vec<Value>) {
        for n in nodes {
            let mut lines = Vec::new();
            if n.kind.is_place() {
                lines.push(self.line(n, parent, 0));
            } else {
                self.lines(n, parent, 0, &mut lines);
            }
            let changed = lines.iter().any(|l| l["status"] != "same");
            out.push(json!({
                "id": n.id,
                "kind": kind_name(&n.kind),
                "changed": changed,
                "lines": lines,
                "cur": current_lines(&self.p.current, n.id, n.kind.is_place()),
            }));
            if n.kind.is_place() {
                self.blocks(&n.children, Some(n), out);
            }
        }
    }
}

/// 어절 단위 비교. 같은 어절은 `x: false`.
fn word_diff(a: &str, b: &str) -> (Value, Value) {
    let a: Vec<&str> = a.split_whitespace().collect();
    let b: Vec<&str> = b.split_whitespace().collect();
    let (n, m) = (a.len(), b.len());
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let (mut ka, mut kb) = (Vec::new(), Vec::new());
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            ka.push((a[i], false));
            kb.push((b[j], false));
            i += 1;
            j += 1;
        } else if j < m && (i == n || lcs[i][j + 1] >= lcs[i + 1][j]) {
            kb.push((b[j], true));
            j += 1;
        } else {
            ka.push((a[i], true));
            i += 1;
        }
    }
    let spans = |v: Vec<(&str, bool)>| -> Value {
        let mut out: Vec<(String, bool)> = Vec::new();
        for (w, x) in v {
            match out.last_mut() {
                Some((t, lx)) if *lx == x => {
                    t.push(' ');
                    t.push_str(w);
                }
                _ => out.push((w.to_string(), x)),
            }
        }
        out.into_iter()
            .map(|(t, x)| json!({ "t": t, "x": x }))
            .collect()
    };
    (spans(ka), spans(kb))
}

/// 같은 ID의 현행 덩어리(현행 번호).
fn current_lines(cur: &Doc, id: NodeId, head_only: bool) -> Vec<Value> {
    let mut found: Option<(&Node, Option<&Node>)> = None;
    walk(&cur.body, &mut |n, p| {
        if n.id == id {
            found = Some((n, p));
        }
    });
    let Some((n, parent)) = found else {
        return Vec::new();
    };
    let mut out = Vec::new();
    fn go(n: &Node, parent: Option<&Node>, depth: usize, head_only: bool, out: &mut Vec<Value>) {
        out.push(json!({ "id": n.id, "kind": kind_name(&n.kind), "label": line_label(n, n.number, parent), "title": n.title, "text": n.text, "depth": depth, "deleted": n.deleted }));
        if !head_only {
            for c in &n.children {
                go(c, Some(n), depth + 1, false, out);
            }
        }
    }
    go(n, parent, 0, head_only, &mut out);
    out
}

fn spans(v: &[Span]) -> Value {
    v.iter()
        .map(|s| match s {
            Span::Text(t) => json!({ "t": t }),
            Span::Underline(t) => json!({ "u": t }),
            Span::Dashes(n) => json!({ "d": n }),
        })
        .collect()
}

/// 대비표 칸 한 문단을 한글과 같은 줄로 나눈다. 줄표 수는 한글 글꼴 폭으로 셌으므로, 화면도 같은 줄 나눔과
/// 조각 폭(em)으로 그려야 줄표 끝과 바뀐 글이 맞는다. 줄 앞 빈칸은 한글 파일과 같이 넣는다.
fn cell_para(p: &compare::Para) -> Value {
    let mut pieces: Vec<(char, String)> = p
        .spans
        .iter()
        .map(|s| match s {
            Span::Text(t) => ('t', t.clone()),
            Span::Underline(t) => ('u', t.clone()),
            Span::Dashes(n) => ('d', "-".repeat(*n)),
        })
        .collect();
    let text: String = pieces.iter().map(|x| x.1.as_str()).collect();
    let lead = layout::lead_spaces(&text);
    if lead > 0 {
        pieces.insert(0, ('t', " ".repeat(lead)));
    }
    let full = format!("{}{text}", " ".repeat(lead));
    let starts = layout::starts(&full, layout::CELL_WIDTH);
    let hang = layout::text_hang(&full) / layout::EM;
    let mut lines: Vec<Vec<Value>> = vec![Vec::new(); starts.len()];
    let mut at = 0;
    for (k, piece) in pieces {
        let chars: Vec<char> = piece.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let line = starts.iter().rposition(|&s| s <= at + i).unwrap_or(0);
            let end = starts
                .get(line + 1)
                .map_or(chars.len(), |&s| (s - at).min(chars.len()));
            let part: String = chars[i..end].iter().collect();
            let w = layout::text_width(&part);
            lines[line].push(match k {
                'd' => json!({ "d": part.chars().count(), "w": w }),
                'u' => json!({ "u": part, "w": w }),
                _ => json!({ "t": part, "w": w }),
            });
            i = end;
        }
        at += chars.len();
    }
    json!({ "hang": hang, "lines": lines })
}

fn paras(v: &[compare::Para]) -> Value {
    v.iter().map(cell_para).collect()
}

fn table(p: &Project, s: &Settings) -> Value {
    let rows: Vec<Value> = compare::table(p, s)
        .rows
        .iter()
        .map(|r| match r {
            Row::Pair { current, revised, node_ids } => json!({ "center": false, "cur": paras(current), "rev": paras(revised), "ids": node_ids }),
            Row::Center { current, revised, node_ids } => json!({ "center": true, "cur": [spans(current)], "rev": [spans(revised)], "ids": node_ids }),
        })
        .collect();
    json!({ "available": p.meta.work_kind == WorkKind::Partial, "rows": rows })
}

fn law_word(k: &LawKind) -> &str {
    match k {
        LawKind::Statute(s) | LawKind::AdminRule(s) | LawKind::Local(s) => s,
    }
}

/// 사람이 볼 곳: 빈 칸, 조 제목 없음, 밀린 번호.
fn checks(c: &Ctx, out: &mut Vec<Value>) {
    let p = c.p;
    let jo_label = |id: NodeId| {
        c.nums
            .get(&id)
            .map(|n| label(&Kind::Jo, *n))
            .unwrap_or_default()
    };
    let mut jo_of: HashMap<NodeId, NodeId> = HashMap::new();
    walk(&p.revised.body, &mut |n, parent| {
        let jo = if n.kind == Kind::Jo {
            Some(n.id)
        } else {
            parent.and_then(|x| jo_of.get(&x.id).copied())
        };
        if let Some(j) = jo {
            jo_of.insert(n.id, j);
        }
        if n.deleted {
            return;
        }
        let at = jo.map(jo_label).unwrap_or_default();
        if n.kind == Kind::Jo && n.title.as_deref().unwrap_or("").trim().is_empty() {
            out.push(json!({ "kind": "empty", "jo": at, "text": "제목이 비었습니다", "id": n.id }));
        }
        let holds_text = !matches!(
            n.kind,
            Kind::Jo
                | Kind::Pyeon
                | Kind::Jang
                | Kind::Jeol
                | Kind::Gwan
                | Kind::Image(_)
                | Kind::Table
        );
        if holds_text && n.text.trim().is_empty() {
            out.push(json!({ "kind": "empty", "jo": at, "text": "빈 칸이 있습니다", "id": n.id }));
        }
    });
    // 결과 표의 조문 칸.
    let at = |id: NodeId| jo_of.get(&id).map(|&j| jo_label(j)).unwrap_or_default();
    out.extend(
        ordinance_core::check::order::check(p)
            .into_iter()
            .map(|f| json!({ "kind": "order", "jo": at(f.id), "text": f.text, "id": f.id })),
    );
    // 바꾸기 단추: 칸 글의 start부터 found를 to로.
    let fix = |f: &Option<ordinance_core::check::Fix>| {
        f.as_ref()
            .map(|x| json!({ "start": x.start, "found": x.found, "to": x.to }))
    };
    out.extend(ordinance_core::check::refs::stale(p).into_iter().map(|f| json!({ "kind": "refs", "jo": at(f.id), "text": f.text, "id": f.id, "basis": f.basis.map(|b| b.line()), "fix": fix(&f.fix) })));
    let spacing = ordinance_core::check::spacing::check(p)
        .into_iter()
        .map(|f| ("spacing", f));
    let abbr = ordinance_core::check::abbr::check(p)
        .into_iter()
        .map(|f| ("abbr", f));
    for (kind, f) in spacing.chain(abbr) {
        out.push(json!({ "kind": kind, "jo": at(f.id), "text": f.text, "id": f.id, "basis": f.basis.map(|b| b.line()), "fix": fix(&f.fix) }));
    }
}

/// 부칙 자리(③ 1~3).
fn addendum(p: &Project, nums: &HashMap<NodeId, Num>, blocks: &[Value]) -> Value {
    let e = &p.addendum.effective;
    let mut jos = Vec::new();
    walk(&p.revised.body, &mut |n, _| {
        if n.kind == Kind::Jo {
            let name = format!(
                "{}{}",
                nums.get(&n.id)
                    .map(|x| label(&Kind::Jo, *x))
                    .unwrap_or_default(),
                n.title
                    .as_ref()
                    .map(|t| format!("({t})"))
                    .unwrap_or_default()
            );
            let changed = blocks
                .iter()
                .any(|b| b["id"] == n.id && b["changed"] == true);
            jos.push(json!({ "id": n.id, "name": name, "label": nums.get(&n.id).map(|x| label(&Kind::Jo, *x)), "changed": changed, "deleted": n.deleted }));
        }
    });
    let items: Vec<Value> = p.addendum.items.iter().map(|i| json!({ "id": i.id, "kind": item_kind_name(i.kind), "title": i.title, "body": i.body })).collect();
    let templates: Vec<Value> = ITEM_KINDS
        .iter()
        .map(|(k, n)| {
            let (title, body) = addenda::template(*k, &p.meta.law_kind);
            json!({ "kind": n, "title": title, "body": body })
        })
        .collect();
    json!({
        "default": eff_json(&e.default),
        "perNode": e.per_node.iter().map(|(id, d)| json!({ "id": id, "date": eff_json(d) })).collect::<Vec<_>>(),
        "jos": jos,
        "items": items,
        "templates": templates,
    })
}

fn annexes(w: &Work) -> Value {
    let p = w.project();
    p.revised
        .annexes
        .iter()
        .map(|a| {
            let old = p.current.annexes.iter().find(|x| x.id == a.id);
            let status = match old {
                None => "new",
                Some(o) if a.deleted && !o.deleted => "del",
                Some(o) if o.file != a.file || o.title != a.title || o.number != a.number => "mod",
                _ => "same",
            };
            json!({
                "id": a.id, "kind": annex_kind_name(a.kind), "label": annex_label(&a.kind, a.number),
                "main": a.number.main, "branch": a.number.branch, "title": a.title,
                "file": a.file.as_ref().map(|f| f.rsplit_once('.').map_or("", |(_, e)| e).to_string()),
                "status": status, "deleted": a.deleted, "watching": w.watch.iter().any(|(i, _, _)| *i == a.id),
            })
        })
        .collect()
}

/// 예전 부칙(일부개정만). 부칙마다 본문 자리에 놓고 본문과 같은 덩어리로 보인다.
fn old_addenda(p: &Project, s: &Settings) -> Value {
    if p.meta.work_kind != WorkKind::Partial {
        return json!([]);
    }
    p.current
        .addenda
        .iter()
        .filter_map(|a| {
            let q = ordinance_core::old_addenda::view(p, a.id)?;
            let c = Ctx {
                p: &q,
                nums: amend::numbers(&q, s),
                status: statuses(&q.current, &q.revised),
            };
            let mut blocks = Vec::new();
            c.blocks(&q.revised.body, None, &mut blocks);
            Some(json!({
                "id": a.id,
                "head": ordinance_core::old_addenda::header(a),
                "label": p.choices.addendum_labels.get(&a.id),
                "auto": ordinance_core::old_addenda::auto_label(p, a.id),
                "blocks": blocks,
            }))
        })
        .collect()
}

/// 견본의 채울 자리(③ 3번).
const BLANKS: [&str; 2] = ["○", "∼"];

pub fn build(w: &Work, today: &str, settings: &crate::settings::Settings, doc: &str) -> Value {
    let p = w.project();
    let s = Settings::default();
    let c = Ctx {
        p,
        nums: amend::numbers(p, &s),
        status: statuses(&p.current, &p.revised),
    };
    let mut blocks = Vec::new();
    if p.meta.work_kind != WorkKind::Repeal {
        c.blocks(&p.revised.body, None, &mut blocks);
    }
    let cur_blocks: Vec<Value> = if p.meta.work_kind == WorkKind::Repeal {
        p.current
            .body
            .iter()
            .map(|n| json!({ "id": n.id, "cur": current_lines(&p.current, n.id, false) }))
            .collect()
    } else {
        Vec::new()
    };

    let a = amend::generate(p, &s);
    let ad = addenda::generate(p, &s, today);
    let sentences: Vec<Value> = a.sentences.iter().map(|x| json!({ "text": x.text(), "quotes": x.quotes.iter().map(|q| &q.lines).collect::<Vec<_>>(), "ids": x.clauses.iter().flat_map(|c| c.node_ids.clone()).collect::<Vec<_>>() })).collect();
    let changed_jo = blocks
        .iter()
        .filter(|b| b["kind"] == "Jo" && b["changed"] == true)
        .count();
    let file_name = w
        .path
        .as_ref()
        .and_then(|x| x.file_stem())
        .map(|x| x.to_string_lossy().into_owned());

    json!({
        "meta": {
            "title": p.revised.title,
            "lawName": p.meta.law_name,
            "lawKind": law_word(&p.meta.law_kind),
            "work": work_name(p.meta.work_kind),
            "fileName": file_name,
            "dirty": w.dirty(),
            "canUndo": w.hist.can_undo(),
            "canRedo": w.hist.can_redo(),
            "effective": p.meta.source.as_ref().map(|x| x.effective_date.clone()),
            "titleChanged": p.current.title != p.revised.title && p.meta.work_kind != WorkKind::Enactment,
            "changedJo": changed_jo,
        },
        "blocks": blocks,
        "oldAddenda": old_addenda(p, &s),
        "repealed": cur_blocks,
        "amend": { "title": a.title, "lead": a.lead, "sentences": sentences, "plain": a.plain() },
        "addenda": { "title": ad.title, "lines": ad.lines },
        "addendum": addendum(p, &c.nums, &blocks),
        "annexes": annexes(w),
        "proposal": { "reason": p.proposal.reason, "points": p.proposal.main_points },
        "watching": !w.watch.is_empty(),
        "docs": crate::docs::view(p, settings, doc),
        "settings": settings.json(),
        "table": table(p, &s),
    })
}

/// 검토 목록(⑥ 2~5번). 「검사 시작」을 누를 때만 돈다(⑥ 9번). 인터넷이 드는 법령 인용은 따로(`check_cmds`).
pub fn review(w: &Work, today: &str) -> Value {
    let p = w.project();
    let s = Settings::default();
    let c = Ctx {
        p,
        nums: amend::numbers(p, &s),
        status: statuses(&p.current, &p.revised),
    };
    let mut items: Vec<Value> = Vec::new();
    checks(&c, &mut items);
    items.extend(
        amend::generate(p, &s)
            .warnings
            .iter()
            .map(|t| json!({ "kind": "amend", "text": t })),
    );
    items.extend(
        addenda::generate(p, &s, today)
            .warnings
            .iter()
            .map(|t| json!({ "kind": "addenda", "text": t, "place": "addenda" })),
    );
    for it in &p.addendum.items {
        if BLANKS
            .iter()
            .any(|b| it.title.contains(b) || it.body.contains(b))
        {
            items.push(json!({ "kind": "addenda", "text": format!("부칙 「{}」에 채울 자리(○, ∼)가 남았습니다", it.title), "place": "addenda" }));
        }
    }
    items.extend(
        w.notes
            .iter()
            .map(|t| json!({ "kind": "annex", "text": t, "place": "annex" })),
    );
    if p.meta.work_kind != WorkKind::Repeal {
        items.extend(ease(&c));
    }
    json!({ "items": items })
}

/// 쉬운 말 검사(고친 칸만). 사람이 하나씩 보고 바꾸거나 그대로 둔다.
fn ease(c: &Ctx) -> Vec<Value> {
    let jo_of = crate::check_cmds::jo_names_by(&c.p.revised.body, &c.nums);
    let around = |id: NodeId, a: usize, b: usize| {
        let t = find(&c.p.revised.body, id).map_or("", |n| n.text.as_str());
        crate::check_cmds::around(t, a, b)
    };
    ordinance_core::check::ease::check(c.p)
        .into_iter()
        .map(|(f, h)| {
            let (pre, post) = around(f.id, h.start, h.end);
            json!({ "kind": "ease", "id": f.id, "jo": jo_of.get(&f.id), "start": h.start, "found": h.found, "to": h.to, "help": h.help, "pre": pre, "post": post })
        })
        .collect()
}
