//! 조문 글 해석기. `docs/backend-design.md` 2.3.
//!
//! 줄 맨 앞 기호로 단계를 알아보고(원본 F-081 순서), 앞 줄들과의 관계로 나무를 만든다.

use std::sync::LazyLock;

use regex::Regex;

use crate::label::hangul_order;
use crate::model::{Addendum, Doc, Kind, Node, NodeId, Num};
use crate::rules::can_be_child;

static JE_UNIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^제\s?(\d+)\s?(편|장|절|관|조)(?:의\s?(\d+))?").unwrap());
// 기호 뒤 빈칸은 `mark_rest`가 본다(받은 원문에 「1.「도로교통법」」, 「가.고려청자」처럼 빈칸 없이 온다).
static HO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+)(?:의(\d+))?\.").unwrap());
static MOK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([가-힣])(?:의(\d+))?\.").unwrap());
static SUB1: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+)(?:(?:의|-)(\d+))?\)").unwrap());
static SUB2: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([가-힣])\)").unwrap());
static SUB3: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\((\d+)(?:(?:의|-)(\d+))?\)").unwrap());
static SUB4: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\(([가-힣])\)").unwrap());
static FREE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([ⅠⅡⅢⅣⅤⅥⅦⅧⅨⅩ]+|[A-Z]|[ⅰⅱⅲⅳⅴⅵⅶⅷⅸⅹ]+)[.)](?:\s|$)").unwrap());
static RANGE_DELETED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^제(\d+)조(?:의(\d+))?\s?부터\s?제(\d+)조(?:의(\d+))?\s?까지\s?삭제").unwrap()
});
static HISTORY_WORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"개정|신설|삭제|이동|종전|시행일|폐지|\d{4}\s?\.\s?\d{1,2}\s?\.\s?\d{1,2}").unwrap()
});
/// 옮겨 간 조 자리 표시(「[제23조의4로 이동 <2022.7.19.>]」). 옮겨 온 쪽(「제14조에서 이동」)은 아니다.
static MOVED_OUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"로\s*이동").unwrap());
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<[^<>]*>|\[[^\[\]]*\]|［[^［］]*］|〈[^〈〉]*〉|＜[^＜＞]*＞").unwrap()
});
static PAREN_HISTORY: LazyLock<Regex> = LazyLock::new(|| {
    // 「(개정 1999. 7. 15 2014.10.01)」, 「(일괄개정2021.12.29.)」, 날짜만 있는 「(2016.12.28)」, 「(2022.1.13.시행)」
    Regex::new(r"^\s*(?:(?:본조|본항|본호|본목|전문|일괄)?\s*(?:개정|신설|삭제|이동)[^()]*\d{2,4}\s?\.\s?\d{1,2}|\d{4}\s?\.\s?\d{1,2}[\d\s.,]*(?:시행|개정|신설|삭제)?$)").unwrap()
});

const TABLE_CHARS: &str = "┌┏│┃├┣└┗─━┼╋┬┳┴┻┐┓┘┛┤┫";

#[derive(Debug, PartialEq)]
enum Line {
    Unit {
        kind: Kind,
        num: Num,
        title: Option<String>,
        rest: String,
    },
    Plain(String),
    TableRow(String),
    Image(String),
}

/// 줄 끝 개정이력 꼬리(`<개정 2020. 1. 1.>`, `[본조신설 …]`, `［전문개정 …］`, `(개정 1999. 7. 15)`)를 떼어 낸다.
/// 꼬리 사이ㆍ뒤에 홀로 남은 「,」ㆍ「.」(받은 원문 `<신설 …> , <개정 …>`)도 같이 뗀다.
pub(crate) fn split_history(line: &str) -> (String, Vec<String>) {
    let mut s = line.trim_end().to_string();
    let mut tails = Vec::new();
    loop {
        let stripped = s.strip_suffix([',', '.']).map(str::trim_end);
        let Some((rest, tail)) = take_tail(&s).or_else(|| stripped.and_then(take_tail)) else {
            break;
        };
        tails.insert(0, tail);
        s = rest;
    }
    (s, tails)
}

