//! 되짚기 검사: 만든 개정문 글을 현행에 실제로 적용해 개정안과 똑같아지는지 본다.
//!
//! 개정문을 만드는 쪽의 칸 ID는 쓰지 않고 글만 읽는다. 「제3조제1항 중 “A”를 “B”로」를 읽어 현행 제3조제1항에서
//! A를 찾아 B로 바꾸는 식이다. 다 적용한 뒤 조문 줄을 개정안 줄과 견준다. 틀린 곳을 글로 돌려준다(비면 통과).

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use super::{AmendmentText, Settings, generate, numbers};
use crate::import::text::{line_kind, parse_lines};
use crate::label::{annex_label, hangul_order, label};
use crate::model::{AnnexKind, Kind, Node, NodeId, Num, Project, WorkKind};

/// 개정문을 만들어 되짚는다.
pub fn check(p: &Project) -> Vec<String> {
    check_text(p, &generate(p, &Settings::default()))
}

/// 주어진 개정문을 되짚는다.
pub fn check_text(p: &Project, a: &AmendmentText) -> Vec<String> {
    let mut r = Replay::new(p);
    let law = [&p.meta.law_name, &p.current.title, &p.revised.title]
        .into_iter()
        .find(|t| !t.is_empty())
        .cloned()
        .unwrap_or_default();
    match p.meta.work_kind {
        WorkKind::Partial => {
            if a.lead != format!("{law} 일부를 다음과 같이 개정한다.") {
                r.bad(format!("머리말이 다릅니다: {}", a.lead));
            }
            for s in &a.sentences {
                r.sentence(s);
            }
            r.compare_annexes(p);
        }
        WorkKind::Full | WorkKind::Enactment => {
            let mut body = Vec::new();
            for s in &a.sentences {
                if !s.clauses.is_empty() {
                    r.bad(format!(
                        "전부개정ㆍ제정에 지시 구절이 있습니다: {}",
                        s.text()
                    ));
                }
                for q in &s.quotes {
                    body.extend(r.parse_quote(&q.lines));
                }
            }
            r.body = body;
            r.title = p.revised.title.clone();
        }
        WorkKind::Repeal => {
            if !a.sentences.is_empty() {
                r.bad("폐지인데 본문 문장이 있습니다".into());
            }
            return r.problems;
        }
    }
    if r.title != p.revised.title {
        r.bad(format!(
            "제명이 다릅니다: 적용 결과 「{}」, 개정안 「{}」",
            r.title, p.revised.title
        ));
    }
    let got = render(&r.body);
    let want = render(&expected(p));
    if got != want {
        r.bad(diff_lines(&got, &want));
    }
    r.problems
}

/// 개정안 본문을 개정문ㆍ대비표와 같은 번호로. 번호를 받지 못한 삭제 자리는 뺀다.
pub(crate) fn expected(p: &Project) -> Vec<Node> {
    let nums = numbers(p, &Settings::default());
    fn go(nodes: &[Node], nums: &HashMap<NodeId, Num>, top: bool, full: bool) -> Vec<Node> {
        nodes
            .iter()
            .filter(|n| !(n.kind.is_numbered() && !nums.contains_key(&n.id)))
            .filter(|n| !(top && full && n.deleted))
            .map(|n| {
                let mut c = n.clone();
                if n.kind.is_numbered() {
                    c.number = nums.get(&n.id).copied();
                }
                c.children = go(&n.children, nums, false, full);
                c
            })
            .collect()
    }
    let full = matches!(p.meta.work_kind, WorkKind::Full | WorkKind::Enactment);
    go(&p.revised.body, &nums, true, full)
}

// ───────────── 위치 읽기 ─────────────

static COMP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:제(\d+)(조|항|호|장|절|관|편)(?:의(\d+))?|([가-힣])목|(\d+)\)|([가-힣])\)|\((\d+)\)|\(([가-힣])\))(?:\(종전의 ([^)]*)\))?").unwrap()
});

#[derive(Clone, Debug, PartialEq)]
struct C {
    kind: Kind,
    num: Num,
    old: Option<Num>,
}

fn rank(k: &Kind) -> u8 {
    match k {
        Kind::Pyeon => 0,
        Kind::Jang => 1,
        Kind::Jeol => 2,
        Kind::Gwan => 3,
        Kind::Jo => 4,
        Kind::Hang => 5,
        Kind::Ho => 6,
        Kind::Mok => 7,
        Kind::Sub1 => 8,
        Kind::Sub2 => 9,
        Kind::Sub3 => 10,
        Kind::Sub4 => 11,
        _ => 12,
    }
}

fn hangul_num(s: &str) -> Option<u32> {
    (1..=28).find(|&i| hangul_order(i) == s)
}

/// 위치 한 칸을 읽는다.
fn comp(s: &str) -> Option<(C, &str)> {
    let c = COMP.captures(s)?;
    let n = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
    let (kind, num) = if let Some(m) = n(1) {
        let kind = match &c[2] {
            "조" => Kind::Jo,
            "항" => Kind::Hang,
            "호" => Kind::Ho,
            "장" => Kind::Jang,
            "절" => Kind::Jeol,
            "관" => Kind::Gwan,
            _ => Kind::Pyeon,
        };
        (kind, Num::new(m, n(3).unwrap_or(0)))
    } else if let Some(m) = c.get(4) {
        (Kind::Mok, Num::new(hangul_num(m.as_str())?, 0))
    } else if let Some(m) = n(5) {
        (Kind::Sub1, Num::new(m, 0))
    } else if let Some(m) = c.get(6) {
        (Kind::Sub2, Num::new(hangul_num(m.as_str())?, 0))
    } else if let Some(m) = n(7) {
        (Kind::Sub3, Num::new(m, 0))
    } else {
        (Kind::Sub4, Num::new(hangul_num(&c[8])?, 0))
    };
    let old = c.get(9).and_then(|m| comp(m.as_str())).map(|(o, _)| o.num);
    Some((C { kind, num, old }, &s[c[0].len()..]))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Whole,
    Main,
    Proviso,
    Front,
    Back,
}

