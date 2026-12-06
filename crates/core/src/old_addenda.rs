//! 예전 부칙 고치기. [기준 p.767–768], [길라잡이 p.379]: 부칙이 아니라 본칙 개정문에서 고치고,
//! 고칠 조 앞에 「부칙」을 붙이며, 일부개정 부칙은 공포번호와 그 일부개정 조례 이름을 함께 쓴다.
//! 대비표도 만든다[기준 각주 695, 길라잡이 각주 287].
//!
//! 부칙 하나를 본문 자리에 놓은 작업(`view`)으로 본문 규칙(개정문ㆍ대비표ㆍ편집 조작)을 그대로 쓴다.

use crate::model::{Addendum, Doc, LawKind, NodeId, Project, find};

/// 「부칙 <제1966호, 2013. 12. 26.>」(국가법령정보센터 꼴).
pub fn header(a: &Addendum) -> String {
    match &a.header {
        Some(h) if !h.promulgation_no.is_empty() || !h.promulgation_date.is_empty() => {
            let parts: Vec<String> = [
                h.promulgation_no.clone(),
                crate::date::dotted(&h.promulgation_date),
            ]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect();
            format!("부칙 <{}>", parts.join(", "))
        }
        _ => "부칙".into(),
    }
}

/// 개정문에서 그 부칙을 가리키는 말. 사람이 고쳐 둔 말이 있으면 그 말.
/// 맨 앞 부칙(제정)은 「부칙」, 그 뒤는 「조례 제2095호 ○○ 조례 일부개정조례 부칙」.
pub fn label(p: &Project, id: NodeId) -> String {
    match p
        .choices
        .addendum_labels
        .get(&id)
        .filter(|l| !l.trim().is_empty())
    {
        Some(l) => l.trim().to_string(),
        None => auto_label(p, id),
    }
}

/// 프로그램이 정하는 말(사람이 고친 말 무시).
/// 맨 앞 부칙(제정)은 「부칙」, 그 뒤는 「조례 제2095호 ○○ 조례 일부개정조례 부칙」.
/// 전에 고친 적이 있는 부칙은 「조례 제1966호 ○○ 조례 부칙(조례 제2155호 ○○ 조례 일부개정조례에 의하여 개정된 내용을 포함한다)」
/// [기준 p.768 5), 길라잡이 p.380].
pub fn auto_label(p: &Project, id: NodeId) -> String {
    let Some(i) = p.current.addenda.iter().position(|a| a.id == id) else {
        return "부칙".into();
    };
    let a = p.current.addenda.get(i);
    let no = |a: Option<&Addendum>| {
        a.and_then(|a| a.header.as_ref())
            .map(|h| h.promulgation_no.clone())
            .unwrap_or_default()
    };
    let first = i == 0;
    let by = a.and_then(|a| amended_by(p, a)).map(|b| {
        format!(
            "{}에 의하여 개정된 내용을 포함한다",
            made_name(p, &no(Some(b)))
        )
    });
    if no(a).is_empty() || (first && by.is_none()) {
        return "부칙".into();
    }
    let name = if first {
        format!("{} {} {}", kind_word(p).0, no(a), law_name(p))
    } else {
        made_name(p, &no(a))
    };
    match by {
        Some(by) => format!("{name} 부칙({by})"),
        None => format!("{name} 부칙"),
    }
}

/// (종류 말, 일부개정 꼬리): 조례는 (조례, 조례), 법률은 (법률, 법률), 대통령령 등은 (대통령령, 령).
fn kind_word(p: &Project) -> (String, String) {
    match &p.meta.law_kind {
        LawKind::Local(k) | LawKind::AdminRule(k) => {
            let k = if k.is_empty() { "조례" } else { k.as_str() };
            (k.to_string(), k.to_string())
        }
        LawKind::Statute(k) if k == "법률" || k.is_empty() => ("법률".into(), "법률".into()),
        LawKind::Statute(k) => (k.clone(), "령".into()),
    }
}