/// 끝의 이력 괄호 하나: (앞 글, 괄호).
fn take_tail(s: &str) -> Option<(String, String)> {
    let (open, close) = match s.chars().last()? {
        '>' => ('<', '>'),
        ']' => ('[', ']'),
        '］' => ('［', '］'),
        '〉' => ('〈', '〉'),
        '＞' => ('＜', '＞'),
        ')' => ('(', ')'),
        _ => return None,
    };
    let start = s.rfind(open)?;
    let inner = &s[start + open.len_utf8()..s.len() - close.len_utf8()];
    // 괄호는 본문에도 흔하다: 「(개정 …」처럼 이력 말로 시작하고 날짜가 있을 때만 이력으로 본다.
    let history = if open == '(' {
        PAREN_HISTORY.is_match(inner)
    } else {
        HISTORY_WORD.is_match(inner)
    };
    history.then(|| (s[..start].trim_end().to_string(), s[start..].to_string()))
}

/// 몸글이 「삭제」 자리인가: 「삭제」, 「삭 제」, 「삭제 <2026.2.26.> 삭제」, 「< 삭 제 > 2017.12.26.」,
/// 또는 글 없이 이력만 있고 그 이력에 「삭제」가 있는 것(「<삭제 2021. 12. 20.>」, 「[본조삭제 …]」).
fn is_deleted_body(text: &str, history: &[String]) -> bool {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let bare = BRACKETS.replace_all(&compact, "");
    (!bare.is_empty() && bare.split("삭제").all(str::is_empty))
        || compact.starts_with("<삭제>")
        || (compact.is_empty() && history.iter().any(|h| h.contains("삭제")))
}

/// 정규식으로 잡은 「제N조의M」 번호. 못 잡은 자리는 0.
pub(crate) fn num(main: Option<regex::Match>, branch: Option<regex::Match>) -> Num {
    let p = |m: Option<regex::Match>| m.and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    Num::new(p(main), p(branch))
}

fn hangul_index(c: &str) -> Option<u32> {
    (1..=28).find(|&i| hangul_order(i) == c)
}

fn circled_index(c: char) -> Option<u32> {
    let u = c as u32;
    match u {
        0x2460..=0x2473 => Some(u - 0x2460 + 1),
        0x3251..=0x325F => Some(u - 0x3251 + 21),
        0x32B1..=0x32BF => Some(u - 0x32B1 + 36),
        _ => None,
    }
}

