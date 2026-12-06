//! 자구 변경의 인용 범위. `docs/amendment-rules.md` 4.2.

/// `"from"`을 `"to"`로. `each`면 같은 문구 여러 곳을 「각각」 바꾼다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rep {
    pub from: String,
    pub to: String,
    pub each: bool,
}

/// 바뀐 곳이 있는 부위.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Whole,
    /// 본문 (단서가 있을 때)
    Main,
    /// 단서
    Proviso,
    /// 전단 (후단이 있을 때)
    Front,
    /// 후단
    Back,
}

impl Part {
    pub fn word(self) -> &'static str {
        match self {
            Part::Whole => "",
            Part::Main => "본문",
            Part::Proviso => "단서",
            Part::Front => "전단",
            Part::Back => "후단",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextDiff {
    pub reps: Vec<Rep>,
    pub part: Part,
    /// 개정 글 어절 중 바뀐 비율.
    pub ratio: f64,
}

/// 어절 단위 바뀐 구간: 현행 [cs, ce)가 개정 [rs, re)로.
#[derive(Clone, Copy, Debug)]
struct Hunk {
    cs: usize,
    ce: usize,
    rs: usize,
    re: usize,
}

fn hunks(a: &[&str], b: &[&str]) -> Vec<Hunk> {
    let (n, m) = (a.len(), b.len());
    // lcs[i][j] = a[i..], b[j..]의 최장 공통 부분열 길이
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
    let mut out: Vec<Hunk> = Vec::new();
    let mut open: Option<Hunk> = None;
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            out.extend(open.take());
            i += 1;
            j += 1;
            continue;
        }
        let h = open.get_or_insert(Hunk {
            cs: i,
            ce: i,
            rs: j,
            re: j,
        });
        if j < m && (i == n || lcs[i][j + 1] >= lcs[i + 1][j]) {
            j += 1;
            h.re = j;
        } else {
            i += 1;
            h.ce = i;
        }
    }
    out.extend(open);
    out
}

/// 이 글자로 끝나는 말 뒤의 「은ㆍ는ㆍ이ㆍ며 …」는 조사가 아니라 어미다(「같은」, 「또는」, 「없는」, 「해당하는」, 「있으며」,
/// 「하거나」, 「하였을」, 「않았을」). amendment-rules 4.2 「어미는 떼지 않는다」.
const VERB_STEM_ENDS: [char; 12] = [
    '하', '되', '있', '없', '않', '같', '또', '으', '거', '였', '았', '었',
];

fn strip_common_josa(from: &mut String, to: &mut String, josa: &[&str]) {
    // 「전문적인」→「체계적인」은 「전문적」→「체계적」: 가장 작은 명사 단위[기준 p.746].
    // 「인」을 조사 목록에 넣으면 「확인」 같은 낱말이 잘리므로 「적인」만 본다.
    if from.ends_with("적인") && to.ends_with("적인") && from != "적인" && to != "적인" {
        from.truncate(from.len() - "인".len());
        to.truncate(to.len() - "인".len());
        return;
    }
    let mut list: Vec<&str> = josa.to_vec();
    list.sort_by_key(|j| std::cmp::Reverse(j.chars().count()));
    let stem_is_verb = |s: &str, j: &str| {
        s[..s.len() - j.len()]
            .chars()
            .last()
            .is_some_and(|c| VERB_STEM_ENDS.contains(&c))
    };
    for j in list {
        if from.ends_with(j) && to.ends_with(j) && from.len() > j.len() && to.len() > j.len() {
            if stem_is_verb(from, j) || stem_is_verb(to, j) {
                return;
            }
            from.truncate(from.len() - j.len());
            to.truncate(to.len() - j.len());
            return;
        }
    }
}

/// 두 칸 모두 같은 「(…」 꼬리로 끝나면 뗀다: 「이ㆍ미용업소(이하」→「세탁업소(이하」는 「이ㆍ미용업소」→「세탁업소」.
fn strip_common_paren(from: &mut String, to: &mut String) {
    if let Some(i) = from.rfind('(')
        && i > 0
        && to.len() > from.len() - i
        && to.ends_with(&from[i..])
    {
        let tail = from.len() - i;
        from.truncate(i);
        to.truncate(to.len() - tail);
    }
}

