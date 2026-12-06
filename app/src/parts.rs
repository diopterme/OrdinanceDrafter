//! 본문 밖 자리의 고치기: 부칙(③ 1~3), 별표ㆍ서식 이름ㆍ번호(③ 4), 제안이유ㆍ주요내용(③ 6~7).
//! 파일을 다루는 별표 일(바꾸기ㆍ한글로 열기)은 `session`에 있다.

use ordinance_core::addenda::{self, EffDate, ItemKind, Unit};
use ordinance_core::label::{hangul_order, label};
use ordinance_core::model::*;
use ordinance_core::numbering::revised_numbers;
use ordinance_core::status::{Change, statuses};
use ordinance_core::{notice, ops};
use serde_json::{Value, json};

pub const ITEM_KINDS: [(ItemKind, &str); 8] = [
    (ItemKind::ValidPeriod, "ValidPeriod"),
    (ItemKind::RepealOther, "RepealOther"),
    (ItemKind::Preparation, "Preparation"),
    (ItemKind::Application, "Application"),
    (ItemKind::Special, "Special"),
    (ItemKind::Transition, "Transition"),
    (ItemKind::AmendOther, "AmendOther"),
    (ItemKind::Relation, "Relation"),
];

pub fn item_kind_name(k: ItemKind) -> &'static str {
    ITEM_KINDS
        .iter()
        .find(|(x, _)| *x == k)
        .map_or("", |(_, n)| n)
}

fn item_kind(s: &str) -> Option<ItemKind> {
    ITEM_KINDS.iter().find(|(_, n)| *n == s).map(|(k, _)| *k)
}

pub fn annex_kind_name(k: AnnexKind) -> &'static str {
    match k {
        AnnexKind::Byeolpyo => "Byeolpyo",
        AnnexKind::Seosik => "Seosik",
        AnnexKind::Byeolji => "Byeolji",
    }
}

pub fn annex_kind(s: &str) -> Option<AnnexKind> {
    match s {
        "Byeolpyo" => Some(AnnexKind::Byeolpyo),
        "Seosik" => Some(AnnexKind::Seosik),
        "Byeolji" => Some(AnnexKind::Byeolji),
        _ => None,
    }
}

/// 화면 값 {k:"prom"} | {k:"after", n, unit:"Day|Month|Year"} | {k:"on", d:"yyyyMMdd"}.
pub fn eff_date(v: &Value) -> Result<EffDate, String> {
    let k = v.get("k").and_then(Value::as_str).unwrap_or("");
    match k {
        "prom" => Ok(EffDate::Promulgation),
        "after" => {
            let n = v
                .get("n")
                .and_then(Value::as_u64)
                .filter(|n| (1..=99).contains(n))
                .ok_or("기간은 1부터 99까지 적어 주세요")? as u32;
            let unit = match v.get("unit").and_then(Value::as_str) {
                Some("Day") => Unit::Day,
                Some("Year") => Unit::Year,
                _ => Unit::Month,
            };
            Ok(EffDate::After { n, unit })
        }
        "on" => {
            let d = v.get("d").and_then(Value::as_str).unwrap_or("");
            if d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()) {
                Ok(EffDate::On(d.to_string()))
            } else {
                Err("날짜를 골라 주세요".into())
            }
        }
        _ => Err("시행일 종류를 골라 주세요".into()),
    }
}

pub fn eff_json(d: &EffDate) -> Value {
    match d {
        EffDate::Promulgation => json!({ "k": "prom", "say": d.phrase() }),
        EffDate::After { n, unit } => {
            let u = match unit {
                Unit::Day => "Day",
                Unit::Month => "Month",
                Unit::Year => "Year",
            };
            json!({ "k": "after", "n": n, "unit": u, "say": d.phrase() })
        }
        EffDate::On(x) => json!({ "k": "on", "d": x, "say": d.phrase() }),
        EffDate::Custom(x) => json!({ "k": "custom", "d": x, "say": d.phrase() }),
    }
}

fn str_arg<'a>(a: &'a Value, k: &str) -> &'a str {
    a.get(k).and_then(Value::as_str).unwrap_or("")
}

fn id_arg(a: &Value) -> Result<NodeId, String> {
    a.get("id")
        .and_then(Value::as_u64)
        .map(|v| v as NodeId)
        .ok_or_else(|| "고를 칸이 없습니다".into())
}

