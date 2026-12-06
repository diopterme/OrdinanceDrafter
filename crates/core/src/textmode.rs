//! 글 모드: 개정안 본문을 글 한 판으로 꺼내고, 고친 글을 다시 칸으로 나눠 원래 칸에 맞춘다.
//!
//! 개정문ㆍ대비표는 칸 ID로 현행과 짝을 짓는다. 글을 새로 읽으면 ID가 모두 새것이라 전부 고친 것처럼 보인다.
//! 그래서 번호가 아니라 내용으로 원래 칸을 찾아 ID를 돌려준다. 옮긴 조도 내용으로 찾으니,
//! 옮겼다가 제자리로 돌려놓으면 바뀐 것이 없다.

use std::collections::{HashMap, HashSet};

use crate::import::text::{
    is_addendum_head, is_enactment_line, is_plain, is_table_row, parse_lines,
};
use crate::label::label;
use crate::model::*;
use crate::numbering::revised_numbers;

/// 내용이 이만큼 닮으면 같은 칸으로 본다(글자 두 개씩 묶은 조각의 겹침, 0~1).
const SAME_ENOUGH: f64 = 0.5;
/// 제목이 같으면 더 쳐 준다.
const SAME_TITLE_BONUS: f64 = 0.15;

// ───────────── 꺼내기 ─────────────

/// 개정안 본문을 글로. 번호는 지금 계산한 개정안 번호, 항이 하나인 조는 항 번호 없이 조 머리 줄에 붙인다.
pub fn to_text(p: &Project) -> String {
    let nums = revised_numbers(&p.current, &p.revised, p.meta.work_kind);
    let mut out = Vec::new();
    for n in &p.revised.body {
        write(n, &nums, &mut out);
    }
    out.join("\n")
}

/// 번호 글자. 번호가 매겨지지 않은 자리(전부개정의 삭제 자리)는 None.
fn head(n: &Node, nums: &HashMap<NodeId, Num>) -> Option<String> {
    match &n.kind {
        Kind::Free(sym) => Some(sym.clone()),
        k if k.is_numbered() => nums.get(&n.id).map(|v| label(k, *v)),
        _ => Some(String::new()),
    }
}

fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

fn write(n: &Node, nums: &HashMap<NodeId, Num>, out: &mut Vec<String>) {
    let Some(lab) = head(n, nums) else { return };
    if n.deleted {
        // 제목을 단 삭제 조(「제12조(사용허가) 삭제」)는 제목째 꺼내야 다시 읽어도 같다.
        let title = n
            .title
            .as_ref()
            .filter(|_| n.kind == Kind::Jo)
            .map(|t| format!("{lab}({t})"));
        out.push(join(&[title.as_deref().unwrap_or(&lab), "삭제"]));
        // 삭제된 장 아래 삭제 조(「제3장 삭제」 아래 「제7조 삭제」 …), 삭제 호 아래 삭제 목도 그대로 꺼낸다.
        n.children.iter().for_each(|c| write(c, nums, out));
        return;
    }
    match &n.kind {
        Kind::Jo => {
            let name = match &n.title {
                Some(t) => format!("{lab}({t})"),
                None => lab,
            };
            let hangs = n.children.iter().filter(|c| c.kind == Kind::Hang).count();
            match n.children.split_first() {
                // 「제1조(목적) 이 조례는 …」, 「제2조(정의) ① …」
                Some((first, rest)) if first.kind == Kind::Hang && !first.deleted => {
                    let hl = if hangs == 1 {
                        String::new()
                    } else {
                        head(first, nums).unwrap_or_default()
                    };
                    out.push(join(&[&name, &hl, &first.text]));
                    first.children.iter().for_each(|c| write(c, nums, out));
                    rest.iter().for_each(|c| write(c, nums, out));
                }
                _ => {
                    out.push(name);
                    n.children.iter().for_each(|c| write(c, nums, out));
                }
            }
        }
        Kind::Pyeon | Kind::Jang | Kind::Jeol | Kind::Gwan => {
            out.push(join(&[&lab, n.title.as_deref().unwrap_or(&n.text)]));
            n.children.iter().for_each(|c| write(c, nums, out));
        }
        Kind::Image(src) => out.push(src.clone()),
        _ => {
            out.push(join(&[&lab, &n.text]));
            n.children.iter().for_each(|c| write(c, nums, out));
        }
    }
}