/// 바뀐 구간 사이에 이 말만 있으면 한 덩어리로 인용한다: 「목욕장업소 및 이ㆍ미용업소」→「목욕장업소, 이ㆍ미용업소 및 세탁업소」.
const JOINERS: [&str; 5] = ["및", "또는", "그리고", "혹은", "내지"];

fn merge_joined(a: &[&str], hs: Vec<Hunk>) -> Vec<Hunk> {
    let mut out: Vec<Hunk> = Vec::new();
    for h in hs {
        match out.last_mut() {
            Some(p) if h.cs > p.ce && a[p.ce..h.cs].iter().all(|w| JOINERS.contains(w)) => {
                p.ce = h.ce;
                p.re = h.re;
            }
            _ => out.push(h),
        }
    }
    out
}

/// 서식·별표 번호는 이름째 인용한다: 「제5호의」가 바뀌면 「별지 제5호의」.
fn with_form_name(a: &[&str], b: &[&str], h: Hunk) -> Hunk {
    let numbered = |w: &str| {
        w.strip_prefix('제')
            .and_then(|r| r.chars().next())
            .is_some_and(|c| c.is_ascii_digit())
    };
    if h.cs > 0
        && h.rs > 0
        && h.cs < h.ce
        && numbered(a[h.cs])
        && ["별지", "별표"].contains(&a[h.cs - 1])
        && a[h.cs - 1] == b[h.rs - 1]
    {
        Hunk {
            cs: h.cs - 1,
            rs: h.rs - 1,
            ..h
        }
    } else {
        h
    }
}

fn count(hay: &str, needle: &str) -> usize {
    if needle.is_empty() {
        0
    } else {
        hay.matches(needle).count()
    }
}

/// 구간 하나를 인용 문구 한 쌍으로. 앞뒤 어절을 `extra`만큼 더 붙인다.
fn quote(
    a: &[&str],
    b: &[&str],
    h: Hunk,
    extra: usize,
    josa: &[&str],
    strip: bool,
) -> (String, String) {
    let (mut cs, mut ce, mut rs, mut re) = (h.cs, h.ce, h.rs, h.re);
    // 넣기·빼기만 있으면 이웃 어절에 기대어 바꾸기로 쓴다. 넣기는 뒷말에 먼저 기댄다:
    // 「“주의의무”를 “선량한 관리자의 주의의무”로」. 다만 쉼표 뒤에 넣은 늘어놓기 항목은 앞말에:
    // 「“산타체험관”을 “산타체험관, 산타우체국”으로」(둘 다 기존 법령안편집기와 같음).
    let need = extra + usize::from(cs == ce || rs == re);
    let after_first = cs == ce && rs < re && !(cs > 0 && a[cs - 1].ends_with(','));
    // 옛 글과 새 글을 함께 넓히므로 양쪽 끝을 모두 본다.
    for k in 0..need {
        let (can_back, can_fwd) = (cs > 0 && rs > 0, ce < a.len() && re < b.len());
        if (k % 2 == 0) != after_first && can_back {
            cs -= 1;
            rs -= 1;
        } else if can_fwd {
            ce += 1;
            re += 1;
        } else if can_back {
            cs -= 1;
            rs -= 1;
        }
    }
    let mut from = a[cs..ce].join(" ");
    let mut to = b[rs..re].join(" ");
    // 끝 마침표는 인용하지 않는다.
    if from.ends_with('.') && to.ends_with('.') && from.len() > 1 && to.len() > 1 {
        from.pop();
        to.pop();
    }
    if strip && extra == 0 {
        // 명사만 바뀌면 쉼표도 인용하지 않는다[기준 p.747 나)].
        if from.ends_with(',') && to.ends_with(',') && from.len() > 1 && to.len() > 1 {
            from.pop();
            to.pop();
        }
        strip_common_quotes(&mut from, &mut to);
        strip_common_paren(&mut from, &mut to);
        strip_common_josa(&mut from, &mut to, josa);
    }
    (from, to)
}