/// 고친 작업(없으면 「할 수 없음」)과 새로 생긴 칸.
pub type Edited = Result<Outcome, String>;
type Outcome = (Option<Project>, Option<NodeId>);

/// 이 모듈 명령이면 Some. 안의 Ok(None)은 「할 수 없음」, focus는 새로 생긴 칸.
pub fn edit(p: &Project, cmd: &str, a: &Value) -> Option<Edited> {
    // 이 모듈 명령이 아니면 Ok(None).
    let r = (|| -> Result<Option<Outcome>, String> {
        Ok(Some(match cmd {
            "eff_default" => {
                let mut out = p.clone();
                out.addendum.effective.default = eff_date(&a["date"])?;
                (Some(out), None)
            }
            "eff_node" => {
                let d = if a["date"].is_null() {
                    None
                } else {
                    Some(eff_date(&a["date"])?)
                };
                (Some(addenda::set_node_date(p, id_arg(a)?, d)), None)
            }
            "item_add" => {
                let k = item_kind(str_arg(a, "kind")).ok_or("모르는 조 종류입니다")?;
                let (out, nid) = addenda::add_item(p, k);
                (Some(out), Some(nid))
            }
            "item_set" => (
                addenda::set_item(p, id_arg(a)?, str_arg(a, "title"), str_arg(a, "body")),
                None,
            ),
            "item_remove" => (addenda::remove_item(p, id_arg(a)?), None),
            "proposal" => {
                let mut out = p.clone();
                if let Some(r) = a.get("reason").and_then(Value::as_str) {
                    out.proposal.reason = r.to_string();
                }
                if let Some(m) = a.get("points").and_then(Value::as_str) {
                    out.proposal.main_points = m.to_string();
                }
                (Some(out), None)
            }
            "draft_points" => {
                let mut out = p.clone();
                out.proposal.main_points = points_draft(p).join("\n");
                (Some(out), None)
            }
            "annex_set" => {
                let k = annex_kind(str_arg(a, "kind")).ok_or("별표인지 서식인지 골라 주세요")?;
                let num = |k: &str| a.get(k).and_then(Value::as_u64).unwrap_or(0) as u32;
                (
                    ops::set_annex(
                        p,
                        id_arg(a)?,
                        k,
                        Num::new(num("main"), num("branch")),
                        str_arg(a, "title"),
                    ),
                    None,
                )
            }
            "ease_fix" => {
                let start = a
                    .get("start")
                    .and_then(Value::as_u64)
                    .ok_or("값 「start」가 없습니다")? as usize;
                let exact = a.get("exact").and_then(Value::as_bool).unwrap_or(false);
                let fix = if exact {
                    ordinance_core::check::ease::apply_exact
                } else {
                    ordinance_core::check::ease::apply
                };
                let fixed = fix(p, id_arg(a)?, start, str_arg(a, "found"), str_arg(a, "to"));
                (
                    Some(fixed.ok_or("그사이 글이 바뀌었습니다. 다시 검사해 주세요")?),
                    None,
                )
            }
            // 검토 목록의 법령 이름 바꾸기: 같은 조의 칸들을 되돌리기 한 번으로.
            "fix_many" => {
                let ids: Vec<NodeId> = a
                    .get("ids")
                    .and_then(Value::as_array)
                    .map(|v| {
                        v.iter()
                            .filter_map(Value::as_u64)
                            .map(|x| x as NodeId)
                            .collect()
                    })
                    .unwrap_or_default();
                let fixed = ordinance_core::check::replace_in(
                    p,
                    &ids,
                    str_arg(a, "found"),
                    str_arg(a, "to"),
                );
                (
                    Some(fixed.ok_or("그사이 글이 바뀌었습니다. 다시 검사해 주세요")?),
                    None,
                )
            }
            "annex_delete" => (ops::delete_annex(p, id_arg(a)?), None),
            "annex_restore" => {
                let i = id_arg(a)?;
                let mut out = p.clone();
                let cur = p
                    .current
                    .annexes
                    .iter()
                    .find(|x| x.id == i)
                    .cloned()
                    .ok_or("현행에 없던 별표라 되살릴 것이 없습니다")?;
                let slot = out
                    .revised
                    .annexes
                    .iter_mut()
                    .find(|x| x.id == i)
                    .ok_or("별표를 찾지 못했습니다")?;
                *slot = cur;
                (Some(out), None)
            }
            _ => return Ok(None),
        }))
    })();
    r.transpose()
}