#[derive(Clone, Debug)]
struct Item {
    path: Vec<C>,
    /// 「A부터 B까지」의 B.
    end: Option<Vec<C>>,
    part: Part,
    /// 「각 호 외의 부분」ㆍ「각 목 외의 부분」.
    outer: bool,
}

/// 위치 목록 「제2조제1항, 같은 조 제2항제1호 및 제4조 본문」을 읽고 남은 글을 돌려준다.
fn loc_list<'s>(mut s: &'s str, prev: &mut Option<Vec<C>>) -> Option<(Vec<Item>, &'s str)> {
    let mut items = Vec::new();
    loop {
        let mut base: Option<Vec<C>> = None;
        if let Some(r) = s.strip_prefix("같은 ") {
            let unit = r.chars().next()?;
            let k = match unit {
                '조' => Kind::Jo,
                '항' => Kind::Hang,
                '호' => Kind::Ho,
                '목' => Kind::Mok,
                _ => return None,
            };
            let p = prev.as_ref()?;
            base = Some(
                p.iter()
                    .filter(|c| rank(&c.kind) <= rank(&k))
                    .cloned()
                    .collect(),
            );
            s = &r[unit.len_utf8()..];
            if let Some(r) = s.strip_prefix(' ').filter(|r| comp(r).is_some()) {
                s = r;
            }
        }
        let mut comps = Vec::new();
        while let Some((c, r)) = comp(s) {
            comps.push(c);
            s = r;
        }
        let path = match (base, comps.first()) {
            (Some(b), _) => b.into_iter().chain(comps).collect::<Vec<_>>(),
            (None, None) => break,
            (None, Some(f)) if rank(&f.kind) <= rank(&Kind::Jo) => comps,
            (None, Some(f)) => {
                let r = rank(&f.kind);
                prev.iter()
                    .flatten()
                    .filter(|c| rank(&c.kind) < r)
                    .cloned()
                    .chain(comps)
                    .collect()
            }
        };
        let mut end = None;
        if let Some(r) = s.strip_prefix("부터 ") {
            let (c, r) = comp(r)?;
            s = r.strip_prefix("까지")?;
            let mut e = path.clone();
            *e.last_mut()? = c;
            end = Some(e);
        }
        let mut outer = false;
        for w in [" 각 호 외의 부분", " 각 목 외의 부분"] {
            if let Some(r) = s.strip_prefix(w) {
                outer = true;
                s = r;
            }
        }
        let mut part = Part::Whole;
        for (w, p) in [
            (" 본문", Part::Main),
            (" 단서", Part::Proviso),
            (" 전단", Part::Front),
            (" 후단", Part::Back),
        ] {
            if let Some(r) = s.strip_prefix(w) {
                part = p;
                s = r;
            }
        }
        *prev = Some(end.clone().unwrap_or_else(|| path.clone()));
        items.push(Item {
            path,
            end,
            part,
            outer,
        });
        if let Some(r) = s.strip_prefix(", ").or_else(|| s.strip_prefix(" 및 ")) {
            s = r;
        } else {
            break;
        }
    }
    (!items.is_empty()).then_some((items, s))
}

/// 「A부터 B까지」를 낱낱이.
fn expand(it: &Item) -> Vec<Vec<C>> {
    let Some(end) = &it.end else {
        return vec![it.path.clone()];
    };
    let (a, b) = (it.path.last().unwrap().num, end.last().unwrap().num);
    let nums: Vec<Num> = if a.main == b.main {
        (a.branch..=b.branch).map(|x| Num::new(a.main, x)).collect()
    } else {
        (a.main..=b.main).map(|m| Num::new(m, 0)).collect()
    };
    nums.into_iter()
        .map(|n| {
            let mut p = it.path.clone();
            let last = p.last_mut().unwrap();
            last.num = n;
            last.old = None;
            p
        })
        .collect()
}

fn eul(s: &str) -> Option<&str> {
    for j in ["을", "를"] {
        if let Some(r) = s.strip_prefix(j) {
            return Some(r.strip_prefix(' ').unwrap_or(r));
        }
    }
    None
}

fn each(s: &str) -> (bool, &str) {
    match s.strip_prefix("각각 ").or_else(|| s.strip_prefix("각각")) {
        Some(r) => (true, r),
        None => (false, s),
    }
}

/// 「“A”를 각각 “B”로, “C”를 “D”로」.
fn reps(mut s: &str) -> Option<Vec<(String, String, bool)>> {
    let mut out = Vec::new();
    loop {
        let r = s.strip_prefix('“')?;
        let (a, r) = r.split_once('”')?;
        let r = eul(r)?;
        let (many, r) = each(r);
        let r = r.strip_prefix('“')?;
        let (b, r) = r.split_once('”')?;
        let r = r.strip_prefix("으로").or_else(|| r.strip_prefix("로"))?;
        out.push((a.to_string(), b.to_string(), many));
        match r.strip_prefix(", ") {
            Some(r) => s = r,
            None if r.is_empty() => return Some(out),
            None => return None,
        }
    }
}

// ───────────── 적용 ─────────────

