//! 개정안 칸 줄표 맞추기.

use super::*;

/// 개정안 칸 줄표 채우기. 현행 칸에서 다음 바뀐 글자(또는 남기는 「.」·「다만,」)가 놓인 줄·가로 위치에
/// 개정안 칸의 같은 글이 오도록 「-」 수를 정한다. 사람이 한글에서 만든 대비표가 이렇게 맞춘다
/// (봉화군 조례 입법예고문 2건 실측: 같은 줄, 넘지 않게, 가로 차이 0.6em 안). 줄 나눔은 `layout` 어림.
pub(super) struct Dasher {
    /// 현행 칸 글의 글자별 자리
    cur: Vec<layout::Pos>,
    /// 지금까지 쓴 개정안 칸 글(줄표는 「-」)
    rev: String,
    /// 지금 보는 현행 칸 글자 번호
    at: usize,
    /// 개정안 칸이 길어져 밀린 줄 수
    shift: usize,
    /// 줄표 뒤에 올 바뀐 글(개정 쪽)의 첫 글자. 그 글자가 놓이는 자리를 잰다.
    next: Option<char>,
}

impl Dasher {
    /// `s` 뒤에 `next`를 붙였을 때 그 글자 자리(없으면 끝 커서 자리).
    fn at_end(s: &str, next: Option<char>) -> layout::Pos {
        match next {
            Some(c) => {
                let p = layout::positions(&format!("{s}{c}"), layout::CELL_WIDTH);
                p[p.len() - 2]
            }
            None => *layout::positions(s, layout::CELL_WIDTH).last().unwrap(),
        }
    }

    /// 줄표 n개와 `between` 뒤에 올 글이 현행 칸 `target` 글자와 같은 줄에 오게 한다. 가로는 `reach`면 그 위치에 닿는
    /// 가장 왼쪽(남기는 「.」·「다만,」), 아니면 넘지 않는 가장 오른쪽(바뀐 글자). 적어도 1개. 사람 대비표와 1개 안에서 같다.
    /// 같은 자리면 줄표가 적은 쪽(바뀐 글자가 다음 줄 첫머리로 가면 앞 줄을 다 채우지 않는다. 사람 대비표와 같음).
    fn fill(&mut self, target: usize, between: &str, next: Option<char>, reach: bool) -> usize {
        let goal = self.cur[target.min(self.cur.len() - 1)];
        let line = goal.line + self.shift;
        let probe =
            |n: usize| Self::at_end(&format!("{}{}{between}", self.rev, "-".repeat(n)), next);
        let limit = self.cur.len() + 1000;
        let mut n = 1;
        while probe(n).line < line && n < limit {
            n += 1;
        }
        // 목표 줄 안에서 훑는다: 넘지 않는 가장 오른쪽(같은 자리면 줄표가 적은 쪽), `reach`면 처음 닿는 곳.
        let mut best = n;
        let mut best_x = probe(n).x;
        for k in n..limit {
            let p = probe(k);
            if p.line != line {
                break;
            }
            if reach {
                best = k;
                if p.x >= goal.x - 1e-9 {
                    break;
                }
            } else if p.x <= goal.x + 1e-9 {
                if p.x > best_x + 1e-9 {
                    best = k;
                    best_x = p.x;
                }
            } else {
                break;
            }
        }
        let n = best;
        self.shift += probe(n).line.saturating_sub(line);
        self.rev.push_str(&"-".repeat(n));
        n
    }

    fn text(&mut self, s: &str, out: &mut Vec<Span>) {
        self.rev.push_str(s);
        push(out, plain(s));
    }

    /// 그대로인 덩어리를 줄표로. 앞뒤 빈칸, 문장 사이 「. 」, 「다만,」, 끝 「.」는 남긴다.
    fn plain(&mut self, s: &str, out: &mut Vec<Span>) {
        let start = self.at;
        let at = |byte: usize| start + s[..byte].chars().count();
        let lead = s.len() - s.trim_start().len();
        let end = s.trim_end().len();
        self.text(&s[..lead], out);
        let mut i = lead;
        while i < end {
            let rest = &s[i..end];
            let keep = [". 다만, ", ". ", "다만, "]
                .iter()
                .filter_map(|k| rest.find(k).map(|j| (j, *k)))
                .min();
            let (body, kept) = match keep {
                Some((j, k)) => (&rest[..j], k),
                None => match rest.strip_suffix('.') {
                    Some(b) => (b, "."),
                    None => (rest, ""),
                },
            };
            if !body.is_empty() {
                // 맞출 글: 남기는 말이 있으면 그 첫 글자, 없으면 끝 빈칸 다음(다음 바뀐 글자)
                let n = if kept.is_empty() {
                    self.fill(at(s.len()), &s[end..], self.next, false)
                } else {
                    self.fill(at(i + body.len()), "", kept.chars().next(), true)
                };
                push(out, Span::Dashes(n));
            }
            self.text(kept, out);
            i += body.len() + kept.len();
        }
        self.text(&s[end..], out);
        self.at = at(s.len());
    }

    /// 표시한 개정 글 → 줄표·밑줄 조각(개정안 칸). 앞말(조 머리·번호)은 두 칸 모두 이미 쓴 글.
    pub(super) fn revised(
        prefix_c: &str,
        prefix_r: &str,
        marked_c: &str,
        marked_r: &str,
    ) -> Vec<Span> {
        // 칸에 쓸 때 붙는 줄 앞 빈칸(`layout::lead_spaces`)도 셈에 넣는다
        let pad = |p: &str, rest: &str| {
            format!(
                "{}{p}",
                " ".repeat(layout::lead_spaces(&format!("{p}{rest}")))
            )
        };
        let (prefix_c, prefix_r) = (pad(prefix_c, marked_c), pad(prefix_r, marked_r));
        let plain_c: String = format!("{prefix_c}{marked_c}")
            .chars()
            .filter(|&c| c != OPEN && c != CLOSE)
            .collect();
        let mut d = Dasher {
            cur: layout::positions(&plain_c, layout::CELL_WIDTH),
            rev: prefix_r.to_string(),
            at: prefix_c.chars().count(),
            shift: 0,
            next: None,
        };
        let parts_c: Vec<&str> = marked_c.split([OPEN, CLOSE]).collect();
        let parts_r: Vec<&str> = marked_r.split([OPEN, CLOSE]).collect();
        let mut out = Vec::new();
        for (i, (pc, pr)) in parts_c.iter().zip(&parts_r).enumerate() {
            if i % 2 == 1 {
                d.rev.push_str(pr);
                push(&mut out, underline(*pr));
                d.at += pc.chars().count();
            } else {
                d.next = parts_r.get(i + 1).and_then(|x| x.chars().next());
                d.plain(pr, &mut out);
            }
        }
        out
    }
}