/// 괄호 짝을 맞춰 `(제목)`을 떼어 낸다. 앞이 `(`가 아니면 None.
fn take_paren(s: &str) -> Option<(String, &str)> {
    if !s.starts_with('(') {
        return None;
    }
    let mut depth = 0;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((s[1..i].to_string(), &s[i + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

/// 번호 기호 뒤 글. 기호 바로 뒤가 숫자ㆍ마침표면(「1.5배」, 「2019.10.」) 기호가 아니다.
fn mark_rest(t: &str, end: usize) -> Option<&str> {
    let r = &t[end..];
    match r.chars().next() {
        Some(c) if c.is_ascii_digit() || matches!(c, '.' | ',' | ')') => None,
        _ => Some(r),
    }
}

fn unit(kind: Kind, num: Num, rest: &str) -> Line {
    Line::Unit {
        kind,
        num,
        title: None,
        rest: rest.trim().to_string(),
    }
}

fn classify(line: &str) -> Line {
    let t = line.trim();
    if t.starts_with("<img") || t.starts_with("<IMG") {
        return Line::Image(t.to_string());
    }
    if t.chars().next().is_some_and(|c| TABLE_CHARS.contains(c)) {
        return Line::TableRow(line.trim_end().to_string());
    }
    if let Some(c) = JE_UNIT.captures(t) {
        let after = &t[c[0].len()..];
        // 「제3조에 따라」 같은 인용, 「제6조 각 호의」 같은 문장은 조 머리가 아니다.
        let quoted = c[2] == *"조" && after.trim_start().starts_with("각 ");
        if (after.is_empty() || after.starts_with([' ', '(', '['])) && !quoted {
            let n = num(c.get(1), c.get(3));
            let kind = match &c[2] {
                "편" => Kind::Pyeon,
                "장" => Kind::Jang,
                "절" => Kind::Jeol,
                "관" => Kind::Gwan,
                _ => Kind::Jo,
            };
            let after = after.trim_start();
            if kind == Kind::Jo {
                return match take_paren(after) {
                    Some((title, rest)) => Line::Unit {
                        kind,
                        num: n,
                        title: Some(title),
                        rest: rest.trim().to_string(),
                    },
                    None => unit(kind, n, after),
                };
            }
            // 편·장·절·관: 뒤 글이 제목
            let deleted = after == "삭제";
            let title = (!after.is_empty() && !deleted).then(|| after.to_string());
            return Line::Unit {
                kind,
                num: n,
                title,
                rest: if deleted {
                    "삭제".into()
                } else {
                    String::new()
                },
            };
        }
    }
    if let Some(n) = t.chars().next().and_then(circled_index) {
        let first = t.chars().next().unwrap();
        return unit(Kind::Hang, Num::new(n, 0), &t[first.len_utf8()..]);
    }
    if let Some(c) = HO.captures(t)
        && let Some(rest) = mark_rest(t, c[0].len())
    {
        return unit(Kind::Ho, num(c.get(1), c.get(2)), rest);
    }
    if let Some(c) = MOK.captures(t)
        && let Some(i) = hangul_index(&c[1])
        && let Some(rest) = mark_rest(t, c[0].len())
    {
        return unit(
            Kind::Mok,
            Num::new(
                i,
                c.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0),
            ),
            rest,
        );
    }
    if let Some(c) = SUB1.captures(t)
        && let Some(rest) = mark_rest(t, c[0].len())
    {
        return unit(Kind::Sub1, num(c.get(1), c.get(2)), rest);
    }
    if let Some(c) = SUB2.captures(t)
        && let Some(i) = hangul_index(&c[1])
        && let Some(rest) = mark_rest(t, c[0].len())
    {
        return unit(Kind::Sub2, Num::new(i, 0), rest);
    }
    if let Some(c) = SUB3.captures(t)
        && let Some(rest) = mark_rest(t, c[0].len())
    {
        return unit(Kind::Sub3, num(c.get(1), c.get(2)), rest);
    }
    if let Some(c) = SUB4.captures(t)
        && let Some(i) = hangul_index(&c[1])
        && let Some(rest) = mark_rest(t, c[0].len())
    {
        return unit(Kind::Sub4, Num::new(i, 0), rest);
    }
    if let Some(c) = FREE.captures(t) {
        let sym = c[0].trim_end().to_string();
        return Line::Unit {
            kind: Kind::Free(sym.clone()),
            num: Num::default(),
            title: None,
            rest: t[sym.len()..].trim().into(),
        };
    }
    Line::Plain(t.to_string())
}

/// 줄 맨 앞 기호로 본 단계. 기호가 없으면 None. 한글 파일에 스타일을 붙일 때 쓴다.
pub fn line_kind(line: &str) -> Option<Kind> {
    match classify(line) {
        Line::Unit { kind, .. } => Some(kind),
        _ => None,
    }
}

/// 「제3조부터 제5조까지」의 조 번호들.
// ponytail: 가지번호가 섞인 범위는 양 끝만 만든다. 실제 응답에서 보이면 사이를 채운다.
fn range_nums(from: Num, to: Num) -> Vec<Num> {
    if from.branch == 0
        && to.branch == 0
        && from.main <= to.main
        && to.main - from.main <= Num::MAX_SPAN
    {
        (from.main..=to.main).map(|m| Num::new(m, 0)).collect()
    } else {
        vec![from, to]
    }
}

/// 줄 맨 앞에 적은 번호들: (단계, 번호, 번호 뒤 글). 「제3조부터 제5조까지 삭제」는 조 셋.
/// 기호 없는 줄ㆍ표ㆍ그림ㆍ비정형 기호는 빈 목록.
pub(crate) fn typed_units(line: &str) -> Vec<(Kind, Num, String)> {
    let (text, _) = split_history(line);
    if let Some(c) = RANGE_DELETED.captures(text.trim()) {
        return range_nums(num(c.get(1), c.get(2)), num(c.get(3), c.get(4)))
            .into_iter()
            .map(|n| (Kind::Jo, n, "삭제".to_string()))
            .collect();
    }
    match classify(&text) {
        Line::Unit {
            kind, num, rest, ..
        } if kind.is_numbered() => vec![(kind, num, rest)],
        _ => vec![],
    }
}

/// 나무를 쌓는 동안 쓰는 평평한 저장소.
struct Builder<'a> {
    nodes: Vec<Node>,
    parent: Vec<Option<usize>>,
    /// 열려 있는 조상 줄(맨 뒤가 가장 가까운 것).
    stack: Vec<usize>,
    last_table: Option<usize>,
    next_id: &'a mut NodeId,
}

impl Builder<'_> {
    fn add(&mut self, kind: Kind, parent: Option<usize>) -> usize {
        let id = *self.next_id;
        *self.next_id += 1;
        self.nodes.push(Node::new(id, kind));
        self.parent.push(parent);
        self.nodes.len() - 1
    }

    fn top(&self) -> Option<usize> {
        self.stack.last().copied()
    }

    /// `kind`의 부모가 될 수 있는 가장 가까운 열린 줄까지 닫는다. 맞는 부모가 없으면 false.
    fn close_until_parent_of(&mut self, kind: &Kind) -> bool {
        // 맞는 부모가 없으면 열린 줄을 그대로 둔다(떠도는 줄 하나 때문에 뒤 줄이 모두 조 밖으로 나가지 않게).
        let keep = self
            .stack
            .iter()
            .rposition(|&t| can_be_child(kind, Some(&self.nodes[t].kind)));
        match keep {
            Some(k) => {
                self.stack.truncate(k + 1);
                true
            }
            None if can_be_child(kind, None) => {
                self.stack.clear();
                true
            }
            None => false,
        }
    }

    fn has_children(&self, i: usize) -> bool {
        self.parent.contains(&Some(i))
    }

    fn hidden_hang(&mut self, jo: usize, text: &str, history: Vec<String>) -> usize {
        let h = self.add(Kind::Hang, Some(jo));
        self.nodes[h].number = Some(Num::new(1, 0));
        self.set_body(h, text, history);
        self.stack.push(h);
        h
    }

    fn set_body(&mut self, i: usize, text: &str, history: Vec<String>) {
        if is_deleted_body(text, &history) {
            self.nodes[i].deleted = true;
        } else {
            self.nodes[i].text = text.to_string();
        }
        self.nodes[i].history.extend(history);
    }

    fn nearest_jo(&self) -> Option<usize> {
        self.stack
            .iter()
            .rev()
            .copied()
            .find(|&i| self.nodes[i].kind == Kind::Jo)
    }

    fn line(&mut self, raw: &str) {
        if raw.trim().is_empty() {
            return;
        }
        let table = classify(raw);
        if let Line::TableRow(row) = &table {
            return self.table_row(row);
        }
        self.last_table = None;
        let (text, history) = split_history(raw);
        if text.trim().is_empty() {
            // 줄 전체가 이력(`[본조신설 …]`)이면 바로 위 빈 칸(「3.」, 「제8조」)에, 없으면 가장 가까운 조에 붙인다.
            // 빈 칸에 붙은 이력에 「삭제」가 있으면 삭제 자리다(「제8조」 다음 줄 「[본조삭제 2023. 11. 6.]」).
            let empty = |b: &Self, i: usize| {
                b.nodes[i].kind.is_numbered()
                    && !b.nodes[i].deleted
                    && b.nodes[i].text.is_empty()
                    && !b.has_children(i)
            };
            let target = self
                .top()
                .filter(|&t| empty(self, t))
                .or(self.nearest_jo())
                .or(self.top());
            if let Some(i) = target {
                if empty(self, i) && history.iter().any(|h| h.contains("삭제")) {
                    self.nodes[i].deleted = true;
                }
                self.nodes[i].history.extend(history);
            }
            return;
        }
        if let Some(c) = RANGE_DELETED.captures(text.trim()) {
            return self.range_deleted(num(c.get(1), c.get(2)), num(c.get(3), c.get(4)), history);
        }
        match classify(&text) {
            Line::Unit {
                kind,
                num,
                title,
                rest,
            } => self.unit(kind, num, title, &rest, history),
            Line::Image(src) => {
                let i = self.add(Kind::Image(src), self.top());
                self.nodes[i].history.extend(history);
            }
            Line::Plain(t) => self.plain(&t, history),
            Line::TableRow(_) => unreachable!("위에서 처리"),
        }
    }

    fn unit(
        &mut self,
        kind: Kind,
        num: Num,
        title: Option<String>,
        rest: &str,
        history: Vec<String>,
    ) {
        if title.is_none() && rest.is_empty() && !history.is_empty() {
            // 「제8조의3 [제23조의4로 이동 <2022.7.19.>]」: 옮겨 간 조 자리는 빈 번호다.
            if kind == Kind::Jo && history.iter().any(|h| MOVED_OUT.is_match(h)) {
                return;
            }
            // 「21. [본조 제목 개정 2022.12.30.]」: 제목은 조에만 있으니 조의 이력이 번호를 달고 온 것이다.
            // 「3. <본조 신설 …>」 다음 줄 「<삭제 …>」 같은 삭제 자리와 갈라 「제목」이 있을 때만.
            if kind != Kind::Jo
                && history
                    .iter()
                    .all(|h| h.contains("본조") && h.contains("제목"))
                && let Some(jo) = self.nearest_jo()
            {
                self.nodes[jo].history.extend(history);
                return;
            }
        }
        if kind == Kind::Ho && self.top().is_some_and(|t| self.nodes[t].kind == Kind::Jo) {
            // 각 호 외의 부분이 없는 조: 보이지 않는 빈 ①을 끼운다.
            let jo = self.top().unwrap();
            if !self.has_children(jo) {
                let h = self.hidden_hang(jo, "", Vec::new());
                // 삭제 조 아래 삭제 호(「제60조 삭제」 아래 「1. 삭제」): 끼운 ①도 삭제 자리.
                self.nodes[h].deleted = self.nodes[jo].deleted;
            }
        }
        if !self.close_until_parent_of(&kind) {
            // 맞는 부모가 없으면(떠도는 ① 등) 기호째 글로 둔다.
            let lab = crate::label::label(&kind, num);
            return self.plain(
                &[lab.as_str(), rest]
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(" "),
                history,
            );
        }
        let i = self.add(kind.clone(), self.top());
        self.nodes[i].number = kind.is_numbered().then_some(num);
        self.nodes[i].title = title;
        self.stack.push(i);
        if kind == Kind::Jo {
            self.nodes[i].history.extend(history);
            if self.deleted_head(i, rest) {
                return;
            }
            // 받은 원문에 조 머리가 겹쳐 온다: 「제3조(전문위원) 제3조(전문위원)」.
            let head = format!(
                "{}{}",
                crate::label::label(&kind, num),
                self.nodes[i]
                    .title
                    .as_ref()
                    .map(|t| format!("({t})"))
                    .unwrap_or_default()
            );
            // 받은 원문에 머리 뒤 글이 「ㆍ」 하나뿐인 조도 있다(광명시 외국인주민 조례 제11조).
            let stray = rest.chars().all(|c| matches!(c, 'ㆍ' | '·' | '.' | ','));
            let rest = if rest == head || stray { "" } else { rest };
            if is_deleted_body(rest, &self.nodes[i].history) {
                self.nodes[i].deleted = true;
            } else if !rest.is_empty() {
                // 「제1조(목적) 이 법은 …」, 「제2조(정의) ① …」
                match classify(rest) {
                    Line::Unit {
                        kind: Kind::Hang,
                        num,
                        rest,
                        ..
                    } => self.unit(Kind::Hang, num, None, &rest, Vec::new()),
                    _ => {
                        self.hidden_hang(i, rest, Vec::new());
                    }
                }
            }
        } else {
            self.set_body(i, rest, history);
        }
    }

    /// 「제20조 <삭제 2021.12.14.> ① <삭제 2021.12.14.>」: 머리 바로 뒤가 삭제 이력이면 조째 삭제 자리고,
    /// 남은 「①」도 삭제 자리다(줄 끝 이력은 ①의 것). 그런 모양이면 true.
    fn deleted_head(&mut self, jo: usize, rest: &str) -> bool {
        let Some(m) = BRACKETS
            .find(rest)
            .filter(|m| m.start() == 0 && m.as_str().contains("삭제"))
        else {
            return false;
        };
        let after = rest[m.end()..].trim();
        let hang = match classify(after) {
            Line::Unit {
                kind: Kind::Hang,
                num,
                rest,
                ..
            } if rest.is_empty() => Some(num),
            _ if after.is_empty() => None,
            _ => return false,
        };
        self.nodes[jo].deleted = true;
        let tail = std::mem::replace(&mut self.nodes[jo].history, vec![m.as_str().to_string()]);
        match hang {
            Some(num) => {
                let h = self.add(Kind::Hang, Some(jo));
                self.nodes[h].number = Some(num);
                self.nodes[h].deleted = true;
                self.nodes[h].history = tail;
                self.stack.push(h);
            }
            None => self.nodes[jo].history.extend(tail),
        }
        true
    }

    fn plain(&mut self, text: &str, history: Vec<String>) {
        match self.top() {
            // 「제15조」 다음 줄에 「삭제」만 온 모양
            Some(t)
                if self.nodes[t].kind == Kind::Jo
                    && !self.has_children(t)
                    && is_deleted_body(text, &history) =>
            {
                self.nodes[t].deleted = true;
                self.nodes[t].history.extend(history);
            }
            Some(t) if self.nodes[t].kind == Kind::Jo && !self.has_children(t) => {
                self.hidden_hang(t, text, history);
            }
            top => {
                let i = self.add(Kind::Text, top);
                self.nodes[i].text = text.to_string();
                self.nodes[i].history.extend(history);
            }
        }
    }

    fn table_row(&mut self, row: &str) {
        if let Some(t) = self.last_table {
            let text = &mut self.nodes[t].text;
            text.push('\n');
            text.push_str(row);
            return;
        }
        let t = self.add(Kind::Table, self.top());
        self.nodes[t].text = row.to_string();
        self.last_table = Some(t);
    }

    fn range_deleted(&mut self, from: Num, to: Num, history: Vec<String>) {
        for n in range_nums(from, to) {
            self.unit(Kind::Jo, n, None, "삭제", history.clone());
        }
    }

    fn finish(self) -> Vec<Node> {
        let Builder { nodes, parent, .. } = self;
        let mut kids: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
        let mut roots = Vec::new();
        for (i, p) in parent.iter().enumerate() {
            match p {
                Some(p) => kids[*p].push(i),
                None => roots.push(i),
            }
        }
        let mut slots: Vec<Option<Node>> = nodes.into_iter().map(Some).collect();
        fn build(i: usize, slots: &mut [Option<Node>], kids: &[Vec<usize>]) -> Node {
            let mut n = slots[i].take().expect("한 번만 꺼낸다");
            n.children = kids[i].iter().map(|&k| build(k, slots, kids)).collect();
            n
        }
        roots
            .into_iter()
            .map(|r| build(r, &mut slots, &kids))
            .collect()
    }
}

/// 줄 목록을 나무로. `next_id`부터 ID를 발급하고 다음 값으로 올려 둔다.
pub fn parse_lines<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    next_id: &mut NodeId,
) -> Vec<Node> {
    let mut b = Builder {
        nodes: Vec::new(),
        parent: Vec::new(),
        stack: Vec::new(),
        last_table: None,
        next_id,
    };
    for l in lines {
        for part in l.split(['\n', '\r']) {
            b.line(part);
        }
    }
    b.finish()
}