const OPENERS: [char; 5] = ['「', '“', '‘', '『', '"'];
const CLOSERS: [char; 5] = ['」', '”', '’', '』', '"'];

/// 두 칸이 같은 낫표ㆍ따옴표로 둘러싸이거나 같은 「」…」 꼬리를 달면 뗀다. 인용 부호 안에 반쪽 낫표가 들어가지 않게:
/// 「조례」,」→「조례등」,」는 「조례」→「조례등」, 「“조례”라」→「“조례등”라」는 「조례」→「조례등」.
fn strip_common_quotes(from: &mut String, to: &mut String) {
    let (f0, t0) = (from.clone(), to.clone());
    strip_quotes_at(from, to, false);
    // 떼고 나서 짝이 안 맞으면(「시설(이하“시설”이라」→「시설(이하 “시설”이라」에서 「”이라」를 떼면 「“시설」)
    // 닫는 부호는 남기고 그 뒤만 뗀다: 「시설(이하“시설”」→「시설(이하 “시설”」.
    if unpaired(from) || unpaired(to) {
        let (mut f, mut t) = (f0, t0);
        strip_quotes_at(&mut f, &mut t, true);
        if !(unpaired(&f) || unpaired(&t)) {
            (*from, *to) = (f, t);
        }
    }
}

/// 여는 부호와 닫는 부호 수가 다르다.
fn unpaired(s: &str) -> bool {
    let n = |c: char| s.chars().filter(|&x| x == c).count();
    OPENERS
        .iter()
        .zip(CLOSERS)
        .any(|(&o, c)| if o == c { n(o) % 2 == 1 } else { n(o) != n(c) })
}

fn strip_quotes_at(from: &mut String, to: &mut String, keep_closer: bool) {
    // 꼬리: 닫는 부호부터 끝까지가 같으면 그 꼬리째. `keep_closer`면 닫는 부호 다음부터.
    if let Some(i) = from.find(CLOSERS).map(|i| {
        if keep_closer {
            i + from[i..].chars().next().map_or(0, char::len_utf8)
        } else {
            i
        }
    }) && i < from.len()
        && i > 0
        && to.ends_with(&from[i..])
        && to.len() > from.len() - i
    {
        let tail = from.len() - i;
        from.truncate(i);
        to.truncate(to.len() - tail);
    }
    // 머리: 여는 부호까지가 같으면 그 머리째.
    if let Some(i) = from.rfind(OPENERS)
        && let Some(c) = from[i..].chars().next()
        && let head = i + c.len_utf8()
        && head < from.len()
        && to.starts_with(&from[..head])
        && to.len() > head
    {
        from.replace_range(..head, "");
        to.replace_range(..head, "");
    }
}

/// 문장 번호(어절마다). 「.」으로 끝나는 어절에서 문장이 끝난다.
fn sentence_of(words: &[&str]) -> Vec<usize> {
    let mut s = 0;
    words
        .iter()
        .map(|w| {
            let cur = s;
            if w.ends_with('.') {
                s += 1;
            }
            cur
        })
        .collect()
}

fn part_of(a: &[&str], hs: &[Hunk]) -> Part {
    let sent = sentence_of(a);
    let n_sent = sent.last().map_or(0, |&s| s + 1);
    if n_sent < 2 {
        return Part::Whole;
    }
    let first_word = |s: usize| sent.iter().position(|&x| x == s).map(|i| a[i]);
    let has_proviso = (1..n_sent).any(|s| first_word(s) == Some("다만,"));
    let part_at = |w: usize| {
        let s = sent[w.min(a.len() - 1)];
        let is_proviso = first_word(s) == Some("다만,");
        match (has_proviso, is_proviso, s) {
            (true, true, _) => Part::Proviso,
            (true, false, _) => Part::Main,
            (false, _, 0) => Part::Front,
            (false, _, _) => Part::Back,
        }
    };
    let parts: Vec<Part> = hs
        .iter()
        .map(|h| {
            if h.cs < h.ce {
                (part_at(h.cs), part_at(h.ce - 1))
            } else {
                (
                    part_at(h.cs.saturating_sub(1)),
                    part_at(h.cs.saturating_sub(1)),
                )
            }
        })
        .flat_map(|(x, y)| [x, y])
        .collect();
    match parts.first() {
        Some(&p) if parts.iter().all(|&q| q == p) => p,
        _ => Part::Whole,
    }
}