#[derive(Clone, Copy, PartialEq)]
enum Verb {
    Ha,
    Sinseol,
    Sakje,
}

fn split_verb(t: &str) -> Option<(&str, Verb)> {
    for (stem, v) in [
        ("신설하", Verb::Sinseol),
        ("삭제하", Verb::Sakje),
        ("하", Verb::Ha),
    ] {
        for end in ["고,", "며,"] {
            if let Some(b) = t.strip_suffix(&format!(" {stem}{end}")) {
                return Some((b, v));
            }
        }
    }
    for (end, v) in [
        (" 신설한다.", Verb::Sinseol),
        (" 삭제한다.", Verb::Sakje),
        (" 한다.", Verb::Ha),
    ] {
        if let Some(b) = t.strip_suffix(end) {
            return Some((b, v));
        }
    }
    None
}

struct AnnexState {
    kind: AnnexKind,
    num: Num,
    deleted: bool,
    said: bool,
}

struct Replay {
    body: Vec<Node>,
    title: String,
    /// 현행 번호(ID별). 지우기ㆍ번호 바꾸기는 현행 번호로 가리킨다.
    orig: HashMap<NodeId, Num>,
    annexes: Vec<AnnexState>,
    next_id: NodeId,
    problems: Vec<String>,
    // 문장 안 상태
    prev: Option<Vec<C>>,
    quotes: std::collections::VecDeque<Vec<String>>,
    clause: String,
}

fn same_annex_kind(a: &AnnexKind, b: &AnnexKind) -> bool {
    a == b || (*a != AnnexKind::Byeolpyo && *b != AnnexKind::Byeolpyo)
}

impl Replay {
    fn new(p: &Project) -> Self {
        let mut orig = HashMap::new();
        crate::model::walk(&p.current.body, &mut |n, _| {
            if let Some(x) = n.number {
                orig.insert(n.id, x);
            }
        });
        let annexes = p
            .current
            .annexes
            .iter()
            .map(|a| AnnexState {
                kind: a.kind,
                num: a.number,
                deleted: a.deleted,
                said: false,
            })
            .collect();
        Self {
            body: p.current.body.clone(),
            title: p.current.title.clone(),
            orig,
            annexes,
            next_id: p.next_id + 1_000_000,
            problems: Vec::new(),
            prev: None,
            quotes: Default::default(),
            clause: String::new(),
        }
    }

    fn bad(&mut self, s: String) {
        self.problems.push(s);
    }

    fn bad_here(&mut self, s: &str) {
        let m = format!("{s}: 「{}」", self.clause);
        self.problems.push(m);
    }

    fn sentence(&mut self, s: &super::Sentence) {
        self.prev = None;
        self.quotes = s.quotes.iter().map(|q| q.lines.clone()).collect();
        for c in &s.clauses {
            self.clause = c.text.clone();
            if let Err(e) = self.apply(&c.text) {
                self.bad_here(&e);
            }
        }
        if !self.quotes.is_empty() {
            self.clause = s.text();
            self.bad_here(&format!(
                "쓰지 않은 인용이 {}개 남았습니다",
                self.quotes.len()
            ));
        }
    }

    fn take_quote(&mut self) -> Result<Vec<String>, String> {
        self.quotes
            .pop_front()
            .ok_or_else(|| "「다음과 같이」 뒤 인용이 모자랍니다".to_string())
    }

    fn apply(&mut self, text: &str) -> Result<(), String> {
        let (body, verb) = split_verb(text).ok_or("맺는 말(하고ㆍ하며ㆍ한다)을 읽지 못했습니다")?;
        if let Some(r) = body.strip_prefix("제명 ") {
            let reps = reps(r).ok_or("제명 구절을 읽지 못했습니다")?;
            for (a, b, _) in reps {
                if self.title != a {
                    return Err(format!(
                        "제명 「{a}」이 현행 제명 「{}」과 다릅니다",
                        self.title
                    ));
                }
                self.title = b;
            }
            return Ok(());
        }
        if body.starts_with("별표") || body.starts_with("별지") {
            return self.annex(body, verb);
        }
        let mut prev = self.prev.clone();
        let (items, rest) = loc_list(body, &mut prev).ok_or("위치를 읽지 못했습니다")?;
        self.prev = prev;
        if let Some(r) = rest.strip_prefix(" 중 ") {
            let reps = reps(r).ok_or("“A”를 “B”로 부분을 읽지 못했습니다")?;
            return self.replace(&items, &reps);
        }
        if let Some(r) = rest.strip_prefix("의 제목 ") {
            let reps = reps(r).ok_or("제목 구절을 읽지 못했습니다")?;
            let path = self.find(&items[0].path, false)?;
            let n = at_mut(&mut self.body, &path);
            // 조 제목은 괄호째(「(등록)」), 장ㆍ절 제목은 괄호 없이 인용한다.
            let paren = n.kind == Kind::Jo;
            for (a, b, _) in reps {
                let cur = n
                    .title
                    .as_ref()
                    .map(|t| if paren { format!("({t})") } else { t.clone() });
                if cur.as_deref() != Some(a.as_str()) {
                    return Err(format!("제목 「{a}」이 현행 제목 {cur:?}과 다릅니다"));
                }
                n.title = Some(if paren {
                    b.trim_start_matches('(').trim_end_matches(')').to_string()
                } else {
                    b
                });
            }
            return Ok(());
        }
        if rest == " 제목 외의 부분을 제1항으로" {
            let path = self.find(&items[0].path, false)?;
            let n = at_mut(&mut self.body, &path);
            if n.children.iter().filter(|c| c.kind == Kind::Hang).count() != 1 {
                return Err("항이 하나인 조가 아닙니다".into());
            }
            return Ok(());
        }
        if let Some(r) = rest.strip_prefix("에 ") {
            return self.insert_under(&items, r);
        }
        let r = eul(rest).ok_or("위치 뒤 「을/를」을 읽지 못했습니다")?;
        let (many, r) = each(r);
        let targets: Vec<Vec<C>> = items.iter().flat_map(expand).collect();
        if many != (targets.len() > 1) {
            return Err(format!(
                "「각각」이 {}습니다(대상 {}개)",
                if many { "있" } else { "없" },
                targets.len()
            ));
        }
        match (r, verb) {
            ("다음과 같이", Verb::Ha) => self.full(&targets),
            ("다음과 같이", Verb::Sinseol) => self.insert_jo(&targets),
            ("", Verb::Sakje) => self.delete(&targets),
            (r, Verb::Ha) => self.renumber(&targets, r),
            _ => Err("구절 모양을 읽지 못했습니다".into()),
        }
    }