// ───────────── 모양 맞추기 ─────────────

/// 가운뎃점으로 쓰이는 글자들. 현행이 한 가지만 쓰면 모두 그것으로, 아무것도 안 쓰면 법령 가운뎃점(ㆍ)으로.
/// [원본 F-233 AutoCorrection.txt. 코드 잘못으로 보이는 한자ㆍ이(Yi) 글자는 뺐다]
const DOTS: [char; 14] = [
    '·', 'ㆍ', '∙', '‧', '・', '⦁', '∘', '⋅', '•', '․', '･', '⁃', 'ˑ', '\u{0387}',
];
const LAW_DOT: char = 'ㆍ';

/// 비슷하게 생긴 글자 → 법령에 쓰는 글자. [원본 F-233] 가운데 뜻이 바뀔 수 있는 것
/// (『』→「」, 〔〕→[], ′″ 같은 단위 기호, 결합 부호)은 뺐다.
const LOOK_ALIKE: [(char, &str); 7] = [
    ('「', "⌜⎾｢⌌⌈"),
    ('」', "⌟⏌｣⌏⌋"),
    ('[', "【〖〘〚［"),
    (']', "】〗〙〛］"),
    ('“', "‶‟"),
    ('‘', "‛‵"),
    (',', "‚"),
];

/// 다른 모양 원문자(⓵ ❶ ➀ ➊, ⓫) → ①~⑮.
fn plain_circled(c: char) -> Option<char> {
    let u = c as u32;
    let base = match u {
        0x24F5..=0x24FE => 0x24F5,
        0x2776..=0x277F => 0x2776,
        0x2780..=0x2789 => 0x2780,
        0x278A..=0x2793 => 0x278A,
        0x24EB..=0x24EF => return char::from_u32(0x246A + u - 0x24EB),
        _ => return None,
    };
    char::from_u32(0x2460 + u - base)
}

fn count(s: &str, c: char) -> usize {
    s.chars().filter(|&x| x == c).count()
}

/// 현행 글에서 읽은 글자 모양.
struct Shape {
    dot: Option<char>,
    q2: QuoteWay,
    q1: QuoteWay,
    /// 현행 글이 전각 괄호ㆍ숫자를 쓴다(「주차요금（「주차장법」…）」).
    wide: bool,
    /// 현행 글에 있는 글자는 비슷한 글자라도 그대로 둔다.
    seen: std::collections::HashSet<char>,
}

impl Shape {
    fn of(reference: &Doc) -> Self {
        let mut sample = String::new();
        walk(&reference.body, &mut |n, _| {
            sample.push_str(n.title.as_deref().unwrap_or(""));
            sample.push_str(&n.text);
        });
        let used: Vec<char> = DOTS
            .iter()
            .copied()
            .filter(|&d| count(&sample, d) > 0)
            .collect();
        let dot = match used.as_slice() {
            [] => Some(LAW_DOT),
            [one] => Some(*one),
            _ => None,
        };
        // 현행에 없는 쪽만 있는 쪽으로 바꾼다.
        let curly2 = count(&sample, '"') == 0 && count(&sample, '“') + count(&sample, '”') > 0;
        let straight2 = count(&sample, '“') + count(&sample, '”') == 0 && count(&sample, '"') > 0;
        let curly1 = count(&sample, '\'') == 0 && count(&sample, '‘') + count(&sample, '’') > 0;
        let straight1 = count(&sample, '‘') + count(&sample, '’') == 0 && count(&sample, '\'') > 0;
        let wide = sample
            .chars()
            .any(|c| matches!(c, '（' | '）' | '０'..='９'));
        Shape {
            dot,
            q2: (curly2, straight2),
            q1: (curly1, straight1),
            wide,
            seen: sample.chars().collect(),
        }
    }

    /// 글자 하나. 빈칸 모양은 모두 보통 빈칸으로.
    fn char(&self, c: char) -> char {
        match c {
            '\t' | '\u{3000}' | '\u{00A0}' | '\u{2002}'..='\u{200A}' => ' ',
            '（' if !self.wide => '(',
            '）' if !self.wide => ')',
            '０'..='９' if !self.wide => {
                char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap_or(c)
            }
            c if DOTS.contains(&c) => self.dot.unwrap_or(c),
            c if self.seen.contains(&c) => c,
            c => plain_circled(c)
                .or_else(|| {
                    LOOK_ALIKE
                        .iter()
                        .find(|(_, v)| v.contains(c))
                        .map(|(s, _)| *s)
                })
                .unwrap_or(c),
        }
    }
}

