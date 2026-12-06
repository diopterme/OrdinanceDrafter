//! 위치 표현. `docs/amendment-rules.md` 9절.

use crate::model::{Kind, Num};

/// 위치 한 칸: 「제3조」, 「제1항」, 「가목」.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comp {
    pub kind: Kind,
    pub num: Num,
    /// 번호가 바뀐 노드를 다시 가리킬 때 붙는 「(종전의 제3항)」.
    pub old: Option<Num>,
}

impl Comp {
    pub fn new(kind: Kind, num: Num) -> Self {
        Self {
            kind,
            num,
            old: None,
        }
    }
}

fn branch(n: Num) -> String {
    if n.branch > 0 {
        format!("의{}", n.branch)
    } else {
        String::new()
    }
}

fn bare(kind: &Kind, n: Num) -> String {
    use crate::label::hangul_order;
    let b = branch(n);
    match kind {
        Kind::Pyeon => format!("제{}편{b}", n.main),
        Kind::Jang => format!("제{}장{b}", n.main),
        Kind::Jeol => format!("제{}절{b}", n.main),
        Kind::Gwan => format!("제{}관{b}", n.main),
        Kind::Jo => format!("제{}조{b}", n.main),
        Kind::Hang => format!("제{}항", n.main),
        Kind::Ho => format!("제{}호{b}", n.main),
        Kind::Mok => format!("{}목", hangul_order(n.main)),
        _ => crate::label::label(kind, n)
            .trim_end_matches('.')
            .to_string(),
    }
}

pub fn comp_str(c: &Comp) -> String {
    match c.old {
        Some(o) => format!("{}(종전의 {})", bare(&c.kind, c.num), bare(&c.kind, o)),
        None => bare(&c.kind, c.num),
    }
}

/// 「같은 조」의 「조」.
fn unit_word(kind: &Kind) -> &'static str {
    match kind {
        Kind::Jo => "조",
        Kind::Hang => "항",
        Kind::Ho => "호",
        Kind::Mok => "목",
        _ => "",
    }
}

pub fn path_str(cs: &[Comp]) -> String {
    cs.iter().map(comp_str).collect()
}

/// 목록 한 항목: 위치와 뒤에 붙는 말(「 본문」, 「 각 호 외의 부분」).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loc {
    pub comps: Vec<Comp>,
    pub suffix: String,
}

impl Loc {
    pub fn plain(comps: Vec<Comp>) -> Self {
        Self {
            comps,
            suffix: String::new(),
        }
    }
}

fn common(a: &[Comp], b: &[Comp]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// 앞 위치를 기준으로 줄여 쓴다. 같은 부모의 같은 단계면 끝 칸만(`bare_sibling`일 때), 아니면 「같은 조 …」.
/// 앞 위치는 같은 구절의 앞 항목이거나, 구절 첫 항목이면 앞 구절의 마지막 위치다.
fn relative(prev: Option<&Loc>, cur: &Loc, bare_sibling: bool) -> String {
    let full = || format!("{}{}", path_str(&cur.comps), cur.suffix);
    let rest = |k: usize| format!("{}{}", path_str(&cur.comps[k..]), cur.suffix);
    let Some(prev) = prev else { return full() };
    let k = common(&prev.comps, &cur.comps);
    let siblings = prev.comps.len() == cur.comps.len() && k + 1 == cur.comps.len();
    if bare_sibling && siblings && prev.suffix.is_empty() && cur.suffix.is_empty() {
        return rest(k);
    }
    if k >= 1 {
        let r = rest(k);
        let r = r.trim_start();
        let unit = unit_word(&cur.comps[k - 1].kind);
        return if r.is_empty() {
            format!("같은 {unit}")
        } else {
            format!("같은 {unit} {r}")
        };
    }
    full()
}

/// 이어진 번호인가(가지번호는 끊는다).
fn consecutive(a: &Loc, b: &Loc) -> bool {
    let (Some(x), Some(y)) = (a.comps.last(), b.comps.last()) else {
        return false;
    };
    a.comps.len() == b.comps.len()
        && common(&a.comps, &b.comps) + 1 == a.comps.len()
        && a.suffix.is_empty()
        && b.suffix.is_empty()
        && x.kind == y.kind
        && x.old.is_none()
        && y.old.is_none()
        && x.num.branch == 0
        && y.num.branch == 0
        && y.num.main == x.num.main + 1
}

/// 「A, B 및 C」.
pub fn join_and(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} 및 {last}", init.join(", ")),
    }
}

/// 위치 목록 글. `range_min`개 이상 이어지면 「A부터 B까지」.
/// 앞 구절(`before`)과 같은 단계여도 첫머리는 「같은 조 제3항」으로 쓴다[기준 p.749].
pub fn list(locs: &[Loc], range_min: usize, before: Option<&Loc>) -> String {
    list_with(locs, range_min, before, false)
}