    /// 위치를 나무 안 자리(차례 번호 목록)로. `cur`면 현행 번호로 찾는다.
    fn find(&self, path: &[C], cur: bool) -> Result<Vec<usize>, String> {
        let num = |n: &Node| {
            if cur {
                self.orig.get(&n.id).copied()
            } else {
                n.number
            }
        };
        let first = path.first().ok_or("빈 위치")?;
        let mut hits = Vec::new();
        fn search(
            nodes: &[Node],
            at: &mut Vec<usize>,
            f: &dyn Fn(&Node) -> bool,
            hits: &mut Vec<Vec<usize>>,
        ) {
            for (i, n) in nodes.iter().enumerate() {
                at.push(i);
                if f(n) {
                    hits.push(at.clone());
                }
                search(&n.children, at, f, hits);
                at.pop();
            }
        }
        search(
            &self.body,
            &mut Vec::new(),
            &|n| n.kind == first.kind && num(n) == Some(first.num),
            &mut hits,
        );
        let mut at = match hits.len() {
            1 => hits.remove(0),
            0 => return Err(format!("{}이(가) 없습니다", label(&first.kind, first.num))),
            _ => {
                return Err(format!(
                    "{}이(가) 둘 이상입니다",
                    label(&first.kind, first.num)
                ));
            }
        };
        self.check_old(&at, first)?;
        for c in &path[1..] {
            let node = at_ref(&self.body, &at);
            let pick = |n: &Node| {
                n.children
                    .iter()
                    .position(|x| x.kind == c.kind && num(x) == Some(c.num))
            };
            match pick(node) {
                Some(i) => at.push(i),
                None => {
                    let hangs: Vec<usize> = node
                        .children
                        .iter()
                        .enumerate()
                        .filter(|(_, x)| x.kind == Kind::Hang)
                        .map(|(i, _)| i)
                        .collect();
                    let hidden = node.kind == Kind::Jo
                        && hangs.len() == 1
                        && rank(&c.kind) > rank(&Kind::Hang);
                    let i = hidden
                        .then(|| pick(&node.children[hangs[0]]))
                        .flatten()
                        .ok_or_else(|| {
                            format!(
                                "{} 아래 {}이(가) 없습니다",
                                label(&node.kind, node.number.unwrap_or_default()),
                                label(&c.kind, c.num)
                            )
                        })?;
                    at.push(hangs[0]);
                    at.push(i);
                }
            }
            self.check_old(&at, c)?;
        }
        Ok(at)
    }

    /// 「제4항(종전의 제3항)」이면 찾은 줄의 현행 번호가 제3항인지.
    fn check_old(&self, at: &[usize], c: &C) -> Result<(), String> {
        let Some(old) = c.old else { return Ok(()) };
        let n = at_ref(&self.body, at);
        if self.orig.get(&n.id) != Some(&old) {
            return Err(format!(
                "{}의 현행 번호가 {}이 아닙니다",
                label(&c.kind, c.num),
                label(&c.kind, old)
            ));
        }
        Ok(())
    }

    /// 자구를 고칠 글: 조는 숨은 제1항 글.
    fn text_node(&self, mut at: Vec<usize>) -> Vec<usize> {
        let n = at_ref(&self.body, &at);
        if n.kind == Kind::Jo {
            let hangs: Vec<usize> = n
                .children
                .iter()
                .enumerate()
                .filter(|(_, x)| x.kind == Kind::Hang)
                .map(|(i, _)| i)
                .collect();
            if hangs.len() == 1 {
                at.push(hangs[0]);
            }
        }
        at
    }

    fn replace(&mut self, items: &[Item], reps: &[(String, String, bool)]) -> Result<(), String> {
        for it in items {
            for path in expand(it) {
                let at = self.find(&path, false)?;
                let at = self.text_node(at);
                let n = at_mut(&mut self.body, &at);
                let has_lower = n
                    .children
                    .iter()
                    .any(|c| matches!(c.kind, Kind::Ho | Kind::Mok));
                if it.outer != has_lower {
                    return Err(format!(
                        "「각 호(목) 외의 부분」 표시가 {}습니다",
                        if it.outer {
                            "있는데 아래 호ㆍ목이 없"
                        } else {
                            "없는데 아래 호ㆍ목이 있"
                        }
                    ));
                }
                let (lo, hi) = part_range(&n.text, it.part)
                    .ok_or("본문ㆍ단서ㆍ전단ㆍ후단을 나눌 수 없습니다")?;
                let mut seg = n.text[lo..hi].to_string();
                for (a, b, many) in reps {
                    let k = seg.matches(a.as_str()).count();
                    if k == 0 {
                        return Err(format!("“{a}”가 그 자리 글에 없습니다"));
                    }
                    if k > 1 && !many {
                        return Err(format!(
                            "“{a}”가 그 자리 글에 {k}번 나오는데 「각각」이 없습니다"
                        ));
                    }
                    seg = if *many {
                        seg.replace(a.as_str(), b)
                    } else {
                        seg.replacen(a.as_str(), b, 1)
                    };
                }
                n.text = format!("{}{seg}{}", &n.text[..lo], &n.text[hi..]);
            }
        }
        Ok(())
    }