/// 주요내용 초안(③ 7번). 제정ㆍ전부개정은 장ㆍ조마다, 일부개정은 바뀐 조만, 폐지는 한 줄.
pub fn points_draft(p: &Project) -> Vec<String> {
    match p.meta.work_kind {
        WorkKind::Enactment | WorkKind::Full => notice::draft_points(p),
        WorkKind::Repeal => vec![format!("가. {}를 폐지함.", p.current.title)],
        WorkKind::Partial => {
            let nums = revised_numbers(&p.current, &p.revised, p.meta.work_kind);
            let st = statuses(&p.current, &p.revised);
            let mut changed: std::collections::HashSet<NodeId> = std::collections::HashSet::new();
            let mut out = Vec::new();
            walk(&p.revised.body, &mut |n, _| {
                if n.kind != Kind::Jo {
                    return;
                }
                let mut touched = false;
                walk(std::slice::from_ref(n), &mut |x, _| {
                    touched |= !matches!(
                        st.get(&x.id),
                        Some(Change::Kept {
                            modified: false,
                            moved: false
                        }) | None
                    )
                });
                if !touched || !changed.insert(n.id) {
                    return;
                }
                let at = nums
                    .get(&n.id)
                    .map(|x| label(&Kind::Jo, *x))
                    .unwrap_or_default();
                let title = n
                    .title
                    .clone()
                    .or_else(|| find(&p.current.body, n.id).and_then(|c| c.title.clone()))
                    .unwrap_or_default();
                let tail = match st.get(&n.id) {
                    Some(Change::New) => format!("안 {at} 신설"),
                    Some(Change::Deleted) => format!(
                        "현행 {} 삭제",
                        find(&p.current.body, n.id)
                            .and_then(|c| c.number)
                            .map(|x| label(&Kind::Jo, x))
                            .unwrap_or_default()
                    ),
                    _ => format!("안 {at}"),
                };
                out.push(format!(
                    "{}. {title}({tail})",
                    hangul_order(out.len() as u32 + 1)
                ));
            });
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_date_from_screen_values() {
        assert_eq!(
            eff_date(&json!({ "k": "after", "n": 6, "unit": "Month" })).unwrap(),
            EffDate::After {
                n: 6,
                unit: Unit::Month
            }
        );
        assert_eq!(
            eff_date(&json!({ "k": "on", "d": "20270101" })).unwrap(),
            EffDate::On("20270101".into())
        );
        assert!(eff_date(&json!({ "k": "on", "d": "2027-1-1" })).is_err());
        assert!(eff_date(&json!({ "k": "after", "n": 0 })).is_err());
        assert_eq!(
            eff_json(&EffDate::On("20270101".into()))["say"],
            "2027년 1월 1일"
        );
    }

    #[test]
    fn partial_points_list_only_changed_articles() {
        let mut next = 1;
        let body = ordinance_core::import::text::parse_lines(
            "제1조(목적) 목적이다.\n제2조(지원) 지원한다.\n제3조(위탁) 위탁한다.".lines(),
            &mut next,
        );
        let doc = Doc {
            title: "○○군 시험 조례".into(),
            body,
            ..Default::default()
        };
        let p = Project::new(
            WorkKind::Partial,
            LawKind::Local("조례".into()),
            doc.title.clone(),
            doc.clone(),
            doc,
            next,
        );
        let hang2 = p.revised.body[1].children[0].id;
        let p = ops::set_text(&p, hang2, "지원할 수 있다.").unwrap();
        let (p, jo) = ops::insert_after(&p, p.revised.body[1].id, Kind::Jo).unwrap();
        let p = ops::set_title(&p, jo, Some("보고")).unwrap();
        let p = ops::delete(&p, p.revised.body[3].id).unwrap();
        assert_eq!(
            points_draft(&p),
            [
                "가. 지원(안 제2조)",
                "나. 보고(안 제2조의2 신설)",
                "다. 위탁(현행 제3조 삭제)"
            ]
        );
    }
}