/// 번호 변경 구절이 이어질 때: 앞 구절과 같은 단계면 「제3항부터 …」처럼 바로 잇는다[기준 p.756].
pub fn list_chained(locs: &[Loc], range_min: usize, before: Option<&Loc>) -> String {
    list_with(locs, range_min, before, true)
}

fn list_with(locs: &[Loc], range_min: usize, before: Option<&Loc>, chained: bool) -> String {
    let mut tokens = Vec::new();
    let mut prev: Option<&Loc> = before;
    let mut i = 0;
    while i < locs.len() {
        let mut j = i;
        while j + 1 < locs.len() && consecutive(&locs[j], &locs[j + 1]) {
            j += 1;
        }
        let run = j - i + 1;
        let take = if run >= range_min { 1 } else { run };
        for loc in &locs[i..i + take] {
            let from_before = tokens.is_empty() && before.is_some();
            tokens.push(relative(prev, loc, chained || !from_before));
            prev = Some(loc);
        }
        if run >= range_min {
            let last = &locs[j];
            let t = tokens.pop().unwrap();
            tokens.push(format!(
                "{t}부터 {}까지",
                comp_str(last.comps.last().unwrap())
            ));
            prev = Some(last);
        }
        i = j + 1;
    }
    join_and(&tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jo(n: u32) -> Comp {
        Comp::new(Kind::Jo, Num::new(n, 0))
    }
    fn hang(n: u32) -> Comp {
        Comp::new(Kind::Hang, Num::new(n, 0))
    }
    fn ho(n: u32) -> Comp {
        Comp::new(Kind::Ho, Num::new(n, 0))
    }
    fn l(cs: Vec<Comp>) -> Loc {
        Loc::plain(cs)
    }

    #[test]
    fn same_level_and_same_jo() {
        assert_eq!(
            list(&[l(vec![jo(2), hang(1)]), l(vec![jo(2), hang(2)])], 3, None),
            "제2조제1항 및 제2항"
        );
        assert_eq!(
            list(
                &[l(vec![jo(2), hang(1)]), l(vec![jo(2), hang(2), ho(1)])],
                3,
                None
            ),
            "제2조제1항 및 같은 조 제2항제1호"
        );
        let mixed = vec![
            Loc {
                comps: vec![jo(5), hang(1)],
                suffix: " 본문".into(),
            },
            l(vec![jo(5), hang(2)]),
        ];
        assert_eq!(list(&mixed, 3, None), "제5조제1항 본문 및 같은 조 제2항");
    }

    #[test]
    fn ranges_break_on_branch() {
        let locs = vec![
            l(vec![jo(2)]),
            l(vec![jo(3)]),
            l(vec![jo(4)]),
            l(vec![jo(5)]),
            l(vec![Comp::new(Kind::Jo, Num::new(5, 2))]),
            l(vec![jo(6)]),
        ];
        assert_eq!(
            list(&locs, 3, None),
            "제2조부터 제5조까지, 제5조의2 및 제6조"
        );
        assert_eq!(
            list(&[l(vec![jo(2)]), l(vec![jo(3)])], 3, None),
            "제2조 및 제3조"
        );
        let hs = vec![
            l(vec![jo(9), hang(3)]),
            l(vec![jo(9), hang(4)]),
            l(vec![jo(9), hang(5)]),
        ];
        assert_eq!(list(&hs, 3, None), "제9조제3항부터 제5항까지");
    }

    #[test]
    fn relative_to_previous_clause() {
        let before = l(vec![jo(3)]);
        assert_eq!(
            list(&[l(vec![jo(3), hang(2)])], 3, Some(&before)),
            "같은 조 제2항"
        );
        let before = l(vec![jo(3), hang(6)]);
        assert_eq!(list(&[l(vec![jo(3)])], 3, Some(&before)), "같은 조");
        // [기준 p.749] 앞 구절과 같은 단계여도 구절 첫머리는 「같은 조」를 쓴다.
        assert_eq!(
            list(&[l(vec![jo(3), hang(3)])], 3, Some(&before)),
            "같은 조 제3항"
        );
        // [기준 p.756] 번호 변경이 이어질 때만 「제3항부터 …」처럼 바로 잇는다.
        assert_eq!(
            list_chained(&[l(vec![jo(3), hang(3)])], 3, Some(&before)),
            "제3항"
        );
        assert_eq!(list(&[l(vec![jo(4)])], 3, Some(&before)), "제4조");
    }

    #[test]
    fn old_number_shown() {
        let c = Comp {
            kind: Kind::Hang,
            num: Num::new(4, 0),
            old: Some(Num::new(3, 0)),
        };
        assert_eq!(comp_str(&c), "제4항(종전의 제3항)");
        assert_eq!(bare(&Kind::Mok, Num::new(2, 0)), "나목");
        assert_eq!(bare(&Kind::Sub1, Num::new(1, 0)), "1)");
    }
}
