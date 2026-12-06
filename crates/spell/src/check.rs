//! 조례 글에 맞춘 거름과 고친 칸 검사.
//!
//! - 약칭 거름: 조례가 “광고물등”처럼 따옴표로 정의한 말은 붙여 써도 맞다(알기 쉬운 법령 정비기준 104~105쪽).
//!   그 말의 「등」 앞을 띄우라는 고침은 버린다.
//! - 「 」 안(다른 법령ㆍ조례 이름)은 고치라고 하지 않는다.
//! - 고친 칸만 보고, 현행 글에도 똑같이 있던 고침은 알리지 않는다.

use ordinance_core::check::{Finding, edited};
use ordinance_core::model::{Node, NodeId, Project, walk};

use crate::corrector::{Corrector, Result, apply};
use crate::diff::Edit;

fn is_hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

/// 「등」 앞에 빈칸을 넣는 고침인데, 「(앞 낱말)등」이 글 어딘가에서 따옴표로 정의되어 있으면 참.
fn defined_abbr(text: &[char], (s, e, new): &Edit, whole: &str) -> bool {
    if s != e || new != " " || text.get(*e) != Some(&'등') {
        return false;
    }
    let start = (0..*s)
        .rev()
        .take_while(|&i| is_hangul(text[i]))
        .last()
        .unwrap_or(*s);
    let word: String = text[start..*s]
        .iter()
        .chain(std::iter::once(&'등'))
        .collect();
    // 따옴표 대신 「˝」(창원시 옥외광고물 조례)ㆍ「″」를 쓴 조례도 있다.
    const OPEN: [char; 6] = ['“', '"', '‘', '\'', '˝', '″'];
    const CLOSE: [char; 6] = ['”', '"', '’', '\'', '˝', '″'];
    OPEN.iter().any(|o| {
        CLOSE
            .iter()
            .any(|c| whole.contains(&format!("{o}{word}{c}")))
    })
}