/// 다른 한글 파일에서 붙여 넣은 글의 모양을 현행 글에 맞춘다:
/// 탭ㆍ전각 빈칸ㆍ겹 빈칸, 전각 괄호ㆍ숫자, 비슷한 글자, 그리고 현행 글에 아예 없는 가운뎃점ㆍ따옴표 모양.
/// 현행 글이 두 모양을 섞어 쓰면 그 모양은 건드리지 않는다(칸마다 원래 글과 견주어 `same_shape`로 맞춘다).
pub fn normalize(text: &str, reference: &Doc) -> String {
    let shape = Shape::of(reference);
    text.replace("\r\n", "\n")
        .split(['\n', '\r'])
        .map(|l| line_shape(l, &shape))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 칸에 친 글의 비슷한 글자만 고친다(빈칸 수ㆍ따옴표 여닫이는 치는 중이라 그대로).
pub fn tidy_chars(text: &str, reference: &Doc) -> String {
    let shape = Shape::of(reference);
    text.chars().map(|c| shape.char(c)).collect()
}

/// 받아 온 현행 글의 가운뎃점을 법령용 점(ㆍ)으로, 곧은 따옴표(")를 둥근 따옴표(“ ”)로(기존 법령안편집기와 같음).
/// 받은 글에 두 점이 섞여 있으면 고친 글과 견줄 때 점만 바뀐 곳이 개정문에 끼어든다.
/// 곧은 따옴표 수가 홀수인 글은 여닫이를 알 수 없어 그대로 둔다.
pub fn law_marks(doc: &Doc) -> Doc {
    const MIDDLE_DOTS: [char; 7] = ['·', '∙', '‧', '・', '･', '⋅', '\u{0387}'];
    fn fix(s: &str) -> String {
        let s: String = s
            .chars()
            .map(|c| if MIDDLE_DOTS.contains(&c) { LAW_DOT } else { c })
            .collect();
        if count(&s, '"').is_multiple_of(2) {
            quotes(&s, '"', '“', '”', (true, false))
        } else {
            s
        }
    }
    fn go(nodes: &mut [Node]) {
        for n in nodes {
            n.text = fix(&n.text);
            n.title = n.title.as_deref().map(fix);
            go(&mut n.children);
        }
    }
    let mut out = doc.clone();
    go(&mut out.body);
    out
}

/// 따옴표: (굽게 바꿀까, 곧게 바꿀까).
type QuoteWay = (bool, bool);

fn line_shape(line: &str, shape: &Shape) -> String {
    if is_table_row(line) {
        // 표는 빈칸이 칸 맞춤이라 그대로 둔다.
        return line.trim_end().to_string();
    }
    let mapped: String = line
        .chars()
        .filter(|c| !matches!(c, '\u{200B}' | '\u{FEFF}'))
        .map(|c| shape.char(c))
        .collect();
    let squashed = mapped.split_whitespace().collect::<Vec<_>>().join(" ");
    quotes(
        &quotes(&squashed, '"', '“', '”', shape.q2),
        '\'',
        '‘',
        '’',
        shape.q1,
    )
}

/// 곧은 따옴표와 굽은 따옴표를 현행 쪽으로. 곧은 것을 굽게 할 때는 여는 것ㆍ닫는 것을 번갈아.
fn quotes(s: &str, straight: char, open: char, close: char, (curly, plain): QuoteWay) -> String {
    if plain {
        return s
            .chars()
            .map(|c| if c == open || c == close { straight } else { c })
            .collect();
    }
    if !curly {
        return s.to_string();
    }
    let mut opening = true;
    s.chars()
        .map(|c| {
            if c != straight {
                return c;
            }
            let out = if opening { open } else { close };
            opening = !opening;
            out
        })
        .collect()
}

// ───────────── 다시 읽기 ─────────────

pub struct Applied {
    pub project: Project,
    /// 사용자에게 알릴 것(뺀 줄 등).
    pub notes: Vec<String>,
    /// 적은 번호가 겹치거나 빠진 곳. 고치기 전 글에 이미 있던 것은 뺀다.
    pub numbers: Vec<String>,
}

/// 제목 줄로 볼 것: 그냥 글 줄인데 조례 이름과 닮았거나 「…조례(안)」ㆍ「…규칙(안)」으로 끝난다.
fn is_title_line(line: &str, title: &str) -> bool {
    let t = line.trim();
    is_plain(t)
        && (similarity(t, title) >= SAME_ENOUGH
            || ["조례", "규칙", "조례안", "규칙안"]
                .iter()
                .any(|e| t.ends_with(e)))
}

/// 고친 글을 칸으로 나누고 원래 칸에 맞춘다. 글에서 빠진 현행 칸은 「삭제」 자리로 남긴다.
pub fn from_text(p: &Project, text: &str) -> Applied {
    let clean = normalize(text, &p.current);
    let mut lines: Vec<&str> = clean.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut notes = Vec::new();
    if lines
        .first()
        .is_some_and(|l| is_title_line(l, &p.revised.title))
    {
        notes.push(format!(
            "맨 앞 줄 「{}」은 조례 이름으로 보고 본문에 넣지 않았습니다.",
            lines[0].trim()
        ));
        lines.remove(0);
    }
    while lines.first().is_some_and(|l| is_enactment_line(l)) {
        lines.remove(0);
    }
    if let Some(i) = lines.iter().position(|l| is_addendum_head(l)) {
        lines.truncate(i);
        notes.push(
            "「부칙」부터 아래 글은 넣지 않았습니다. 부칙은 「부칙」 자리에서 고칩니다.".into(),
        );
    }
    let numbers = crate::check::numbers::new_problems(to_text(p).lines(), lines.iter().copied());
    let mut next = p.next_id;
    let parsed = parse_lines(lines, &mut next);
    let mut typed_parsed = HashMap::new();
    walk(&parsed, &mut |n, _| {
        if let Some(num) = n.number {
            typed_parsed.insert(n.id, num);
        }
    });
    let mut out = p.clone();
    let (body, pairs) = reconcile(&p.revised.body, &p.current.body, parsed);
    out.revised.body = body;
    // 적은 번호는 맞춘 칸의 원래 ID로 옮겨 둔다.
    let typed: HashMap<NodeId, Num> = typed_parsed
        .into_iter()
        .map(|(id, num)| (pairs.get(&id).copied().unwrap_or(id), num))
        .collect();
    out.next_id = next;
    push_back_where_typed(&mut out, &typed);
    let out = renumber_moved_where_typed(out, &typed);
    Applied {
        project: out,
        notes,
        numbers,
    }
}

/// 옮긴 조ㆍ호에 적은 번호가 「뒤 번호 밀기」를 켜거나 꺼야 나오면 그렇게 한다.
/// 두 호를 맞바꾸고 1, 2로 다시 적으면 맞바꿈, 번호를 그대로 들고 옮기면 옮기기(가지번호).
fn renumber_moved_where_typed(mut p: Project, typed: &HashMap<NodeId, Num>) -> Project {
    let moved = crate::status::statuses(&p.current, &p.revised);
    let mut ids = Vec::new();
    walk(&p.revised.body, &mut |n, _| {
        if matches!(n.kind, Kind::Jo | Kind::Ho)
            && matches!(
                moved.get(&n.id),
                Some(crate::status::Change::Kept { moved: true, .. })
            )
        {
            ids.push((n.id, n.shift_after));
        }
    });
    for (id, on) in ids {
        let Some(t) = typed.get(&id) else { continue };
        if revised_numbers(&p.current, &p.revised, p.meta.work_kind).get(&id) == Some(t) {
            continue;
        }
        if let Some(q) = crate::ops::set_shift_after(&p, id, !on)
            && revised_numbers(&q.current, &q.revised, q.meta.work_kind).get(&id) == Some(t)
        {
            p = q;
        }
    }
    p
}

/// 글에 새 조ㆍ호를 「제3조」처럼 가지번호 없이 적었는데 계산이 「제2조의2」로 나오면, 뒤 번호를 민 것으로 본다.
/// 하나를 밀면 뒤의 새 칸 번호도 바뀌니 더 바뀌지 않을 때까지.
fn push_back_where_typed(p: &mut Project, typed: &HashMap<NodeId, Num>) {
    fn set(nodes: &mut [Node], ids: &HashSet<NodeId>) {
        for n in nodes {
            if ids.contains(&n.id) {
                n.shift_after = true;
            }
            set(&mut n.children, ids);
        }
    }
    let cur = present(&p.current.body);
    for _ in 0..typed.len().min(50) {
        let nums = revised_numbers(&p.current, &p.revised, p.meta.work_kind);
        let mut ids = HashSet::new();
        walk(&p.revised.body, &mut |n, _| {
            let fresh =
                !cur.contains(&n.id) && matches!(n.kind, Kind::Jo | Kind::Ho) && !n.shift_after;
            if fresh
                && typed.get(&n.id).is_some_and(|t| t.branch == 0)
                && nums.get(&n.id).is_some_and(|c| c.branch > 0)
            {
                ids.insert(n.id);
            }
        });
        if ids.is_empty() {
            break;
        }
        // 앞에서부터 하나씩: 앞 칸을 밀면 뒤 칸 번호가 맞아질 수 있다.
        let first = walk_first(&p.revised.body, &ids);
        set(&mut p.revised.body, &HashSet::from([first]));
    }
}

fn walk_first(nodes: &[Node], ids: &HashSet<NodeId>) -> NodeId {
    let mut first = None;
    walk(nodes, &mut |n, _| {
        if first.is_none() && ids.contains(&n.id) {
            first = Some(n.id);
        }
    });
    first.expect("비지 않은 묶음")
}

/// 띄어쓰기를 뺀 내용 열쇠: 제목, 글, 삭제 여부, 딸린 줄 전부.
fn key(n: &Node) -> String {
    let mut s = String::new();
    fn go(n: &Node, s: &mut String) {
        s.push_str(n.title.as_deref().unwrap_or(""));
        s.push('|');
        if n.deleted {
            s.push_str("삭제");
        }
        s.extend(n.text.chars().filter(|c| !c.is_whitespace()));
        s.push('\n');
        n.children.iter().for_each(|c| go(c, s));
    }
    go(n, &mut s);
    s
}

/// 글자 두 개씩 묶은 조각이 겹치는 정도(다이스 계수).
fn similarity(a: &str, b: &str) -> f64 {
    let grams = |s: &str| {
        let cs: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
        let mut m: HashMap<(char, char), usize> = HashMap::new();
        for w in cs.windows(2) {
            *m.entry((w[0], w[1])).or_default() += 1;
        }
        (m, cs.len().saturating_sub(1))
    };
    let (ga, na) = grams(a);
    let (gb, nb) = grams(b);
    if na + nb == 0 {
        return if a == b { 1.0 } else { 0.0 };
    }
    let both: usize = ga
        .iter()
        .map(|(g, &k)| k.min(gb.get(g).copied().unwrap_or(0)))
        .sum();
    2.0 * both as f64 / (na + nb) as f64
}

/// 새 칸 ID → 원래 칸 ID.
struct Pairs {
    map: HashMap<NodeId, NodeId>,
    used: HashSet<NodeId>,
}

impl Pairs {
    fn link(&mut self, new: NodeId, old: NodeId) {
        self.map.insert(new, old);
        self.used.insert(old);
    }

    fn free_new(&self, n: &Node) -> bool {
        !self.map.contains_key(&n.id)
    }

    fn free_old(&self, n: &Node) -> bool {
        !self.used.contains(&n.id)
    }

    /// 한 줄 목록끼리 짝짓기: ① 내용이 똑같은 것 ② 충분히 닮은 것(옮긴 것도) ③ 짝지은 것 사이에 남은 것끼리 차례로.
    fn pair(&mut self, old: &[&Node], new: &[&Node]) {
        let mut exact: HashMap<(Kind, String), Vec<usize>> = HashMap::new();
        for (j, o) in old.iter().enumerate().rev() {
            if self.free_old(o) {
                exact.entry((o.kind.clone(), key(o))).or_default().push(j);
            }
        }
        for n in new {
            if !self.free_new(n) {
                continue;
            }
            if let Some(j) = exact.get_mut(&(n.kind.clone(), key(n))).and_then(Vec::pop) {
                self.link(n.id, old[j].id);
            }
        }

        let mut cands = Vec::new();
        for (i, n) in new.iter().enumerate().filter(|(_, n)| self.free_new(n)) {
            let kn = key(n);
            for (j, o) in old
                .iter()
                .enumerate()
                .filter(|(_, o)| self.free_old(o) && o.kind == n.kind)
            {
                let bonus = if n.title.is_some() && n.title == o.title {
                    SAME_TITLE_BONUS
                } else {
                    0.0
                };
                let s = similarity(&kn, &key(o)) + bonus;
                if s >= SAME_ENOUGH {
                    cands.push((s, i.abs_diff(j), i, j));
                }
            }
        }
        cands.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        for (_, _, i, j) in cands {
            if self.free_new(new[i]) && self.free_old(old[j]) {
                self.link(new[i].id, old[j].id);
            }
        }

        self.fill_gaps(old, new);
    }

    /// 제자리 짝(순서를 지키는 가장 긴 것) 사이에 남은 새 칸과 원래 칸을 같은 단계끼리 차례로 잇는다.
    /// 자리는 그대로이고 글을 많이 고친 칸이 「삭제 + 신설」이 아니라 「고침」이 되게.
    fn fill_gaps(&mut self, old: &[&Node], new: &[&Node]) {
        let old_index: HashMap<NodeId, usize> =
            old.iter().enumerate().map(|(j, o)| (o.id, j)).collect();
        let matched: Vec<(usize, usize)> = new
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                self.map
                    .get(&n.id)
                    .and_then(|o| old_index.get(o))
                    .map(|&j| (i, j))
            })
            .collect();
        let seq: Vec<usize> = matched.iter().map(|&(_, j)| j).collect();
        let mut anchors: Vec<(usize, usize)> = matched
            .iter()
            .zip(crate::status::in_lis(&seq))
            .filter(|(_, keep)| *keep)
            .map(|(&m, _)| m)
            .collect();
        anchors.push((new.len(), old.len()));
        let (mut ni, mut oj) = (0, 0);
        for (an, ao) in anchors {
            let olds: Vec<usize> = (oj..ao).filter(|&j| self.free_old(old[j])).collect();
            let mut k = 0;
            for n in &new[ni..an] {
                if !self.free_new(n) {
                    continue;
                }
                if let Some(off) = olds[k..].iter().position(|&j| old[j].kind == n.kind) {
                    let j = olds[k + off];
                    self.link(n.id, old[j].id);
                    k += off + 1;
                }
            }
            ni = an + 1;
            oj = ao + 1;
        }
    }
}

