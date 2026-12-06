//! 고치기 전ㆍ후 글의 바뀐 곳. 다듬 원본(`dadeum_correct.py`)이 쓰는 파이썬 `difflib.SequenceMatcher`
//! (`autojunk=False`)를 글자 단위로 그대로 옮겼다. 다른 비교 방법을 쓰면 바뀐 곳을 다르게 잘라 결과가 달라진다.

use std::collections::HashMap;

/// 바뀐 곳 하나: 앞 글의 [시작, 끝) 글자 자리와 그 자리에 들어갈 글.
pub type Edit = (usize, usize, String);

struct Matcher<'a> {
    a: &'a [char],
    b: &'a [char],
    b2j: HashMap<char, Vec<usize>>,
}

impl<'a> Matcher<'a> {
    fn new(a: &'a [char], b: &'a [char]) -> Self {
        let mut b2j: HashMap<char, Vec<usize>> = HashMap::new();
        for (j, c) in b.iter().enumerate() {
            b2j.entry(*c).or_default().push(j);
        }
        Self { a, b, b2j }
    }

    fn longest(&self, alo: usize, ahi: usize, blo: usize, bhi: usize) -> (usize, usize, usize) {
        let (mut bi, mut bj, mut size) = (alo, blo, 0);
        let mut j2len: HashMap<usize, usize> = HashMap::new();
        for i in alo..ahi {
            let mut next: HashMap<usize, usize> = HashMap::new();
            for &j in self.b2j.get(&self.a[i]).map(Vec::as_slice).unwrap_or(&[]) {
                if j < blo {
                    continue;
                }
                if j >= bhi {
                    break;
                }
                let k = j
                    .checked_sub(1)
                    .and_then(|p| j2len.get(&p))
                    .copied()
                    .unwrap_or(0)
                    + 1;
                next.insert(j, k);
                if k > size {
                    (bi, bj, size) = (i + 1 - k, j + 1 - k, k);
                }
            }
            j2len = next;
        }
        while bi > alo && bj > blo && self.a[bi - 1] == self.b[bj - 1] {
            (bi, bj, size) = (bi - 1, bj - 1, size + 1);
        }
        while bi + size < ahi && bj + size < bhi && self.a[bi + size] == self.b[bj + size] {
            size += 1;
        }
        (bi, bj, size)
    }

    fn blocks(&self) -> Vec<(usize, usize, usize)> {
        let (la, lb) = (self.a.len(), self.b.len());
        let mut queue = vec![(0, la, 0, lb)];
        let mut found = Vec::new();
        while let Some((alo, ahi, blo, bhi)) = queue.pop() {
            let (i, j, k) = self.longest(alo, ahi, blo, bhi);
            if k > 0 {
                found.push((i, j, k));
                if alo < i && blo < j {
                    queue.push((alo, i, blo, j));
                }
                if i + k < ahi && j + k < bhi {
                    queue.push((i + k, ahi, j + k, bhi));
                }
            }
        }
        found.sort();
        let mut out = Vec::new();
        let (mut i1, mut j1, mut k1) = (0, 0, 0);
        for (i2, j2, k2) in found {
            if i1 + k1 == i2 && j1 + k1 == j2 {
                k1 += k2;
            } else {
                if k1 > 0 {
                    out.push((i1, j1, k1));
                }
                (i1, j1, k1) = (i2, j2, k2);
            }
        }
        if k1 > 0 {
            out.push((i1, j1, k1));
        }
        out.push((la, lb, 0));
        out
    }
}

/// 앞 글에서 뒤 글로 가는 바뀐 곳들. 맞닿은 것은 하나로 합친다. 자리는 글자(char) 단위.
pub fn changes(before: &[char], after: &[char]) -> Vec<Edit> {
    let m = Matcher::new(before, after);
    let mut merged: Vec<Edit> = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (ai, bj, size) in m.blocks() {
        if i < ai || j < bj {
            let new: String = after[j..bj].iter().collect();
            match merged.last_mut() {
                Some(last) if i <= last.1 => {
                    last.1 = last.1.max(ai);
                    last.2.push_str(&new);
                }
                _ => merged.push((i, ai, new)),
            }
        }
        (i, j) = (ai + size, bj + size);
    }
    merged.sort();
    merged.dedup();
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(a: &str, b: &str) -> Vec<(usize, usize, &'static str)> {
        let a: Vec<char> = a.chars().collect();
        let b: Vec<char> = b.chars().collect();
        changes(&a, &b)
            .into_iter()
            .map(|(s, e, n)| (s, e, &*n.leak()))
            .collect()
    }

    /// 기대값은 파이썬 `difflib`로 낸 것(2026-11-29).
    #[test]
    fn same_as_difflib() {
        assert_eq!(
            ch(
                "군수는 예산의 범위에서 지원할수 있다.",
                "군수는 예산의 범위에서 지원할 수 있다."
            ),
            vec![(16, 16, " ")]
        );
        assert_eq!(
            ch("다음달 부터", "다음 달부터"),
            vec![(2, 2, " "), (3, 4, "")]
        );
        assert_eq!(
            ch("규정함으로서 정한다", "규정함으로써 정한다"),
            vec![(5, 6, "써")]
        );
        assert_eq!(
            ch("abcabba", "cbabac"),
            vec![(0, 0, "cb"), (2, 2, "a"), (3, 7, "")]
        );
        assert_eq!(
            ch("가나다라마바", "가다라마바사"),
            vec![(1, 2, ""), (6, 6, "사")]
        );
        assert_eq!(ch("", "가"), vec![(0, 0, "가")]);
        assert_eq!(
            ch("알콜의존증 1급 부터", "알코올의존증 1급부터"),
            vec![(1, 2, "코올"), (8, 9, "")]
        );
        assert!(ch("같다", "같다").is_empty());
    }
}