    fn fresh(&mut self, mut nodes: Vec<Node>) -> Vec<Node> {
        fn go(n: &mut Node, next: &mut NodeId) {
            n.id = *next;
            *next += 1;
            n.children.iter_mut().for_each(|c| go(c, next));
        }
        nodes.iter_mut().for_each(|n| go(n, &mut self.next_id));
        nodes
    }

    /// 인용 줄을 나무로. 항ㆍ호처럼 조 아래 것은 감싸서 읽고 꺼낸다.
    fn parse_quote(&mut self, lines: &[String]) -> Vec<Node> {
        let first = lines.first().map(String::as_str).unwrap_or("");
        let kind = line_kind(first);
        let wrap: Vec<&str> = match kind.as_ref().map(rank) {
            Some(5 | 6) => vec!["제9999조"],
            Some(7) => vec!["제9999조", "1. ㄱ"],
            Some(8) => vec!["제9999조", "1. ㄱ", "가. ㄱ"],
            Some(9) => vec!["제9999조", "1. ㄱ", "가. ㄱ", "1) ㄱ"],
            Some(10) => vec!["제9999조", "1. ㄱ", "가. ㄱ", "1) ㄱ", "가) ㄱ"],
            Some(11) => vec!["제9999조", "1. ㄱ", "가. ㄱ", "1) ㄱ", "가) ㄱ", "(1) ㄱ"],
            _ => vec![],
        };
        let mut next = 0;
        let all: Vec<&str> = wrap
            .iter()
            .copied()
            .chain(lines.iter().map(String::as_str))
            .collect();
        let mut nodes = parse_lines(all, &mut next);
        if let Some(k) = kind.filter(|_| !wrap.is_empty()) {
            // 감싼 줄을 따라 내려가 k가 처음 나오는 줄 목록.
            let mut list = nodes;
            loop {
                if list.iter().any(|n| n.kind == k) {
                    nodes = list;
                    break;
                }
                match list.into_iter().last() {
                    Some(n) => list = n.children,
                    None => {
                        nodes = Vec::new();
                        break;
                    }
                }
            }
        }
        self.fresh(nodes)
    }

    fn one_quote(&mut self) -> Result<Node, String> {
        let q = self.take_quote()?;
        let mut nodes = self.parse_quote(&q);
        if nodes.len() != 1 {
            return Err(format!(
                "인용 하나가 줄 {}개로 읽혔습니다: {}",
                nodes.len(),
                q.join(" / ")
            ));
        }
        Ok(nodes.remove(0))
    }

    fn full(&mut self, targets: &[Vec<C>]) -> Result<(), String> {
        for t in targets {
            let at = self.find(t, false)?;
            let mut q = self.one_quote()?;
            let n = at_mut(&mut self.body, &at);
            if q.kind != n.kind || q.number != n.number {
                return Err(format!(
                    "인용 머리 {}가 대상 {}와 다릅니다",
                    label(&q.kind, q.number.unwrap_or_default()),
                    label(&n.kind, n.number.unwrap_or_default())
                ));
            }
            q.id = n.id;
            *n = q;
        }
        Ok(())
    }

    fn delete(&mut self, targets: &[Vec<C>]) -> Result<(), String> {
        for t in targets {
            let at = self.find(t, true)?;
            let n = at_mut(&mut self.body, &at);
            if n.deleted {
                return Err(format!(
                    "{}은 이미 삭제된 자리입니다",
                    label(&n.kind, n.number.unwrap_or_default())
                ));
            }
            n.deleted = true;
            n.title = None;
            n.children.clear();
            n.text.clear();
        }
        Ok(())
    }

    /// 「제3조의2를 다음과 같이 신설」: 번호가 바로 앞인 조 뒤에.
    fn insert_jo(&mut self, targets: &[Vec<C>]) -> Result<(), String> {
        for t in targets {
            let want = t.last().ok_or("빈 위치")?;
            if self.find(t, false).is_ok() {
                return Err(format!(
                    "신설하는 {}이(가) 이미 있습니다",
                    label(&want.kind, want.num)
                ));
            }
            let q = self.one_quote()?;
            if q.kind != want.kind || q.number != Some(want.num) {
                return Err("인용 머리가 신설 번호와 다릅니다".into());
            }
            self.place_jo(q);
        }
        Ok(())
    }

    fn place_jo(&mut self, q: Node) {
        let mut jos = Vec::new();
        collect_jos(&self.body, &mut Vec::new(), &mut jos);
        let n = q.number.unwrap_or_default();
        let before = jos
            .iter()
            .filter(|(_, x)| *x < n)
            .max_by_key(|(_, x)| *x)
            .map(|(p, _)| p.clone());
        match before {
            Some(mut p) => {
                let i = p.pop().unwrap();
                list_mut(&mut self.body, &p).insert(i + 1, q);
            }
            None => match jos.first() {
                Some((p, _)) => {
                    let mut p = p.clone();
                    let i = p.pop().unwrap();
                    list_mut(&mut self.body, &p).insert(i, q);
                }
                None => self.body.push(q),
            },
        }
    }