/// 이웃한 어절이 모두 같은 식으로 바뀌었으면(「시장은 시장의」→「구청장은 구청장의」) 어절마다 나눈다.
fn split_uniform(a: &[&str], b: &[&str], hs: Vec<Hunk>, josa: &[&str]) -> Vec<Hunk> {
    hs.into_iter()
        .flat_map(|h| {
            let n = h.ce - h.cs;
            let singles: Vec<Hunk> = (0..n)
                .map(|k| Hunk {
                    cs: h.cs + k,
                    ce: h.cs + k + 1,
                    rs: h.rs + k,
                    re: h.rs + k + 1,
                })
                .collect();
            let uniform = n > 1
                && n == h.re - h.rs
                && singles
                    .windows(2)
                    .all(|w| quote(a, b, w[0], 0, josa, true) == quote(a, b, w[1], 0, josa, true));
            if uniform { singles } else { vec![h] }
        })
        .collect()
}

/// 현행 글에 인용 쌍을 차례로 적용한다. 확인용.
pub fn apply(cur: &str, reps: &[Rep]) -> String {
    reps.iter().fold(cur.to_string(), |s, r| {
        if r.each {
            s.replace(&r.from, &r.to)
        } else {
            s.replacen(&r.from, &r.to, 1)
        }
    })
}

/// 같은 노드의 현행·개정 글 비교. 인용 쌍을 적용해 개정 글이 나오지 않으면 None(전부 고침으로 쓴다).
pub fn diff_text(cur: &str, rev: &str, josa: &[&str]) -> Option<TextDiff> {
    diff_inner(cur, rev, josa, false)
}

/// 사용자가 「자구 고침」을 고른 경우: 같은 말이 되풀이돼 인용이 겹치면 가까운 고친 곳끼리 묶어 한 인용으로 한다.
pub fn diff_text_words(cur: &str, rev: &str, josa: &[&str]) -> Option<TextDiff> {
    diff_inner(cur, rev, josa, true)
}

fn diff_inner(cur: &str, rev: &str, josa: &[&str], merge: bool) -> Option<TextDiff> {
    // 빈칸을 하나로 맞춰 비교한다(받은 원문에 겹빈칸이 섞여 온다).
    let cur = &cur.split_whitespace().collect::<Vec<_>>().join(" ");
    let rev = &rev.split_whitespace().collect::<Vec<_>>().join(" ");
    let a: Vec<&str> = cur.split_whitespace().collect();
    let b: Vec<&str> = rev.split_whitespace().collect();
    let mut hs: Vec<Hunk> = split_uniform(&a, &b, merge_joined(&a, hunks(&a, &b)), josa)
        .into_iter()
        .map(|h| with_form_name(&a, &b, h))
        .collect();
    let changed: usize = hs.iter().map(|h| h.re - h.rs).sum();
    let ratio = if b.is_empty() {
        1.0
    } else {
        changed as f64 / b.len() as f64
    };
    loop {
        let reps = reps_for(cur, &a, &b, &hs, josa);
        if apply(cur, &reps)
            .split_whitespace()
            .eq(rev.split_whitespace())
        {
            return Some(TextDiff {
                part: part_of(&a, &hs),
                reps,
                ratio,
            });
        }
        if !merge || hs.len() < 2 {
            return None;
        }
        // 사이가 가장 좁은 두 곳을 하나로 묶는다. 끝내 하나가 되면 앞뒤를 아우르는 한 인용이다.
        let i = (0..hs.len() - 1)
            .min_by_key(|&i| hs[i + 1].cs - hs[i].ce)
            .unwrap();
        let next = hs.remove(i + 1);
        hs[i] = Hunk {
            cs: hs[i].cs,
            ce: next.ce,
            rs: hs[i].rs,
            re: next.re,
        };
    }
}