/// 지난 부칙 머리 줄: 「부칙」, 「부  칙(2013.12.26. 조례 제1966호)」, 「부칙 <제12345호, 2020. 1. 1.>」, 「부 칙 [1995-1-5]」,
/// 「부 칙 〈2020ㆍ5ㆍ1 규칙 제1406호 전부개정〉」.
static ADDENDUM_HEAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:부\s*칙|附\s*則)\s*(?:[(<\[〈＜].*)?$").unwrap());
/// 제목 아래 제정ㆍ개정 연혁 줄: 「(    제정) 2013.12.26 조례 제1966호」, 「(2013.12.26. 제정)」.
static ENACTMENT_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\([^)]*(?:제정|개정|폐지)[^)]*\)").unwrap());

/// 지난 부칙 머리 줄인가(「부칙」, 「부  칙(…)」).
pub(crate) fn is_addendum_head(line: &str) -> bool {
    ADDENDUM_HEAD.is_match(line.trim())
}

/// 제목 아래 제정ㆍ개정 연혁 줄인가.
pub(crate) fn is_enactment_line(line: &str) -> bool {
    ENACTMENT_LINE.is_match(line.trim())
}

/// 표 줄인가(맨 앞이 괘선).
pub(crate) fn is_table_row(line: &str) -> bool {
    matches!(classify(line), Line::TableRow(_))
}