    /// 「X에 제3항을 …」, 「X에 각 호를 …」, 「X에 단서를 …」.
    fn insert_under(&mut self, items: &[Item], r: &str) -> Result<(), String> {
        let parent = self.find(&items[0].path, false)?;
        if let Some(r2) = r.strip_prefix("각 호를 다음과 같이") {
            if !r2.is_empty() {
                return Err("「각 호를 다음과 같이」 뒤에 글이 남았습니다".into());
            }
            let at = self.text_node(parent);
            let mut hos = Vec::new();
            while self
                .quotes
                .front()
                .is_some_and(|q| q.first().and_then(|l| line_kind(l)) == Some(Kind::Ho))
            {
                hos.push(self.one_quote()?);
            }
            if hos.is_empty() {
                return Err("「각 호」 인용이 없습니다".into());
            }
            let n = at_mut(&mut self.body, &at);
            if n.children.iter().any(|c| c.kind == Kind::Ho) {
                return Err("이미 호가 있는데 「각 호를 신설」입니다".into());
            }
            n.children.extend(hos);
            return Ok(());
        }
        for w in ["단서를 다음과 같이", "후단을 다음과 같이"] {
            if r == w {
                let q = self.take_quote()?;
                let at = self.text_node(parent);
                let n = at_mut(&mut self.body, &at);
                if w.starts_with("단서") != q.join(" ").starts_with("다만,") {
                    return Err("단서ㆍ후단 인용 모양이 맞지 않습니다".into());
                }
                n.text = format!("{} {}", n.text, q.join(" "));
                return Ok(());
            }
        }
        let mut none = None;
        let (shorts, r) = loc_list(r, &mut none).ok_or("신설 위치를 읽지 못했습니다")?;
        let r = eul(r).ok_or("신설 위치 뒤 「을/를」을 읽지 못했습니다")?;
        let (many, r) = each(r);
        let news: Vec<Vec<C>> = shorts.iter().flat_map(expand).collect();
        if r != "다음과 같이" {
            return Err("「다음과 같이」를 읽지 못했습니다".into());
        }
        if many != (news.len() > 1) {
            return Err("「각각」이 대상 수와 맞지 않습니다".into());
        }
        let ppath = items[0].path.clone();
        for c in news.iter().map(|v| v.last().unwrap().clone()) {
            let q = self.one_quote()?;
            if q.kind != c.kind || q.number != Some(c.num) {
                return Err(format!(
                    "인용 머리가 신설 {}와 다릅니다",
                    label(&c.kind, c.num)
                ));
            }
            let mut at = parent.clone();
            let p = at_ref(&self.body, &at);
            if p.kind == Kind::Jo && rank(&c.kind) > rank(&Kind::Hang) {
                at = self.text_node(at);
            }
            let p = at_mut(&mut self.body, &at);
            if p.children
                .iter()
                .any(|x| x.kind == c.kind && x.number == Some(c.num))
            {
                return Err(format!(
                    "신설하는 {}이(가) 이미 있습니다",
                    label(&c.kind, c.num)
                ));
            }
            let i = p
                .children
                .iter()
                .rposition(|x| x.kind == c.kind && x.number.is_some_and(|n| n < c.num))
                .map(|i| i + 1)
                .unwrap_or_else(|| {
                    p.children
                        .iter()
                        .position(|x| x.kind == c.kind)
                        .unwrap_or(p.children.len())
                });
            p.children.insert(i, q);
            let mut np = ppath.clone();
            np.push(c);
            self.prev = Some(np);
        }
        Ok(())
    }

    /// 「제4조 및 제5조를 각각 제5조 및 제6조로」: 현행 번호로 찾아 한꺼번에 바꾸고 자리를 맞춘다.
    fn renumber(&mut self, targets: &[Vec<C>], r: &str) -> Result<(), String> {
        let r = r
            .strip_suffix("으로")
            .or_else(|| r.strip_suffix("로"))
            .ok_or("「로/으로」를 읽지 못했습니다")?;
        let mut none = None;
        let (tos, rest) = loc_list(r, &mut none).ok_or("새 번호를 읽지 못했습니다")?;
        if !rest.is_empty() {
            return Err("새 번호 뒤에 글이 남았습니다".into());
        }
        let tos: Vec<C> = tos
            .iter()
            .flat_map(expand)
            .map(|v| v.last().unwrap().clone())
            .collect();
        if tos.len() != targets.len() {
            return Err(format!(
                "옛 번호 {}개와 새 번호 {}개가 맞지 않습니다",
                targets.len(),
                tos.len()
            ));
        }
        let ats: Vec<Vec<usize>> = targets
            .iter()
            .map(|t| self.find(t, true))
            .collect::<Result<_, _>>()?;
        let mut moved_jo = false;
        for (at, to) in ats.iter().zip(&tos) {
            let n = at_mut(&mut self.body, at);
            if n.kind != to.kind {
                return Err("옛 번호와 새 번호의 단계가 다릅니다".into());
            }
            n.number = Some(to.num);
            moved_jo |= n.kind == Kind::Jo;
        }
        if let Some(last) = targets.last() {
            let mut p = last.clone();
            *p.last_mut().unwrap() = C {
                kind: tos.last().unwrap().kind.clone(),
                num: tos.last().unwrap().num,
                old: None,
            };
            self.prev = Some(p);
        }
        if moved_jo {
            self.order_jos();
        } else {
            for at in &ats {
                let kind = at_ref(&self.body, at).kind.clone();
                sort_kind(list_mut(&mut self.body, &at[..at.len() - 1]), &kind);
            }
        }
        Ok(())
    }