fn reps_for(cur: &str, a: &[&str], b: &[&str], hs: &[Hunk], josa: &[&str]) -> Vec<Rep> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (f, t) in hs.iter().flat_map(|&h| pairs_for(cur, a, b, h, hs, josa)) {
        if !pairs.contains(&(f.clone(), t.clone())) {
            pairs.push((f, t));
        }
    }
    pairs
        .into_iter()
        .map(|(from, to)| Rep {
            each: count(cur, &from) > 1,
            from,
            to,
        })
        .collect()
}

/// 인용 안에 들어가면 안 되는 부호: 따옴표, 짝이 안 맞는 낫표.
fn broken_quote(s: &str) -> bool {
    let n = |c: char| s.chars().filter(|&x| x == c).count();
    s.contains(['“', '”', '"']) || n('「') != n('」') || n('『') != n('』')
}

/// 구간 하나의 인용 쌍. 인용에 따옴표나 반쪽 낫표가 끼면 어절마다 나누어 다시 짓는다.
fn pairs_for(
    cur: &str,
    a: &[&str],
    b: &[&str],
    h: Hunk,
    hs: &[Hunk],
    josa: &[&str],
) -> Vec<(String, String)> {
    let pair = pair_for(cur, a, b, h, hs, josa);
    if !(broken_quote(&pair.0) || broken_quote(&pair.1)) {
        return vec![pair];
    }
    let words = h.ce - h.cs;
    if words > 1 && words == h.re - h.rs {
        return (0..words)
            .filter(|&k| a[h.cs + k] != b[h.rs + k])
            .flat_map(|k| {
                pairs_for(
                    cur,
                    a,
                    b,
                    Hunk {
                        cs: h.cs + k,
                        ce: h.cs + k + 1,
                        rs: h.rs + k,
                        re: h.rs + k + 1,
                    },
                    hs,
                    josa,
                )
            })
            .collect();
    }
    (1..=6)
        .find_map(|extra| {
            anchored(a, b, h, extra)
                .filter(|(f, t)| count(cur, f) == 1 && !broken_quote(f) && !broken_quote(t))
        })
        .map_or(vec![pair], |p| vec![p])
}

/// 낫표ㆍ따옴표를 뗀 알맹이에 뗀 쪽의 반대편 어절을 `extra`만큼 붙인다: 「규칙」(이하」가 여럿 나오면 「직무대리 규칙」.
fn anchored(a: &[&str], b: &[&str], h: Hunk, extra: usize) -> Option<(String, String)> {
    if h.cs == h.ce || h.rs == h.re {
        return None;
    }
    let (f0, t0) = (a[h.cs..h.ce].join(" "), b[h.rs..h.re].join(" "));
    let (mut from, mut to) = (f0.clone(), t0);
    strip_common_quotes(&mut from, &mut to);
    let (head_cut, tail_cut) = (!f0.starts_with(&from), !f0.ends_with(&from));
    if head_cut == tail_cut {
        return None;
    }
    if tail_cut {
        let k = h.cs.checked_sub(extra)?;
        let l = h.rs.checked_sub(extra)?;
        Some((
            format!("{} {from}", a[k..h.cs].join(" ")),
            format!("{} {to}", b[l..h.rs].join(" ")),
        ))
    } else {
        let (ce, re) = (h.ce + extra, h.re + extra);
        (ce <= a.len() && re <= b.len()).then(|| {
            (
                format!("{from} {}", a[h.ce..ce].join(" ")),
                format!("{to} {}", b[h.re..re].join(" ")),
            )
        })
    }
}