fn collect(nodes: &[Node], want: impl Fn(&Kind) -> bool) -> Vec<&Node> {
    let mut out = Vec::new();
    walk(nodes, &mut |n, _| {
        if want(&n.kind) {
            out.push(n);
        }
    });
    out
}

fn index(nodes: &[Node]) -> HashMap<NodeId, &Node> {
    let mut m = HashMap::new();
    walk(nodes, &mut |n, _| {
        m.insert(n.id, n);
    });
    m
}

/// 제자리 짝짓기 대상인 딸린 줄(조ㆍ편ㆍ장ㆍ절ㆍ관은 본문 전체에서 따로 짝짓는다).
fn kids(n: &Node) -> Vec<&Node> {
    n.children
        .iter()
        .filter(|c| c.kind != Kind::Jo && !c.kind.is_place())
        .collect()
}

/// 원래 개정안(`old`)과 새로 읽은 글(`new`)의 칸을 맞춰, 맞은 칸에 원래 ID를 돌려준 새 본문.
/// 맞춘 칸들과 (글 ID → 원래 ID) 짝.
fn reconcile(
    old: &[Node],
    current: &[Node],
    new: Vec<Node>,
) -> (Vec<Node>, HashMap<NodeId, NodeId>) {
    let mut pairs = Pairs {
        map: HashMap::new(),
        used: HashSet::new(),
    };
    // 조는 장이 바뀌어도 찾도록 본문 전체에서, 편ㆍ장ㆍ절ㆍ관도 단계마다 전체에서.
    pairs.pair(
        &collect(old, |k| *k == Kind::Jo),
        &collect(&new, |k| *k == Kind::Jo),
    );
    for kind in [Kind::Pyeon, Kind::Jang, Kind::Jeol, Kind::Gwan] {
        pairs.pair(
            &collect(old, |k| *k == kind),
            &collect(&new, |k| *k == kind),
        );
    }
    // 나머지(항ㆍ호ㆍ목ㆍ글 …)는 짝지은 부모 안에서. 짝이 생기면 그 아래로 내려간다.
    let olds = index(old);
    let news = index(&new);
    let not_fixed = |k: &Kind| *k != Kind::Jo && !k.is_place();
    let mut todo: Vec<(Vec<&Node>, Vec<&Node>)> = vec![(
        old.iter().filter(|n| not_fixed(&n.kind)).collect(),
        new.iter().filter(|n| not_fixed(&n.kind)).collect(),
    )];
    let mut seen = HashSet::new();
    loop {
        for (new_id, old_id) in pairs.map.clone() {
            if seen.insert(new_id) {
                todo.push((kids(olds[&old_id]), kids(news[&new_id])));
            }
        }
        let Some((o, n)) = todo.pop() else { break };
        pairs.pair(&o, &n);
    }

    let mut body = relabel(new, &pairs.map, &olds);
    keep_deleted(old, current, &mut body);
    (body, pairs.map)
}