    /// 조 번호가 차례를 벗어나면 벗어난 조를 빼서 번호 자리에 다시 넣는다.
    fn order_jos(&mut self) {
        for _ in 0..1000 {
            let mut jos = Vec::new();
            collect_jos(&self.body, &mut Vec::new(), &mut jos);
            let Some(i) = (1..jos.len()).find(|&i| jos[i].1 <= jos[i - 1].1) else {
                return;
            };
            // 앞 조보다 작은 조와 그 앞 조 중, 이웃과 덜 맞는 쪽을 옮긴다.
            let fits = |k: usize| {
                (k == 0 || jos[k - 1].1 < jos[k].1)
                    && (k + 1 >= jos.len() || jos[k].1 < jos[k + 1].1)
            };
            let k = if i >= 2 && !fits(i - 1) && jos[i - 2].1 < jos[i].1 {
                i - 1
            } else {
                i
            };
            let mut p = jos[k].0.clone();
            let idx = p.pop().unwrap();
            let node = list_mut(&mut self.body, &p).remove(idx);
            self.place_jo(node);
        }
    }

    fn annex(&mut self, body: &str, verb: Verb) -> Result<(), String> {
        static ANNEX: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"^(별표(?: (\d+)(?:의(\d+))?)?|별지 (?:제(\d+)호(?:의(\d+))?)?서식)(?:을|를)(.*)$",
            )
            .unwrap()
        });
        let c = ANNEX
            .captures(body)
            .ok_or("별표ㆍ서식 구절을 읽지 못했습니다")?;
        let n = |i: usize| {
            c.get(i)
                .and_then(|m| m.as_str().parse::<u32>().ok())
                .unwrap_or(0)
        };
        let (kind, num) = if c[1].starts_with("별표") {
            (AnnexKind::Byeolpyo, Num::new(n(2), n(3)))
        } else {
            (AnnexKind::Seosik, Num::new(n(4), n(5)))
        };
        let rest = c[6].trim();
        let pos = self
            .annexes
            .iter()
            .position(|a| same_annex_kind(&a.kind, &kind) && a.num == num);
        match (verb, rest, pos) {
            (Verb::Ha, "별지와 같이", Some(i)) if !self.annexes[i].deleted => {
                self.annexes[i].said = true
            }
            (Verb::Sinseol, "별지와 같이", None) => self.annexes.push(AnnexState {
                kind,
                num,
                deleted: false,
                said: true,
            }),
            (Verb::Sakje, "", Some(i)) if !self.annexes[i].deleted => {
                self.annexes[i].deleted = true
            }
            _ => {
                return Err(format!(
                    "{}에 맞지 않는 구절입니다",
                    annex_label(&kind, num)
                ));
            }
        }
        Ok(())
    }

    fn compare_annexes(&mut self, p: &Project) {
        for a in &p.revised.annexes {
            let st = self
                .annexes
                .iter()
                .find(|s| same_annex_kind(&s.kind, &a.kind) && s.num == a.number);
            let old = p.current.annexes.iter().find(|x| x.id == a.id);
            let changed = old.is_some_and(|o| {
                !a.deleted && (o.title != a.title || o.file != a.file || o.text != a.text)
            });
            let name = annex_label(&a.kind, a.number);
            match st {
                None => self.bad(format!("{name}: 개정안에 있는데 개정문에 신설이 없습니다")),
                Some(s) if s.deleted != a.deleted => {
                    self.bad(format!("{name}: 삭제 여부가 개정안과 다릅니다"))
                }
                Some(s) if changed && !s.said => {
                    self.bad(format!("{name}: 내용이 바뀌었는데 개정문에 없습니다"))
                }
                Some(s) if s.said && !changed && old.is_some() => self.bad(format!(
                    "{name}: 바뀌지 않았는데 「별지와 같이 한다」가 있습니다"
                )),
                _ => {}
            }
        }
        for s in &self.annexes {
            if !p
                .revised
                .annexes
                .iter()
                .any(|a| same_annex_kind(&s.kind, &a.kind) && s.num == a.number)
            {
                let m = format!(
                    "{}: 적용 결과에는 있는데 개정안에 없습니다",
                    annex_label(&s.kind, s.num)
                );
                self.problems.push(m);
            }
        }
    }
}

/// 본문ㆍ단서ㆍ전단ㆍ후단의 글자 범위.
fn part_range(text: &str, part: Part) -> Option<(usize, usize)> {
    if part == Part::Whole {
        return Some((0, text.len()));
    }
    // 어절 시작 자리와 문장 번호
    let mut words = Vec::new();
    let mut start = 0;
    for w in text.split(' ') {
        words.push((start, w));
        start += w.len() + 1;
    }
    let mut starts = vec![(0usize, words.first()?.1)];
    for (i, (_, w)) in words.iter().enumerate() {
        if w.ends_with('.') && i + 1 < words.len() {
            starts.push((words[i + 1].0, words[i + 1].1));
        }
    }
    let cut = match part {
        Part::Main | Part::Proviso => starts.iter().skip(1).find(|(_, w)| *w == "다만,")?.0,
        _ => starts.get(1)?.0,
    };
    Some(match part {
        Part::Main | Part::Front => (0, cut - 1),
        _ => (cut, text.len()),
    })
}

fn at_ref<'a>(body: &'a [Node], at: &[usize]) -> &'a Node {
    let mut n = &body[at[0]];
    for &i in &at[1..] {
        n = &n.children[i];
    }
    n
}