fn law_name(p: &Project) -> String {
    [&p.meta.law_name, &p.current.title]
        .into_iter()
        .find(|t| !t.is_empty())
        .cloned()
        .unwrap_or_default()
}

/// 「조례 제2095호 ○○ 조례 일부개정조례」.
fn made_name(p: &Project, no: &str) -> String {
    let (kind, made) = kind_word(p);
    format!("{kind} {no} {} 일부개정{made}", law_name(p))
}

/// 부칙 `a`를 마지막으로 고친 이 조례의 일부개정 부칙. 부칙 글 끝 「<개정 2016. 12. 21.>」의 가장 늦은 날짜로 찾는다.
/// 다른 조례가 고쳤으면(그날 부칙이 없으면) 없음 — 화면에서 사람이 고친다.
fn amended_by<'a>(p: &'a Project, a: &Addendum) -> Option<&'a Addendum> {
    static DATE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(\d{4})\s*\.\s*(\d{1,2})\s*\.\s*(\d{1,2})").expect("날짜 검사식")
    });
    let mut last: Option<String> = None;
    crate::model::walk(&a.body, &mut |n, _| {
        // 다른 조례가 고친 표시(「타법개정」)와 시행일(「시행 2017. 1. 1.」)은 뺀다.
        let ours = |h: &&String| {
            !h.contains("타법") && ["개정", "신설", "삭제"].iter().any(|w| h.contains(w))
        };
        for part in n
            .history
            .iter()
            .filter(ours)
            .flat_map(|h| h.split(','))
            .filter(|x| !x.contains("시행"))
        {
            for c in DATE.captures_iter(part) {
                let d = format!("{}{:0>2}{:0>2}", &c[1], &c[2], &c[3]);
                if last.as_ref().is_none_or(|l| &d > l) {
                    last = Some(d);
                }
            }
        }
    });
    let last = last?;
    p.current.addenda.iter().find(|b| {
        b.id != a.id
            && b.header
                .as_ref()
                .is_some_and(|h| h.promulgation_date == last && !h.promulgation_no.is_empty())
    })
}

/// 부칙 `id` 하나를 본문 자리에 놓은 작업. 다른 것(이름ㆍ별표ㆍ새 부칙ㆍ일괄 바꾸기)은 비운다.
pub fn view(p: &Project, id: NodeId) -> Option<Project> {
    let rev = p.revised.addenda.iter().find(|a| a.id == id)?;
    let cur = p.current.addenda.iter().find(|a| a.id == id)?;
    let mut q = p.clone();
    let doc = |body: &[crate::model::Node]| Doc {
        title: p.current.title.clone(),
        body: body.to_vec(),
        ..Default::default()
    };
    q.current = doc(&cur.body);
    q.revised = doc(&rev.body);
    q.choices.bulk.clear();
    q.addendum = Default::default();
    Some(q)
}

/// 바뀐 예전 부칙들(현행 순서)과 그 작업.
pub fn changed(p: &Project) -> Vec<(&Addendum, Project)> {
    if p.meta.work_kind != crate::model::WorkKind::Partial {
        return Vec::new();
    }
    p.current
        .addenda
        .iter()
        .filter(|c| {
            p.revised
                .addenda
                .iter()
                .any(|r| r.id == c.id && r.body != c.body)
        })
        .filter_map(|c| Some((c, view(p, c.id)?)))
        .collect()
}

/// 노드 `id`가 든 예전 부칙.
pub fn holder(p: &Project, id: NodeId) -> Option<NodeId> {
    p.revised
        .addenda
        .iter()
        .find(|a| find(&a.body, id).is_some())
        .map(|a| a.id)
}

/// `view`로 고친 작업을 원래 작업의 부칙 자리에 돌려 넣는다.
pub fn put_back(p: &Project, id: NodeId, q: &Project) -> Project {
    let mut out = p.clone();
    if let Some(a) = out.revised.addenda.iter_mut().find(|a| a.id == id) {
        a.body = q.revised.body.clone();
    }
    out.next_id = out.next_id.max(q.next_id);
    out.choices.rewrite = q.choices.rewrite.clone();
    out
}
