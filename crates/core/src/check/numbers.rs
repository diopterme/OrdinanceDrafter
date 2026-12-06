//! 번호 검사: 글로 고친 본문에 적은 번호가 겹치거나 빠지거나 거꾸로 간 곳.
//! 칸 편집은 앱이 번호를 매기니, 글을 칸으로 되돌릴 때만 쓴다.

use crate::amend::locate::{Comp, comp_str};
use crate::import::text::typed_units;
use crate::model::{Kind, Num};
use std::collections::HashSet;

/// 번호 단계 차례. 조는 장ㆍ절이 바뀌어도 이어 매기고, 나머지는 윗단계가 바뀌면 1부터.
const CHAIN: [Kind; 12] = [
    Kind::Pyeon,
    Kind::Jang,
    Kind::Jeol,
    Kind::Gwan,
    Kind::Jo,
    Kind::Hang,
    Kind::Ho,
    Kind::Mok,
    Kind::Sub1,
    Kind::Sub2,
    Kind::Sub3,
    Kind::Sub4,
];
const JO: usize = 4;
const HANG: usize = 5;

fn name(kind: &Kind, n: Num) -> String {
    comp_str(&Comp::new(kind.clone(), n))
}

struct Scan {
    last: [Option<Num>; 12],
    /// 조 머리 줄에 ① 없이 글을 바로 적었다(그 글이 첫 항).
    bare_first_hang: bool,
    out: Vec<String>,
    /// 지금 글에 적힌 자리(「제6조제2항」).
    seen: HashSet<String>,
    /// 고치기 전 글에 있던 자리. 지금 빠졌으면 지운 것이라 알리지 않는다.
    known: HashSet<String>,
}

impl Scan {
    /// 이 단계 앞에 붙일 자리(「제6조제2항」). 조와 그 위 단계는 앞에 붙이지 않는다.
    fn place(&self, r: usize) -> String {
        if r <= JO {
            return String::new();
        }
        (JO..r)
            .filter(|&i| !(i == HANG && self.bare_first_hang))
            .filter_map(|i| self.last[i].map(|n| name(&CHAIN[i], n)))
            .collect()
    }

    /// 빠진 번호들(`from`부터 `to`까지, 같은 본번호면 가지번호로)을 이어진 덩어리마다 하나씩 알린다.
    fn missing(&mut self, r: usize, from: Num, to: Num) {
        let k = &CHAIN[r];
        let at = self.place(r);
        let nums: Vec<Num> = if from.main == to.main {
            if to.branch - from.branch > Num::MAX_SPAN {
                return self.out.push(format!(
                    "번호가 빠졌습니다: {at}{}부터 {}까지",
                    name(k, from),
                    name(k, to)
                ));
            }
            (from.branch..=to.branch)
                .map(|b| Num::new(from.main, b))
                .collect()
        } else {
            if to.main - from.main > Num::MAX_SPAN {
                return self.out.push(format!(
                    "번호가 빠졌습니다: {at}{}부터 {}까지",
                    name(k, from),
                    name(k, to)
                ));
            }
            (from.main..=to.main).map(|m| Num::new(m, 0)).collect()
        };
        let mut runs: Vec<Vec<Num>> = vec![vec![]];
        for n in nums {
            if self.known.contains(&format!("{at}{}", name(k, n))) {
                runs.push(vec![]);
            } else {
                runs.last_mut().expect("하나는 있다").push(n);
            }
        }
        for run in runs.into_iter().filter(|r| !r.is_empty()) {
            let (a, b) = (run[0], run[run.len() - 1]);
            self.out.push(if a == b {
                format!("번호가 빠졌습니다: {at}{}", name(k, a))
            } else {
                format!(
                    "번호가 빠졌습니다: {at}{}부터 {}까지",
                    name(k, a),
                    name(k, b)
                )
            });
        }
    }

    fn unit(&mut self, kind: &Kind, got: Num, rest: &str) {
        let Some(r) = CHAIN.iter().position(|k| k == kind) else {
            return;
        };
        if r == HANG && std::mem::take(&mut self.bare_first_hang) {
            let jo = self.last[JO]
                .map(|n| name(&Kind::Jo, n))
                .unwrap_or_default();
            self.out.push(format!("첫 항에 ①이 없습니다: {jo}"));
        }
        let prev = self.last[r].unwrap_or_default();
        let next_branch = if prev.branch == 0 { 2 } else { prev.branch + 1 };
        let k = &CHAIN[r];
        if got == prev {
            self.out.push(format!(
                "번호가 겹칩니다: {}{}",
                self.place(r),
                name(k, got)
            ));
        } else if got < prev {
            self.out.push(format!(
                "번호 차례가 맞지 않습니다: {}{} 다음에 {}",
                self.place(r),
                name(k, prev),
                name(k, got)
            ));
        } else if got.main == prev.main && got.branch > next_branch {
            self.missing(
                r,
                Num::new(got.main, next_branch),
                Num::new(got.main, got.branch - 1),
            );
        } else if got.main > prev.main {
            let last_missing = if got.branch > 0 {
                got.main
            } else {
                got.main - 1
            };
            if last_missing > prev.main {
                self.missing(r, Num::new(prev.main + 1, 0), Num::new(last_missing, 0));
            }
        }
        self.seen
            .insert(format!("{}{}", self.place(r), name(k, got)));
        self.last[r] = Some(got);
        for i in r + 1..CHAIN.len() {
            if i != JO {
                self.last[i] = None;
            }
        }
        if r == JO {
            self.bare_first_hang = false;
            match typed_units(rest).first() {
                Some((Kind::Hang, n, _)) => self.last[HANG] = Some(*n),
                // 「제3조 삭제」 아래 「① 삭제」는 삭제 자리 그대로다.
                _ if !rest.trim().is_empty() && !rest.trim().starts_with("삭제") => {
                    self.last[HANG] = Some(Num::new(1, 0));
                    self.bare_first_hang = true;
                }
                _ => {}
            }
        }
    }
}