/// 맞은 칸에 원래 ID와 원래 값(현행 번호ㆍ뒤 번호 밀기ㆍ연혁)을 돌려준다. 새 칸은 번호를 비운다(번호는 계산한다).
fn relabel(
    nodes: Vec<Node>,
    map: &HashMap<NodeId, NodeId>,
    olds: &HashMap<NodeId, &Node>,
) -> Vec<Node> {
    nodes
        .into_iter()
        .map(|mut n| {
            match map.get(&n.id).and_then(|o| olds.get(o)) {
                Some(o) => {
                    // 모양만 다르면(따옴표ㆍ가운뎃점ㆍ빈칸) 원래 글을 그대로 둔다.
                    if same_shape(&n.text, &o.text) {
                        n.text = o.text.clone();
                    }
                    if same_shape(
                        n.title.as_deref().unwrap_or(""),
                        o.title.as_deref().unwrap_or(""),
                    ) {
                        n.title = o.title.clone();
                    }
                    n.id = o.id;
                    n.number = o.number;
                    n.shift_after = o.shift_after;
                    if n.history.is_empty() {
                        n.history = o.history.clone();
                    }
                }
                None => n.number = None,
            }
            n.children = relabel(std::mem::take(&mut n.children), map, olds);
            n
        })
        .collect()
}