fn at_mut<'a>(body: &'a mut [Node], at: &[usize]) -> &'a mut Node {
    let mut n = &mut body[at[0]];
    for &i in &at[1..] {
        n = &mut n.children[i];
    }
    n
}

fn list_mut<'a>(body: &'a mut Vec<Node>, parent: &[usize]) -> &'a mut Vec<Node> {
    if parent.is_empty() {
        body
    } else {
        &mut at_mut(body, parent).children
    }
}

fn collect_jos(nodes: &[Node], at: &mut Vec<usize>, out: &mut Vec<(Vec<usize>, Num)>) {
    for (i, n) in nodes.iter().enumerate() {
        at.push(i);
        if n.kind == Kind::Jo {
            out.push((at.clone(), n.number.unwrap_or_default()));
        } else {
            collect_jos(&n.children, at, out);
        }
        at.pop();
    }
}

/// 한 부모 안 같은 단계 줄을 번호 차례로(다른 줄 자리는 그대로).
fn sort_kind(list: &mut [Node], kind: &Kind) {
    let idx: Vec<usize> = (0..list.len()).filter(|&i| list[i].kind == *kind).collect();
    let mut picked: Vec<Node> = idx.iter().map(|&i| list[i].clone()).collect();
    picked.sort_by_key(|n| n.number);
    for (i, n) in idx.into_iter().zip(picked) {
        list[i] = n;
    }
}

// ───────────── 줄로 쓰기ㆍ견주기 ─────────────

fn head(n: &Node) -> String {
    label(&n.kind, n.number.unwrap_or_default())
}

fn join(a: &str, b: &str) -> String {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.to_string(),
        (_, true) => a.to_string(),
        _ => format!("{a} {b}"),
    }
}

pub(crate) fn render(nodes: &[Node]) -> Vec<String> {
    let mut out = Vec::new();
    nodes.iter().for_each(|n| line(n, &mut out));
    out
}

fn line(n: &Node, out: &mut Vec<String>) {
    let body = if n.deleted { "삭제" } else { n.text.as_str() };
    match &n.kind {
        Kind::Jo => {
            let mut h = head(n);
            if let Some(t) = &n.title {
                h.push_str(&format!("({t})"));
            }
            if n.deleted {
                out.push(join(&h, "삭제"));
                return;
            }
            let hangs = n.children.iter().filter(|c| c.kind == Kind::Hang).count();
            match n.children.split_first() {
                Some((f, rest)) if f.kind == Kind::Hang => {
                    let fb = if f.deleted { "삭제" } else { f.text.as_str() };
                    let t = if hangs == 1 {
                        fb.to_string()
                    } else {
                        join(&head(f), fb)
                    };
                    out.push(join(&h, &t));
                    if !f.deleted {
                        f.children.iter().for_each(|c| line(c, out));
                    }
                    rest.iter().for_each(|c| line(c, out));
                }
                _ => {
                    out.push(h);
                    n.children.iter().for_each(|c| line(c, out));
                }
            }
        }
        Kind::Pyeon | Kind::Jang | Kind::Jeol | Kind::Gwan => {
            out.push(join(&head(n), n.title.as_deref().unwrap_or(body)));
            n.children.iter().for_each(|c| line(c, out));
        }
        Kind::Image(src) => out.push(src.clone()),
        _ => {
            out.push(join(&head(n), body));
            if !n.deleted {
                n.children.iter().for_each(|c| line(c, out));
            }
        }
    }
}

/// 처음 갈리는 줄 앞뒤를 보인다.
fn diff_lines(got: &[String], want: &[String]) -> String {
    let i = got.iter().zip(want).take_while(|(a, b)| a == b).count();
    let show = |v: &[String]| {
        v.iter()
            .skip(i)
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(" / ")
    };
    format!(
        "적용 결과가 개정안과 {}번째 줄부터 다릅니다(줄 수 {} 대 {}).\n  적용: {}\n  개정안: {}",
        i + 1,
        got.len(),
        want.len(),
        show(got),
        show(want)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::web::read_page;
    use crate::textmode::{from_text, to_text};

    fn elder() -> Project {
        read_page(
            include_str!("../import/testdata/ordin_bonghwa_elder.html"),
            "1992585",
            "2248636",
            "1",
        )
        .unwrap()
        .project
    }

    fn edited(p: &Project, f: impl Fn(&str) -> String) -> Project {
        from_text(p, &f(&to_text(p))).project
    }

    #[test]
    fn untouched_passes() {
        assert_eq!(check(&elder()), Vec::<String>::new());
    }

    #[test]
    fn word_change_insert_delete_pass() {
        let p = elder();
        let t = to_text(&p);
        let first_jo = t
            .lines()
            .find(|l| l.starts_with("제2조"))
            .unwrap()
            .to_string();
        let q = edited(&p, |t| {
            t.replacen("군수", "군수등", 1).replace(
                &first_jo,
                &format!("{first_jo}\n제2조의2(시험) 시험 조를 넣는다."),
            )
        });
        assert_eq!(check(&q), Vec::<String>::new());
    }

    #[test]
    fn catches_wrong_amendment() {
        let p = elder();
        let q = edited(&p, |t| {
            t.replacen("사회복지시설 입소자", "복지시설 입소자", 1)
        });
        let mut a = generate(&q, &Settings::default());
        // 바꾸는 말을 일부러 틀리게
        for s in &mut a.sentences {
            for c in &mut s.clauses {
                c.text = c.text.replace("“사회복지시설”", "“노인시설”");
            }
        }
        assert!(!check_text(&q, &a).is_empty());
    }
}