/// 「」 안에 걸친 고침.
fn in_brackets(text: &[char], (s, e, _): &Edit) -> bool {
    let mut open: Option<usize> = None;
    for (i, c) in text.iter().enumerate() {
        match c {
            '「' => open = Some(i),
            '」' => {
                if let Some(o) = open.take()
                    && *s > o
                    && *e <= i
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// 거름을 지난 고침들. `whole`은 조례 전체 글(약칭 정의를 찾는 데 쓴다).
pub fn filtered(c: &Corrector, text: &str, whole: &str) -> Result<Vec<Edit>> {
    let chars: Vec<char> = text.chars().collect();
    Ok(c.edits(text)?
        .into_iter()
        .filter(|e| !in_brackets(&chars, e) && !defined_abbr(&chars, e, whole))
        .collect())
}

/// 고친 곳이 든 낱말과 고친 뒤 낱말: 「지원할수」 → 「지원할 수」.
pub fn word_pair(text: &[char], e: &Edit) -> (String, String) {
    let (_, from, to) = word_span(text, e);
    (from, to)
}

/// `word_pair`에 고친 곳이 든 낱말의 시작 자리(글자 수)를 더한 것.
fn word_span(text: &[char], (s, e, new): &Edit) -> (usize, String, String) {
    let bounds = |t: &[char], a: usize, b: usize| {
        let a = (0..a)
            .rev()
            .take_while(|&i| t[i] != ' ')
            .last()
            .unwrap_or(a);
        let b = b + t[b..].iter().take_while(|c| **c != ' ').count();
        (a, b)
    };
    let (a, b) = bounds(text, *s, *e);
    let fixed = apply(text, &[(*s, *e, new.clone())]);
    let n = new.chars().count();
    // 빈칸을 넣는 고침이면 고친 뒤 낱말은 둘이 된다. 고친 자리 앞뒤 낱말까지 보인다.
    let (fa, _) = bounds(&fixed, *s, *s);
    let fb = s + n + fixed[s + n..].iter().take_while(|c| **c != ' ').count();
    (
        a,
        text[a..b].iter().collect(),
        fixed[fa..fb.max(fa)].iter().collect(),
    )
}

/// 약칭 정의를 찾을 조례 전체 글.
pub fn whole_text(p: &Project) -> String {
    let mut whole = String::new();
    walk(&p.revised.body, &mut |n, _| {
        whole.push_str(&n.text);
        whole.push('\n');
    });
    whole
}

/// 고칠 곳 하나: 칸, 낱말 시작(바이트), 지금 낱말, 고친 낱말.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub id: NodeId,
    pub start: usize,
    pub from: String,
    pub to: String,
}

/// 칸 하나의 고칠 곳. `old`는 그 칸의 현행 글: 현행에도 있던 같은 고침(같은 낱말 → 같은 낱말)은 알리지 않는다.
pub fn check_one(c: &Corrector, n: &Node, old: Option<&str>, whole: &str) -> Result<Vec<Fix>> {
    if n.text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let had: Vec<(String, String)> = match old {
        Some(o) if !o.trim().is_empty() => {
            let oc: Vec<char> = o.chars().collect();
            filtered(c, o, whole)?
                .iter()
                .map(|e| word_pair(&oc, e))
                .collect()
        }
        _ => Vec::new(),
    };
    let chars: Vec<char> = n.text.chars().collect();
    let mut out = Vec::new();
    for e in filtered(c, &n.text, whole)? {
        let (a, from, to) = word_span(&chars, &e);
        if had.contains(&(from.clone(), to.clone())) {
            continue;
        }
        let start = chars[..a].iter().map(|c| c.len_utf8()).sum();
        out.push(Fix {
            id: n.id,
            start,
            from,
            to,
        });
    }
    Ok(out)
}

/// 알림 글.
pub fn message(f: &Fix) -> String {
    format!(
        "「{}」 → 「{}」 맞춤법ㆍ띄어쓰기를 확인해 주세요",
        f.from, f.to
    )
}

/// 고친 칸마다 맞춤법 알림.
pub fn check(c: &Corrector, p: &Project) -> Result<Vec<Finding>> {
    let whole = whole_text(p);
    let mut out = Vec::new();
    for (n, old) in edited(p) {
        out.extend(check_one(c, n, old, &whole)?.iter().map(|f| Finding {
            id: f.id,
            text: message(f),
            basis: None,
            fix: None,
        }));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn abbr_filter() {
        let t = c("광고물등을 표시하려는 자");
        let whole = "옥외광고물 등(이하 “광고물등”이라 한다)을 정한다.\n광고물등을 표시하려는 자";
        assert!(defined_abbr(&t, &(3, 3, " ".into()), whole));
        assert!(
            !defined_abbr(&t, &(3, 3, " ".into()), "광고물등을 표시하려는 자"),
            "정의가 없으면 남긴다"
        );
        assert!(!defined_abbr(&c("지원할수"), &(3, 3, " ".into()), whole));
        assert!(defined_abbr(
            &t,
            &(3, 3, " ".into()),
            "게시시설(이하 ˝광고물등˝이라 한다)"
        ));
    }

    #[test]
    fn bracket_filter() {
        let t = c("「봉화군 공유재산 관리조례」에 따라 지원할수");
        assert!(in_brackets(&t, &(13, 13, " ".into())));
        assert!(!in_brackets(&t, &(24, 24, " ".into())));
    }

    /// 받은 교정기로 고친 칸만 본다. `ORDINANCE_SPELL_DIR=<받은 폴더> cargo test -p ordinance-spell --release live_check -- --ignored`
    #[test]
    #[ignore]
    fn live_check() {
        use ordinance_core::import::text::read_text_file;
        use ordinance_core::model::*;
        let dir = std::env::var("ORDINANCE_SPELL_DIR").expect("ORDINANCE_SPELL_DIR");
        let corr = Corrector::load(std::path::Path::new(&dir)).unwrap();
        let mut id = 1;
        let cur = read_text_file(
            "시험 조례\n제1조(목적) 이 조례는 다음달 부터 지원하는 사항을 정한다.\n제2조(지원) 군수는 예산의 범위에서 지원한다.",
            &mut id,
        );
        let mut rev = cur.clone();
        rev.body[1].text = "군수는 예산의 범위에서 지원할수 있다.".into();
        let p = Project::new(
            WorkKind::Partial,
            LawKind::Local("조례".into()),
            cur.title.clone(),
            cur,
            rev,
            id,
        );
        let f = check(&corr, &p).unwrap();
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(
            f[0].text,
            "「지원할수」 → 「지원할 수」 맞춤법ㆍ띄어쓰기를 확인해 주세요"
        );
    }

    #[test]
    fn pairs() {
        assert_eq!(
            word_pair(&c("군수는 지원할수 있다"), &(7, 7, " ".into())),
            ("지원할수".into(), "지원할 수".into())
        );
        assert_eq!(
            word_pair(&c("다음달 부터"), &(3, 4, String::new())),
            ("다음달 부터".into(), "다음달부터".into())
        );
        assert_eq!(
            word_pair(&c("규정함으로서 정한다"), &(5, 6, "써".into())),
            ("규정함으로서".into(), "규정함으로써".into())
        );
    }
}