/// 따옴표ㆍ가운뎃점 모양과 빈칸 수만 다른가.
fn same_shape(a: &str, b: &str) -> bool {
    let canon = |s: &str| -> String {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .map(|c| match c {
                '“' | '”' => '"',
                '‘' | '’' => '\'',
                c if DOTS.contains(&c) => '·',
                c => c,
            })
            .collect()
    };
    canon(a) == canon(b)
}

fn present(nodes: &[Node]) -> HashSet<NodeId> {
    index(nodes).into_keys().collect()
}

/// 현행에 있던 칸이 글에서 빠졌으면 원래 자리에 「삭제」로 남긴다(지우기 단추와 같다).
fn keep_deleted(old: &[Node], current: &[Node], body: &mut Vec<Node>) {
    let cur = present(current);
    fn go(siblings: &[Node], parent: Option<NodeId>, cur: &HashSet<NodeId>, body: &mut Vec<Node>) {
        for (i, o) in siblings.iter().enumerate() {
            let here = present(body);
            if here.contains(&o.id) {
                go(&o.children, Some(o.id), cur, body);
                continue;
            }
            if !cur.contains(&o.id) {
                continue; // 이번에 새로 넣었던 칸: 글에서 빠졌으면 그냥 없어진다.
            }
            let Some(list) = list_of(body, parent) else {
                continue;
            };
            // 앞 형제 중 새 본문의 같은 부모 아래 남은 가장 가까운 것 바로 뒤.
            let at = siblings[..i]
                .iter()
                .rev()
                .find_map(|s| list.iter().position(|n| n.id == s.id))
                .map_or(0, |k| k + 1);
            let mut gone = o.clone();
            gone.deleted = true;
            gone.text.clear();
            gone.title = None;
            gone.children.clear();
            list.insert(at, gone);
        }
    }
    go(old, None, &cur, body);
}

fn list_of(body: &mut Vec<Node>, parent: Option<NodeId>) -> Option<&mut Vec<Node>> {
    let Some(pid) = parent else { return Some(body) };
    fn find_mut(nodes: &mut [Node], id: NodeId) -> Option<&mut Node> {
        for n in nodes {
            if n.id == id {
                return Some(n);
            }
            if let Some(f) = find_mut(&mut n.children, id) {
                return Some(f);
            }
        }
        None
    }
    find_mut(body, pid)
        .filter(|n| !n.deleted)
        .map(|n| &mut n.children)
}
