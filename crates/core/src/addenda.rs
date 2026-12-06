//! 새 부칙. `docs/addenda-rules.md`.
//!
//! 시행일 조만 자동으로 만들고, 나머지 조는 「조 추가」로 종류를 골라 견본에서 시작한다.
//! 설계 문서 7절과 다른 점: 조 내용(`Item.body`)은 노드 대신 줄 글로 둔다. 줄마다 한 항이다.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::amend::changes::collect;
use crate::amend::josa;
use crate::amend::locate::{Loc, list};
use crate::amend::{Ctx, Settings};
use crate::label::circled;
use crate::model::{Kind, LawKind, NodeId, Project, WorkKind};

pub const TITLE: &str = "부      칙";
/// 예외 날짜가 이 수 이상이면 호로 나열한다(4.3절, 추론).
pub const ITEMIZE_FROM: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    Day,
    Month,
    Year,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffDate {
    Promulgation,
    After {
        n: u32,
        unit: Unit,
    },
    /// `yyyyMMdd`
    On(String),
    Custom(String),
}

impl EffDate {
    /// 「공포한 날」, 「공포 후 6개월이 경과한 날」, 「2027년 1월 1일」.
    pub fn phrase(&self) -> String {
        match self {
            EffDate::Promulgation => "공포한 날".into(),
            EffDate::After { n, unit } => {
                let u = match unit {
                    Unit::Day => "일",
                    Unit::Month => "개월",
                    Unit::Year => "년",
                };
                format!("공포 후 {n}{u}이 경과한 날")
            }
            EffDate::On(d) if d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()) => {
                let (y, m, dd) = (
                    &d[..4],
                    d[4..6].trim_start_matches('0'),
                    d[6..].trim_start_matches('0'),
                );
                format!("{y}년 {m}월 {dd}일")
            }
            EffDate::On(d) | EffDate::Custom(d) => d.clone(),
        }
    }

    /// 이른 순서. 공포한 날 → 공포 후 n(대략 일수) → 날짜 → 직접 쓰기. 동수 정리용(추론).
    fn order_key(&self) -> (u8, u64, String) {
        match self {
            EffDate::Promulgation => (0, 0, String::new()),
            EffDate::After { n, unit } => {
                let days = match unit {
                    Unit::Day => 1,
                    Unit::Month => 30,
                    Unit::Year => 365,
                };
                (1, *n as u64 * days, String::new())
            }
            EffDate::On(d) => (2, 0, d.clone()),
            EffDate::Custom(s) => (3, 0, s.clone()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manual {
    pub text: String,
    /// 고칠 때의 자동 문장.
    pub based_on: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Effective {
    /// 따로 고르지 않은 노드의 날짜.
    pub default: EffDate,
    /// None = 자동(지정된 노드가 가장 많은 날짜).
    pub main: Option<EffDate>,
    pub per_node: Vec<(NodeId, EffDate)>,
    pub manual: Option<Manual>,
}

impl Default for Effective {
    fn default() -> Self {
        Self {
            default: EffDate::Promulgation,
            main: None,
            per_node: Vec::new(),
            manual: None,
        }
    }
}

/// 3절 순서의 종류.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ItemKind {
    ValidPeriod,
    RepealOther,
    Preparation,
    Application,
    Special,
    Transition,
    AmendOther,
    Relation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: NodeId,
    pub kind: ItemKind,
    pub title: String,
    /// 줄마다 한 항. 본문 조 참조는 `{{ref:노드ID}}`.
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAddendum {
    pub effective: Effective,
    /// 넣은 순서. 보이는 순서는 3절로 계산.
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddendaText {
    pub title: String,
    pub lines: Vec<String>,
    pub warnings: Vec<String>,
}

/// 「이 법」, 「이 영」, 「이 규칙」, 「이 조례」. [기준 p.619], [원본 F-151]
pub fn subject(k: &LawKind) -> String {
    match k {
        LawKind::Statute(n) if n == "법률" || n.is_empty() => "이 법".into(),
        LawKind::Statute(n) if n == "대통령령" => "이 영".into(),
        LawKind::Statute(_) => "이 규칙".into(),
        LawKind::Local(n) | LawKind::AdminRule(n) => {
            format!("이 {}", if n.is_empty() { "규칙" } else { n })
        }
    }
}

/// 「조 추가」 견본. [기준 p.630–724]
pub fn template(kind: ItemKind, law: &LawKind) -> (String, String) {
    let s = subject(law);
    let (title, body) = match kind {
        ItemKind::ValidPeriod => (
            "유효기간",
            format!(
                "{s}{} ○○○○년 ○월 ○일까지 효력을 가진다.",
                josa::eun(&s).unwrap_or("은")
            ),
        ),
        ItemKind::RepealOther => match law {
            LawKind::Local(n) if !n.is_empty() => {
                return (
                    format!("다른 {n}의 폐지"),
                    format!("「○○ {n}」{} 폐지한다.", josa::eun(n).unwrap_or("은")),
                );
            }
            _ => ("다른 법률의 폐지", "○○법을 폐지한다.".to_string()),
        },
        ItemKind::Preparation => ("시행 준비행위", String::new()),
        ItemKind::Application => (
            "○○에 관한 적용례",
            format!("제○조의 개정규정은 {s} 시행 이후 ∼하는 경우부터 적용한다."),
        ),
        ItemKind::Special => (
            "○○에 관한 특례",
            format!("∼은 {s} 시행일부터 ∼까지는 제○조의 개정규정에도 불구하고 ∼할 수 있다."),
        ),
        ItemKind::Transition => (
            "○○에 관한 경과조치",
            format!(
                "{s} 시행 당시 종전의 규정에 따라 ∼한 것은 제○조의 개정규정에도 불구하고 종전의 규정에 따른다."
            ),
        ),
        ItemKind::AmendOther => match law {
            LawKind::Local(n) if !n.is_empty() => {
                return (format!("다른 {n}의 개정"), String::new());
            }
            _ => ("다른 법률의 개정", String::new()),
        },
        ItemKind::Relation => (
            "다른 법령과의 관계",
            format!(
                "{s} 시행 당시 다른 법령에서 종전의 「○○법」 또는 그 규정을 인용한 경우 {s} 또는 {s}의 해당 조항을 인용한 것으로 본다."
            ),
        ),
    };
    (title.to_string(), body)
}

/// 조 추가: 견본으로 채운 새 조.
pub fn add_item(p: &Project, kind: ItemKind) -> (Project, NodeId) {
    let mut out = p.clone();
    let id = out.next_id;
    out.next_id += 1;
    let (title, body) = template(kind, &p.meta.law_kind);
    out.addendum.items.push(Item {
        id,
        kind,
        title,
        body,
    });
    (out, id)
}

pub fn set_item(p: &Project, id: NodeId, title: &str, body: &str) -> Option<Project> {
    let mut out = p.clone();
    let it = out.addendum.items.iter_mut().find(|i| i.id == id)?;
    it.title = title.to_string();
    it.body = body.to_string();
    Some(out)
}

pub fn remove_item(p: &Project, id: NodeId) -> Option<Project> {
    let mut out = p.clone();
    let i = out.addendum.items.iter().position(|x| x.id == id)?;
    out.addendum.items.remove(i);
    Some(out)
}

/// 노드 날짜 지정(None이면 지정 해제). 원칙 날짜와 같은 지정은 원칙에 합친다(4.5절).
pub fn set_node_date(p: &Project, id: NodeId, date: Option<EffDate>) -> Project {
    let mut out = p.clone();
    let e = &mut out.addendum.effective;
    e.per_node.retain(|(n, _)| *n != id);
    if let Some(d) = date
        && e.main.as_ref() != Some(&d)
    {
        e.per_node.push((id, d));
    }
    out
}

struct Gen<'c, 'a> {
    ctx: &'c Ctx<'a>,
    warnings: Vec<String>,
}

impl Gen<'_, '_> {
    fn assigned(&self) -> HashMap<NodeId, &EffDate> {
        self.ctx
            .p
            .addendum
            .effective
            .per_node
            .iter()
            .map(|(n, d)| (*n, d))
            .collect()
    }

    /// 노드의 날짜: 자신 → 조상 지정 → 기본.
    fn date_of(&self, id: NodeId, a: &HashMap<NodeId, &EffDate>) -> EffDate {
        let mut at = Some(id);
        while let Some(i) = at {
            if let Some(d) = a.get(&i) {
                return (*d).clone();
            }
            at = self.ctx.rev.get(&i).and_then(|e| e.parent);
        }
        self.ctx.p.addendum.effective.default.clone()
    }

    /// 날짜를 붙일 단위: 바뀐 조 하나하나. 조 안 바뀐 줄 날짜가 갈리면 그 줄들.
    fn units(&self) -> Vec<(NodeId, EffDate)> {
        let ctx = self.ctx;
        let a = self.assigned();
        let mut by_jo: Vec<(NodeId, Vec<NodeId>)> = Vec::new();
        let full_body = matches!(ctx.p.meta.work_kind, WorkKind::Enactment | WorkKind::Full);
        let targets: Vec<NodeId> = if full_body {
            let mut v = Vec::new();
            crate::model::walk(&ctx.p.revised.body, &mut |n, _| {
                if n.kind == Kind::Jo && !n.deleted {
                    v.push(n.id)
                }
            });
            v
        } else {
            collect(ctx).items.iter().map(|i| i.id).collect()
        };
        for id in targets {
            let Some(jo) = ctx.jo_of(id) else { continue };
            match by_jo.iter_mut().find(|(j, _)| *j == jo) {
                Some((_, v)) => v.push(id),
                None => by_jo.push((jo, vec![id])),
            }
        }
        let mut out = Vec::new();
        for (jo, ids) in by_jo {
            let dates: Vec<EffDate> = ids.iter().map(|&i| self.date_of(i, &a)).collect();
            if dates.iter().all(|d| *d == dates[0]) {
                out.push((jo, dates[0].clone()));
            } else {
                out.extend(ids.into_iter().zip(dates));
            }
        }
        // 개정 후 번호 순서
        out.sort_by_key(|(id, _)| ctx.order.get(id).copied());
        out
    }

    fn refer(&self, ids: &[NodeId]) -> String {
        let locs: Vec<Loc> = ids
            .iter()
            .map(|&i| Loc::plain(self.ctx.loc_rev(i)))
            .collect();
        // 부칙 나열은 마지막 앞 「및」, 부터~까지로 줄이지 않는다(4.3절)
        list(&locs, usize::MAX, None)
    }

    fn auto_sentence(&mut self) -> Vec<String> {
        let ctx = self.ctx;
        let units = self.units();
        let e = &ctx.p.addendum.effective;
        let main = e.main.clone().unwrap_or_else(|| {
            let mut counts: Vec<(EffDate, usize)> = Vec::new();
            for (_, d) in &units {
                match counts.iter_mut().find(|(x, _)| x == d) {
                    Some((_, c)) => *c += 1,
                    None => counts.push((d.clone(), 1)),
                }
            }
            counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.order_key().cmp(&b.0.order_key())));
            counts
                .first()
                .map(|c| c.0.clone())
                .unwrap_or_else(|| e.default.clone())
        });
        let s = subject(&ctx.p.meta.law_kind);
        let eun = josa::eun(&s).unwrap_or("은");
        let head = format!("{s}{eun} {}부터 시행한다.", main.phrase());
        let mut groups: Vec<(EffDate, Vec<NodeId>)> = Vec::new();
        for (id, d) in units.into_iter().filter(|(_, d)| *d != main) {
            match groups.iter_mut().find(|(x, _)| *x == d) {
                Some((_, v)) => v.push(id),
                None => groups.push((d, vec![id])),
            }
        }
        groups.sort_by_key(|(d, _)| d.order_key());
        let full_body = matches!(ctx.p.meta.work_kind, WorkKind::Enactment | WorkKind::Full);
        let name = |g: &Self, ids: &[NodeId]| {
            let r = g.refer(ids);
            if full_body {
                let j = josa::eun(&r).unwrap_or("은");
                format!("{r}{j}")
            } else {
                format!("{r}의 개정규정은")
            }
        };
        match groups.len() {
            0 => vec![head],
            n if n < ITEMIZE_FROM => {
                let (d, ids) = &groups[0];
                vec![format!(
                    "{head} 다만, {} {}부터 시행한다.",
                    name(self, ids),
                    d.phrase()
                )]
            }
            _ => {
                let mut out = vec![format!(
                    "{head} 다만, 다음 각 호의 사항은 각 호의 구분에 따른 날부터 시행한다."
                )];
                for (i, (d, ids)) in groups.iter().enumerate() {
                    let r = name(self, ids);
                    let r = r
                        .strip_suffix('은')
                        .or(r.strip_suffix('는'))
                        .unwrap_or(&r)
                        .to_string();
                    out.push(format!("{}. {r}: {}", i + 1, d.phrase()));
                }
                out
            }
        }
    }

    /// `{{ref:ID}}`를 개정 후 번호로.
    fn resolve(&mut self, text: &str, order: &[&Item]) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(i) = rest.find("{{ref:") {
            out.push_str(&rest[..i]);
            let after = &rest[i + 6..];
            let Some(j) = after.find("}}") else {
                out.push_str(&rest[i..]);
                return out;
            };
            let id: Option<NodeId> = after[..j].parse().ok();
            let in_addendum = id.and_then(|id| order.iter().position(|x| x.id == id));
            let s = match (id, in_addendum) {
                (Some(id), _) if self.ctx.rev.contains_key(&id) => self.refer(&[id]),
                (_, Some(k)) => format!("부칙 제{}조", k + 2),
                _ => {
                    self.warnings
                        .push("가리키던 조가 없어졌습니다. 부칙 글을 확인하세요".into());
                    "제○조".into()
                }
            };
            out.push_str(&s);
            rest = &after[j + 2..];
        }
        out.push_str(rest);
        out
    }

    /// 조 정렬 열쇠: 종류 → 법 전체 조 먼저 → 가리키는 본문 조 개정 후 순서 → 넣은 순서.
    fn sort_key(&self, it: &Item, idx: usize) -> (ItemKind, Option<usize>, usize) {
        let first_ref = it
            .body
            .split("{{ref:")
            .skip(1)
            .filter_map(|s| s.split("}}").next()?.parse::<NodeId>().ok())
            .filter_map(|id| self.ctx.order.get(&id).copied())
            .min();
        (it.kind, first_ref, idx)
    }
}

/// 새 부칙 글. `today`(yyyyMMdd)보다 앞선 날짜는 알린다.
pub fn generate(p: &Project, s: &Settings, today: &str) -> AddendaText {
    let ctx = Ctx::new(p, s);
    let mut g = Gen {
        ctx: &ctx,
        warnings: Vec::new(),
    };
    let auto = g.auto_sentence();
    let e = &p.addendum.effective;
    let effective: Vec<String> = match &e.manual {
        Some(m) => {
            if m.based_on != auto.join("\n") {
                g.warnings
                    .push("자동 문장이 바뀌었습니다. 직접 고친 문장을 확인하세요".into());
            }
            m.text.lines().map(String::from).collect()
        }
        None => auto,
    };
    for d in e
        .per_node
        .iter()
        .map(|(_, d)| d)
        .chain(e.main.iter())
        .chain(std::iter::once(&e.default))
    {
        if let EffDate::On(x) = d
            && x.as_str() < today
        {
            g.warnings
                .push(format!("시행일 {}이 오늘보다 앞섭니다", d.phrase()));
        }
    }
    if p.meta.work_kind == WorkKind::Repeal {
        return AddendaText {
            title: TITLE.into(),
            lines: effective,
            warnings: g.warnings,
        };
    }
    let mut order: Vec<(usize, &Item)> = p.addendum.items.iter().enumerate().collect();
    order.sort_by_key(|(i, it)| g.sort_key(it, *i));
    let order: Vec<&Item> = order.into_iter().map(|(_, it)| it).collect();
    if order.is_empty() {
        // 조가 하나면 「제1조(시행일)」 없이 문장만 [기준 p.617]
        return AddendaText {
            title: TITLE.into(),
            lines: effective,
            warnings: g.warnings,
        };
    }
    let mut lines = Vec::new();
    let mut eff = effective.into_iter();
    lines.push(format!("제1조(시행일) {}", eff.next().unwrap_or_default()));
    lines.extend(eff);
    for (k, it) in order.iter().enumerate() {
        if has_unlinked(&it.body) {
            g.warnings.push(format!(
                "부칙 제{}조에 연결되지 않은 조 번호가 있습니다",
                k + 2
            ));
        }
        let body = g.resolve(&it.body, &order);
        let paras: Vec<&str> = body.lines().filter(|l| !l.trim().is_empty()).collect();
        let head = format!("제{}조({})", k + 2, it.title);
        if it.kind == ItemKind::AmendOther && paras.iter().any(|l| crate::other_law::is_lead(l)) {
            lines.extend(amend_other_lines(&head, &paras));
            continue;
        }
        match paras.as_slice() {
            [] => lines.push(head),
            [one] => lines.push(format!("{head} {one}")),
            many => {
                for (i, para) in many.iter().enumerate() {
                    let l = format!("{} {para}", circled(i as u32 + 1));
                    lines.push(if i == 0 { format!("{head} {l}") } else { l });
                }
            }
        }
    }
    AddendaText {
        title: TITLE.into(),
        lines,
        warnings: g.warnings,
    }
}

/// 다른 조례의 개정: 「… 일부를 다음과 같이 개정한다.」 줄만 항이 되고 개정 문장은 그 아래 줄로 잇는다.
/// 고치는 조례가 하나면 항 번호를 달지 않는다[기준 p.722 입법례].
fn amend_other_lines(head: &str, paras: &[&str]) -> Vec<String> {
    let leads = paras
        .iter()
        .filter(|l| crate::other_law::is_lead(l))
        .count();
    let mut k = 0;
    paras
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let l = if crate::other_law::is_lead(l) && leads > 1 {
                k += 1;
                format!("{} {l}", circled(k))
            } else {
                l.to_string()
            };
            if i == 0 { format!("{head} {l}") } else { l }
        })
        .collect()
}