fn pair_for(
    cur: &str,
    a: &[&str],
    b: &[&str],
    h: Hunk,
    hs: &[Hunk],
    josa: &[&str],
) -> (String, String) {
    // 같은 문구가 여럿이면 조사를 되붙이고, 그래도 겹치면 앞뒤 어절을 더한다.
    let mut extra = 0;
    let mut strip = true;
    loop {
        let (f, t) = quote(a, b, h, extra, josa, strip);
        let same = hs
            .iter()
            .filter(|&&o| quote(a, b, o, extra, josa, strip) == (f.clone(), t.clone()))
            .count();
        if count(cur, &f) <= 1 || count(cur, &f) == same || extra > 6 {
            return (f, t);
        }
        if strip {
            strip = false;
        } else {
            extra += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOSA: &[&str] = &[
        "으로", "에게", "에서", "을", "를", "이", "가", "은", "는", "의", "에", "로", "와", "과",
    ];

    fn reps(cur: &str, rev: &str) -> Vec<(String, String, bool)> {
        diff_text(cur, rev, JOSA)
            .unwrap()
            .reps
            .into_iter()
            .map(|r| (r.from, r.to, r.each))
            .collect()
    }

    #[test]
    fn widening_stays_inside_both_texts() {
        // 옛 글 쪽만 범위를 보고 넓히다 새 글 쪽에서 멈추던 경우.
        for (cur, rev) in [
            ("시장이 및 시장이 시장이", "시장 시장이"),
            ("시장이 시장이 및", "시장이"),
        ] {
            // 문구로 못 쓰면 None(통째 바꾸기)이 맞다. 멈추지만 않으면 된다.
            let _ = diff_text(cur, rev, JOSA);
            let _ = diff_text_words(cur, rev, JOSA);
        }
    }

    #[test]
    fn strips_shared_josa_not_chars() {
        assert_eq!(
            reps(
                "사업자는 시장에게 신고하여야 한다.",
                "사업자는 구청장에게 신고하여야 한다."
            ),
            vec![("시장".into(), "구청장".into(), false)]
        );
    }

    #[test]
    fn endings_kept_whole() {
        assert_eq!(
            reps("시장에게 등록하여야 한다.", "시장에게 신고하여야 한다."),
            vec![("등록하여야".into(), "신고하여야".into(), false)]
        );
    }

    #[test]
    fn same_word_everywhere_is_each() {
        let r = reps(
            "시장은 시장의 권한을 시장이 행사한다.",
            "구청장은 구청장의 권한을 구청장이 행사한다.",
        );
        assert_eq!(r, vec![("시장".into(), "구청장".into(), true)]);
    }

    #[test]
    fn partial_change_widens_quote() {
        let r = reps("시장은 시장이 정한다.", "시장은 구청장이 정한다.");
        assert_eq!(r, vec![("시장이".into(), "구청장이".into(), false)]);
    }

    #[test]
    fn insertion_leans_on_neighbor() {
        let r = reps("서울특별시에 둔다.", "서울특별시 및 부산광역시에 둔다.");
        assert_eq!(
            apply(
                "서울특별시에 둔다.",
                &diff_text(
                    "서울특별시에 둔다.",
                    "서울특별시 및 부산광역시에 둔다.",
                    JOSA
                )
                .unwrap()
                .reps
            ),
            "서울특별시 및 부산광역시에 둔다."
        );
        assert_eq!(r.len(), 1);
    }

    #[test]
    fn part_detection() {
        let cur =
            "사업자는 매월 점검하여야 한다. 다만, 새 자전거는 3개월 동안 점검하지 아니할 수 있다.";
        let d = diff_text(cur, &cur.replace("3개월", "6개월"), JOSA).unwrap();
        assert_eq!(d.part, Part::Proviso);
        let d = diff_text(cur, &cur.replace("매월", "매주"), JOSA).unwrap();
        assert_eq!(d.part, Part::Main);
        let cur2 = "등록하여야 한다. 이 경우 시장에게 알린다.";
        assert_eq!(
            diff_text(cur2, &cur2.replace("시장", "군수"), JOSA)
                .unwrap()
                .part,
            Part::Back
        );
        assert_eq!(
            diff_text("한 문장이다.", "두 문장이다.", JOSA)
                .unwrap()
                .part,
            Part::Whole
        );
    }

    /// 봉화군 조례 일부개정조례안 2건(사람이 쓴 개정문)과 같은 인용.
    #[test]
    fn ordinance_quotes_like_human() {
        let cases = [
            (
                "카드는 봉화군과 협약이 체결된 관내 목욕장업소 및 이ㆍ미용업소(이하 “가맹점”이라 한다)에서만 사용할 수 있다.",
                "목욕장업소 및 이ㆍ미용업소",
                "목욕장업소, 이ㆍ미용업소 및 세탁업소",
            ),
            (
                "군수는 목욕장업소 및 이ㆍ미용업소를 운영하는 사업주(이하 “사업주”라 한다) 및 카드발급 금융업체와 업무협약을 체결한다.",
                "목욕장업소 및 이ㆍ미용업소",
                "목욕장업소, 이ㆍ미용업소 및 세탁업소",
            ),
            (
                "가맹점 등록사항을 변경하려는 자는 별지 제5호의 서식의 신청서를 군수에게 제출해야 한다.",
                "별지 제5호의",
                "별지 제5호",
            ),
            (
                "목욕 및 이ㆍ미용 서비스 제공없이 카드를 결제하는 경우",
                "목욕 및 이ㆍ미용",
                "목욕, 이ㆍ미용 및 세탁",
            ),
            // 봉화군 소상공인 지원에 관한 조례 일부개정조례안
            (
                "제1항에 따른 특례보증 한도는 소상공인 1명에 대하여 3천만원이내로 한다.",
                "3천만원이내",
                "4천만원 이내",
            ),
        ];
        for (cur, from, to) in cases {
            assert_eq!(
                reps(cur, &cur.replacen(from, to, 1)),
                vec![(from.to_string(), to.to_string(), false)],
                "{cur}"
            );
        }
    }

    /// [기준 p.746–747] 명사만 바뀌면 명사만 인용(쉼표ㆍ조사 빼기). 봉화군 정원 조례 견본은 「“637명이며”」.
    #[test]
    fn noun_only_without_comma_and_josa() {
        let josa = super::super::Settings::default().josa_list;
        let josa: Vec<&str> = josa.iter().map(String::as_str).collect();
        let cur = "봉화군에 두는 정원의 총수는 637명이며, 다음 각 호와 같이 구분한다.";
        let r: Vec<(String, String)> = diff_text(cur, &cur.replace("637명", "654명"), &josa)
            .unwrap()
            .reps
            .into_iter()
            .map(|r| (r.from, r.to))
            .collect();
        assert_eq!(r, vec![("637명".to_string(), "654명".to_string())]);
    }

    /// 거제시 도시계획 조례(2026-11-28 받음)를 「조례」→「조례등」으로: 반쪽 낫표ㆍ겹따옴표 없이 「조례」만.
    #[test]
    fn words_forced_with_repeated_words_still_applies() {
        let cur = "함께 아파트 고령 노동자의 고용 및 아파트 고령 노동자의 안정";
        let rev = "새함께 아파트 새고령 노동자의 고용 및 새아파트 고령 새노동자의 안정";
        assert!(diff_text(cur, rev, JOSA).is_none());
        let d = diff_text_words(cur, rev, JOSA).unwrap();
        assert_eq!(apply(cur, &d.reps), rev);
    }

    #[test]
    fn quote_marks_inside_hunk_split_per_word() {
        let cur = "이 규칙은 「남원시 권한대행 및 직무대리 규칙」(이하 “직무대리규칙”이라 한다)에 따른다. 규칙에 없는 것은 따로 정한다.";
        let rev = cur
            .replace("규칙」", "규칙등」")
            .replace("직무대리규칙”", "직무대리규칙등”");
        let r = diff_text(cur, &rev, JOSA).unwrap().reps;
        assert!(
            r.iter()
                .all(|x| !broken_quote(&x.from) && !broken_quote(&x.to)),
            "{r:?}"
        );
        assert_eq!(apply(cur, &r), rev);
    }

    #[test]
    fn quotes_around_word_not_quoted() {
        let cur = "경관지구[(「거제시 도시계획 조례」, 이하 “조례”라 한다)로 정한다]";
        let r = reps(cur, &cur.replace("조례", "조례등"));
        assert_eq!(r, vec![("조례".into(), "조례등".into(), true)]);
        assert_eq!(
            reps("「민법」에 따른다.", "「상법」에 따른다."),
            vec![("민법".into(), "상법".into(), false)]
        );
    }

    /// 「같은」의 「은」, 「또는」의 「는」은 어미다. 떼면 「“같”을 “새같”으로」가 된다.
    #[test]
    fn verb_endings_not_stripped_as_josa() {
        let josa = super::super::Settings::default().josa_list;
        let josa: Vec<&str> = josa.iter().map(String::as_str).collect();
        let r = |c: &str, v: &str| {
            diff_text(c, v, &josa)
                .unwrap()
                .reps
                .into_iter()
                .map(|r| (r.from, r.to))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            r("같은 법에 따른다.", "새같은 법에 따른다."),
            vec![("같은".to_string(), "새같은".to_string())]
        );
        assert_eq!(
            r("가 또는 나", "가 새또는 나"),
            vec![("또는".to_string(), "새또는".to_string())]
        );
        assert_eq!(
            r("해당하는 사람", "새해당하는 사람"),
            vec![("해당하는".to_string(), "새해당하는".to_string())]
        );
        assert_eq!(
            r("시장은 정한다.", "군수는 정한다."),
            vec![("시장은".to_string(), "군수는".to_string())]
        );
        assert_eq!(
            r("시장의 권한", "군수의 권한"),
            vec![("시장".to_string(), "군수".to_string())]
        );
    }

    /// 봉화군 분천산타마을 조례 일부개정(2026-12-03, 기존 법령안편집기 결과와 견줌).
    #[test]
    fn like_old_drafter() {
        let josa = super::super::Settings::default().josa_list;
        let josa: Vec<&str> = josa.iter().map(String::as_str).collect();
        let r = |c: &str, v: &str| {
            diff_text(c, v, &josa)
                .unwrap()
                .reps
                .into_iter()
                .map(|r| (r.from, r.to))
                .collect::<Vec<_>>()
        };
        let p = |a: &str, b: &str| vec![(a.to_string(), b.to_string())];
        // 말끝 「하거나」ㆍ「않았을」은 떼지 않는다.
        assert_eq!(
            r(
                "훼손하면 원상 복구하거나 배상한다.",
                "훼손하면 원상복구하거나 배상한다."
            ),
            p("원상 복구하거나", "원상복구하거나")
        );
        assert_eq!(
            r(
                "기한 내 납부하지 않았을 때",
                "기한 내 납부하지 아니하였을 때"
            ),
            p("않았을", "아니하였을")
        );
        // 닫는 따옴표까지 인용한다.
        let cur = "분천산타마을의 시설(이하“시설”이라 한다)은 다음과 같다.";
        assert_eq!(
            r(cur, &cur.replace("이하“", "이하 “")),
            p("시설(이하“시설”", "시설(이하 “시설”")
        );
        // 「전문적인」은 「전문적」까지.
        assert_eq!(
            r("효율적이고 전문적인 관리", "효율적이고 체계적인 관리"),
            p("전문적", "체계적")
        );
        // 넣기는 뒷말에, 쉼표 뒤 늘어놓기 항목은 앞말에.
        assert_eq!(
            r(
                "수탁자는 주의의무를 다하여야 한다.",
                "수탁자는 선량한 관리자의 주의의무를 다하여야 한다."
            ),
            p("주의의무", "선량한 관리자의 주의의무")
        );
        assert_eq!(
            r(
                "산타체험관, 산타전망대 및 슬라이드",
                "산타체험관, 산타우체국, 산타전망대 및 슬라이드"
            ),
            p("산타체험관", "산타체험관, 산타우체국")
        );
    }

    #[test]
    fn ratio() {
        let d = diff_text("가 나 다", "가 라 마", JOSA).unwrap();
        assert!((d.ratio - 2.0 / 3.0).abs() < 1e-9);
    }
}