/// 조 머리ㆍ항ㆍ호 같은 기호도, 표ㆍ그림도 아닌 그냥 글 줄인가.
pub(crate) fn is_plain(line: &str) -> bool {
    matches!(classify(line), Line::Plain(_))
}

/// 조례 전문 글(자치법규정보시스템 「저장 → 텍스트」 모양): 첫 줄 제목, 연혁 줄, 본문, 지난 부칙들.
/// 연혁 줄은 버리고, 부칙 머리부터는 본문이 아니라 지난 부칙으로 나눈다.
pub fn read_text_file(src: &str, next_id: &mut NodeId) -> Doc {
    let lines: Vec<&str> = src.lines().filter(|l| !l.trim().is_empty()).collect();
    let (title, rest) = match lines.split_first() {
        Some((first, rest))
            if matches!(classify(first), Line::Plain(_))
                && !ENACTMENT_LINE.is_match(first.trim()) =>
        {
            (first.trim().to_string(), rest)
        }
        _ => (String::new(), lines.as_slice()),
    };
    let skip = rest
        .iter()
        .take_while(|l| ENACTMENT_LINE.is_match(l.trim()))
        .count();
    let rest = &rest[skip..];
    let start = rest
        .iter()
        .position(|l| ADDENDUM_HEAD.is_match(l.trim()))
        .unwrap_or(rest.len());
    let body = parse_lines(rest[..start].iter().copied(), next_id);
    let mut chunks: Vec<(&str, Vec<&str>)> = Vec::new();
    for l in &rest[start..] {
        match chunks.last_mut() {
            Some((_, body)) if !ADDENDUM_HEAD.is_match(l.trim()) => body.push(l),
            _ => chunks.push((l, Vec::new())),
        }
    }
    let addenda = chunks
        .into_iter()
        .map(|(head, lines)| {
            let id = *next_id;
            *next_id += 1;
            Addendum {
                id,
                header: super::xml::addendum_header(head),
                body: parse_lines(lines, next_id),
            }
        })
        .collect();
    Doc {
        title,
        body,
        addenda,
        annexes: Vec::new(),
    }
}

#[cfg(test)]
mod tests;