/// 손으로 친 「제3조」(숫자 조 번호)가 남았는가. 견본의 「제○조」는 채울 자리라 보지 않는다(6절).
fn has_unlinked(body: &str) -> bool {
    static RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"제\d+조").unwrap());
    let without_refs = body
        .split("{{ref:")
        .enumerate()
        .map(|(i, s)| {
            if i == 0 {
                s
            } else {
                s.split_once("}}").map_or("", |x| x.1)
            }
        })
        .collect::<String>();
    RE.is_match(&without_refs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::text::parse_lines;
    use crate::model::*;
    use crate::ops;

    #[test]
    fn date_phrase_needs_digits() {
        assert_eq!(EffDate::On("20270101".into()).phrase(), "2027년 1월 1일");
        // 손으로 고친 작업 파일에 숫자 아닌 8바이트가 들어 있어도 멈추지 않는다.
        assert_eq!(EffDate::On("가나ab".into()).phrase(), "가나ab");
    }

    fn law() -> Project {
        let src = "제1조(목적) 가는 나이다.\n제2조(정의) 다는 라이다.\n제3조(등록) 마는 바이다.\n제4조(점검) 사는 아이다.\n제5조(보고) 자는 차이다.";
        let mut next = 1;
        let body = parse_lines(src.lines(), &mut next);
        let doc = Doc {
            title: "시험법".into(),
            body,
            ..Default::default()
        };
        Project::new(
            WorkKind::Partial,
            LawKind::Statute("법률".into()),
            "시험법".into(),
            doc.clone(),
            doc,
            next,
        )
    }

    fn jo(p: &Project, n: u32) -> NodeId {
        p.current
            .body
            .iter()
            .find(|x| x.number.map(|v| v.main) == Some(n))
            .unwrap()
            .id
    }

    /// 제2·3·4·5조 글을 고치고 제3조 뒤에 새 조.
    fn changed() -> (Project, NodeId) {
        let mut p = law();
        for n in [2, 3, 4, 5] {
            let h = find(&p.revised.body, jo(&p, n)).unwrap().children[0].id;
            p = ops::set_text(&p, h, "바뀐 글이다.").unwrap();
        }
        let (p, new) = ops::insert_after(&p, jo(&p, 3), Kind::Jo).unwrap();
        (p, new)
    }

    fn six_months() -> EffDate {
        EffDate::After {
            n: 6,
            unit: Unit::Month,
        }
    }

    fn make(p: &Project) -> AddendaText {
        generate(p, &Settings::default(), "20260101")
    }

    #[test]
    fn single_date_is_one_sentence() {
        let (mut p, _) = changed();
        p.addendum.effective.default = six_months();
        let a = make(&p);
        assert_eq!(a.title, "부      칙");
        assert_eq!(a.lines, ["이 법은 공포 후 6개월이 경과한 날부터 시행한다."]);
    }

    #[test]
    fn one_exception_in_proviso() {
        let (mut p, new) = changed();
        p.addendum.effective.default = six_months();
        let p = set_node_date(&p, new, Some(EffDate::Promulgation));
        assert_eq!(
            make(&p).lines,
            [
                "이 법은 공포 후 6개월이 경과한 날부터 시행한다. 다만, 제3조의2의 개정규정은 공포한 날부터 시행한다."
            ]
        );
    }

    #[test]
    fn main_date_is_majority_and_lists_with_and() {
        // 기본은 공포한 날이지만 다섯 조 중 셋이 6개월 → 원칙은 6개월
        let (mut p, _) = changed();
        for n in [3, 4, 5] {
            p = set_node_date(&p, jo(&p, n), Some(six_months()));
        }
        assert_eq!(
            make(&p).lines,
            [
                "이 법은 공포 후 6개월이 경과한 날부터 시행한다. 다만, 제2조 및 제3조의2의 개정규정은 공포한 날부터 시행한다."
            ]
        );
    }

    #[test]
    fn two_exception_dates_become_items() {
        let (mut p, new) = changed();
        p.addendum.effective.default = six_months();
        let p = set_node_date(&p, new, Some(EffDate::Promulgation));
        let p = set_node_date(&p, jo(&p, 5), Some(EffDate::On("20270101".into())));
        assert_eq!(
            make(&p).lines,
            [
                "이 법은 공포 후 6개월이 경과한 날부터 시행한다. 다만, 다음 각 호의 사항은 각 호의 구분에 따른 날부터 시행한다.",
                "1. 제3조의2의 개정규정: 공포한 날",
                "2. 제5조의 개정규정: 2027년 1월 1일",
            ]
        );
    }

    #[test]
    fn items_sorted_by_kind_with_refs() {
        let (p, new) = changed();
        let (p, tr) = add_item(&p, ItemKind::Transition);
        let (p, ap) = add_item(&p, ItemKind::Application);
        let p = set_item(
            &p,
            ap,
            "등록에 관한 적용례",
            &format!("{{{{ref:{new}}}}}의 개정규정은 이 법 시행 이후 등록하는 경우부터 적용한다."),
        )
        .unwrap();
        let a = make(&p);
        assert_eq!(a.lines[0], "제1조(시행일) 이 법은 공포한 날부터 시행한다.");
        assert_eq!(
            a.lines[1],
            "제2조(등록에 관한 적용례) 제3조의2의 개정규정은 이 법 시행 이후 등록하는 경우부터 적용한다."
        );
        assert!(
            a.lines[2].starts_with("제3조(○○에 관한 경과조치) 이 법 시행 당시 종전의 규정에 따라"),
            "{}",
            a.lines[2]
        );
        assert!(a.warnings.is_empty(), "{:?}", a.warnings);
        let _ = tr;
    }

    #[test]
    fn checks() {
        let (p, _) = changed();
        let (p, it) = add_item(&p, ItemKind::Transition);
        let p = set_item(&p, it, "경과조치", "제3조에 따라 한 것은 종전에 따른다.").unwrap();
        let mut p = set_node_date(&p, jo(&p, 2), Some(EffDate::On("20250101".into())));
        let w = make(&p).warnings;
        assert!(w.iter().any(|x| x.contains("연결되지 않은")), "{w:?}");
        assert!(w.iter().any(|x| x.contains("앞섭니다")), "{w:?}");
        p.addendum.effective.manual = Some(Manual {
            text: "직접 쓴 문장.".into(),
            based_on: "옛 자동 문장".into(),
        });
        let a = make(&p);
        assert_eq!(a.lines[0], "제1조(시행일) 직접 쓴 문장.");
        assert!(
            a.warnings
                .iter()
                .any(|x| x.contains("자동 문장이 바뀌었습니다"))
        );
    }

    #[test]
    fn subjects() {
        assert_eq!(subject(&LawKind::Statute("대통령령".into())), "이 영");
        assert_eq!(subject(&LawKind::Statute("행정안전부령".into())), "이 규칙");
        assert_eq!(subject(&LawKind::Local("조례".into())), "이 조례");
        assert_eq!(subject(&LawKind::AdminRule("고시".into())), "이 고시");
    }

    #[test]
    fn repeal_other_by_kind() {
        // [기준 p.792] 법률 규정례
        assert_eq!(
            template(ItemKind::RepealOther, &LawKind::Statute("법률".into())),
            ("다른 법률의 폐지".into(), "○○법을 폐지한다.".into())
        );
        // 조례 견본(봉화군): 「제2조(다른 조례의 폐지) …「봉화군 공립어린이집 운영조례」는 폐지한다.」
        assert_eq!(
            template(ItemKind::RepealOther, &LawKind::Local("조례".into())),
            ("다른 조례의 폐지".into(), "「○○ 조례」는 폐지한다.".into())
        );
        assert_eq!(
            template(ItemKind::RepealOther, &LawKind::Local("규칙".into())),
            ("다른 규칙의 폐지".into(), "「○○ 규칙」은 폐지한다.".into())
        );
        assert_eq!(
            template(ItemKind::AmendOther, &LawKind::Local("조례".into())).0,
            "다른 조례의 개정"
        );
    }
}