fn run<'a>(lines: impl IntoIterator<Item = &'a str>, known: HashSet<String>) -> Scan {
    let mut s = Scan {
        last: [None; 12],
        bare_first_hang: false,
        out: Vec::new(),
        seen: HashSet::new(),
        known,
    };
    for l in lines {
        for (kind, num, rest) in typed_units(l) {
            s.unit(&kind, num, &rest);
        }
    }
    s
}

/// 적은 번호의 문제들.
pub fn scan<'a>(lines: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    run(lines, HashSet::new()).out
}

/// 고친 글에서 새로 생긴 문제만. 고치기 전 글에 이미 있던 문제(받은 원문의 오타)와
/// 있던 줄을 지워서 빈 번호(칸으로 돌아가면 「삭제」 자리가 된다)는 뺀다.
pub fn new_problems<'a>(
    before: impl IntoIterator<Item = &'a str>,
    after: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let old = run(before, HashSet::new());
    let had: HashSet<String> = old.out.into_iter().collect();
    run(after, old.seen)
        .out
        .into_iter()
        .filter(|m| !had.contains(m))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{new_problems, scan};

    fn run(t: &str) -> Vec<String> {
        scan(t.lines())
    }

    #[test]
    fn huge_gap_reports_ends_only() {
        assert_eq!(
            run("제1조(목적) 목.\n제4000000000조(가) 가."),
            vec!["번호가 빠졌습니다: 제2조부터 제3999999999조까지"]
        );
        assert_eq!(
            run("제1조(목적) 목.\n제1조의4000000000(가) 가."),
            vec!["번호가 빠졌습니다: 제1조의2부터 제1조의3999999999까지"]
        );
    }

    #[test]
    fn clean_text_has_nothing() {
        let t = "제1장 총칙\n제1조(목적) 목적이다.\n제2조(정의) ① 뜻은 다음과 같다.\n1. 가\n가. 다\n나. 라\n1의2. 마\n2. 나\n② 둘째\n제2조의2(신설) 새 조.\n제2장 지원\n제3조(지원) 지원한다.\n제4조부터 제6조까지 삭제\n제7조 삭제 <2020. 1. 1.>";
        assert_eq!(run(t), Vec::<String>::new());
    }

    #[test]
    fn duplicate_and_gap_of_jo() {
        let t =
            "제1조(목적) 목.\n제2조(지원) 가.\n제2조(신청) 나.\n제4조(취소) 다.\n제7조(벌칙) 라.";
        assert_eq!(
            run(t),
            vec![
                "번호가 겹칩니다: 제2조",
                "번호가 빠졌습니다: 제3조",
                "번호가 빠졌습니다: 제5조부터 제6조까지"
            ]
        );
    }

    #[test]
    fn order_and_branch_gap() {
        let t = "제1조(목적) 목.\n제3조의3(가) 가.\n제2조(나) 나.";
        assert_eq!(
            run(t),
            vec![
                "번호가 빠졌습니다: 제2조부터 제3조까지",
                "번호 차례가 맞지 않습니다: 제3조의3 다음에 제2조"
            ]
        );
        assert_eq!(
            run("제1조(목적) 목.\n제1조의3(가) 가."),
            vec!["번호가 빠졌습니다: 제1조의2"]
        );
    }

    #[test]
    fn first_hang_without_mark() {
        let t = "제1조(목적) 목.\n제2조(위원회) 군수는 위원회를 둔다.\n② 위원은 10명이다.";
        assert_eq!(run(t), vec!["첫 항에 ①이 없습니다: 제2조"]);
        assert_eq!(run("제1조 삭제\n① 삭제\n1. 삭제"), Vec::<String>::new());
    }

    #[test]
    fn lower_levels_say_where() {
        let t = "제1조(정의) ① 뜻.\n1. 가\n3. 나\n② 둘\n가. 잘못\n1. 다\n1. 라";
        assert_eq!(
            run(t),
            vec![
                "번호가 빠졌습니다: 제1조제1항제2호",
                "번호가 겹칩니다: 제1조제2항제1호"
            ]
        );
        // ① 없는 조 아래 호는 항 없이 가리킨다.
        assert_eq!(
            run("제1조(지원) 다음 각 호.\n1. 가\n1. 나"),
            vec!["번호가 겹칩니다: 제1조제1호"]
        );
    }

    #[test]
    fn removed_lines_are_deletions_not_gaps() {
        let before = "제1조(목적) 목.\n제2조(가) 가.\n제3조(나) 나.\n제4조(다) 다.";
        let after = "제1조(목적) 목.\n제3조(나) 나.\n제6조(라) 라.";
        assert_eq!(
            new_problems(before.lines(), after.lines()),
            vec!["번호가 빠졌습니다: 제5조"]
        );
        assert_eq!(
            new_problems(before.lines(), before.lines()),
            Vec::<String>::new()
        );
    }
}
