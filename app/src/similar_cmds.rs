//! 「다른 시군 같은 조」(⑥ 7번): 고른 줄의 조를 다른 시군은 어떻게 썼나 보기만 한다(`ordinance_core::import::similar`).
//!
//! 먼저 이름 낱말로 한 번 찾아 그 조례가 있는 시군들을 보이고(`sim_areas`), 사용자가 고른 시군을 하나씩 본다(`sim_area`).

use ordinance_core::import::similar::{Art, arts, candidates, keyword, pick, search_all};
use ordinance_core::import::web::{Hit, fetch_seq};
use ordinance_core::label::label;
use ordinance_core::model::{Doc, Kind, LawKind, Node, NodeId, Num, Project};
use ordinance_core::numbering::revised_numbers;
use serde_json::{Value, json};

use crate::ref_cmds::jo_of;
use crate::session::{NO_WORK, Session};

type Res = Result<Value, String>;

/// 찾은 낱말과 그 검색 결과(같은 낱말이면 다시 찾지 않는다).
pub(crate) type Hits = Option<(String, Vec<Hit>)>;

/// 개정안 번호를 매긴 개정안 본문(새로 넣은 조도 번호가 있게).
fn numbered(p: &Project) -> Doc {
    let nums = revised_numbers(&p.current, &p.revised, p.meta.work_kind);
    fn set(ns: &mut [Node], nums: &std::collections::HashMap<NodeId, Num>) {
        for n in ns {
            if let Some(x) = nums.get(&n.id) {
                n.number = Some(*x);
            }
            set(&mut n.children, nums);
        }
    }
    let mut d = p.revised.clone();
    set(&mut d.body, &nums);
    d
}

fn kind(p: &Project) -> &str {
    match &p.meta.law_kind {
        LawKind::Local(k) => k,
        _ => "조례",
    }
}

fn art_json(score: Option<f64>, a: &Art) -> Value {
    json!({ "label": a.label, "title": a.title, "text": a.text.trim(), "score": score })
}

impl Session {
    /// 우리 자치단체 이름. 설정에 없으면 조례 이름 첫 낱말(「봉화군 주차장 조례」 → 「봉화군」).
    fn base_area(&self, d: &Doc) -> String {
        let local = self.settings.local.trim();
        if local.is_empty() {
            d.title.split_whitespace().next().unwrap_or("").to_string()
        } else {
            local.to_string()
        }
    }

    pub(crate) fn similar_call(&mut self, cmd: &str, a: &Value) -> Option<Res> {
        let id = || {
            a.get("id")
                .and_then(Value::as_u64)
                .map(|x| x as NodeId)
                .ok_or_else(|| "고른 줄이 없습니다".to_string())
        };
        match cmd {
            "sim_areas" => Some(id().and_then(|id| self.sim_areas(id))),
            "sim_area" => Some(id().and_then(|id| {
                let area = a
                    .get("area")
                    .and_then(Value::as_str)
                    .ok_or("시군이 없습니다")?;
                self.sim_area(id, area)
            })),
            _ => None,
        }
    }

    /// 고른 줄의 조와 우리 본문의 조들.
    fn sim_base(&self, id: NodeId) -> Result<(Doc, Art, Vec<Art>), String> {
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let d = numbered(w.project());
        let no = jo_of(&d.body, id).ok_or("조 안의 줄을 골라 주세요")?;
        let all = arts(&d);
        let target = all
            .iter()
            .find(|a| a.number == no)
            .cloned()
            .ok_or("지운 조이거나 글이 없는 조입니다")?;
        Ok((d, target, all))
    }

    fn sim_areas(&mut self, id: NodeId) -> Res {
        let (d, target, _) = self.sim_base(id)?;
        let local = self.base_area(&d);
        let Some(k) = keyword(&d.title, &local) else {
            return Ok(
                json!({ "jo": art_json(None, &target), "areas": [], "why": "조례 이름에서 찾을 낱말을 고르지 못했습니다" }),
            );
        };
        if self.sim_hits.as_ref().is_none_or(|(q, _)| *q != k) {
            let hits =
                search_all(&k).map_err(|e| format!("국가법령정보센터에서 찾지 못했습니다: {e}"))?;
            self.sim_hits = Some((k.clone(), hits));
        }
        let hits = &self.sim_hits.as_ref().expect("바로 위에서 넣었다").1;
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let kind = kind(w.project());
        let mut areas: Vec<&str> = hits.iter().map(|h| h.area.as_str()).collect();
        areas.sort();
        areas.dedup();
        let list: Vec<Value> = areas
            .into_iter()
            .filter_map(|area| {
                let c = candidates(hits, &d.title, &local, kind, area);
                c.first()
                    .map(|(_, h)| json!({ "area": area, "title": h.title }))
            })
            .collect();
        // 우리 시ㆍ도(「경상북도 봉화군」의 「경상북도」): 창에서 그 묶음을 먼저 펼친다.
        let last = local.split_whitespace().last();
        let home = hits
            .iter()
            .find(|h| h.area.split_whitespace().last() == last)
            .and_then(|h| h.area.split_whitespace().next());
        Ok(json!({ "jo": art_json(None, &target), "keyword": k, "areas": list, "home": home }))
    }

    /// 시군 하나: 이름이 닮은 조례를 3건까지 받아 가장 닮은 것과 그 안의 닮은 조 2개.
    fn sim_area(&self, id: NodeId, area: &str) -> Res {
        let (d, target, all) = self.sim_base(id)?;
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let hits = &self
            .sim_hits
            .as_ref()
            .ok_or("시군 목록을 먼저 찾아 주세요")?
            .1;
        let mut got = Vec::new();
        for (s, h) in candidates(hits, &d.title, &self.base_area(&d), kind(w.project()), area) {
            let doc = fetch_seq(&h.seq, &self.today)
                .map_err(|e| format!("{} 「{}」를 받지 못했습니다: {e}", h.area, h.title))?
                .project
                .current;
            got.push((s, h.clone(), doc));
        }
        let found = pick(&all, &target, &got).map(|f| {
            json!({ "seq": f.seq, "title": f.title, "score": f.score, "articles": f.articles.iter().map(|(s, a)| art_json(Some(*s), a)).collect::<Vec<_>>() })
        });
        Ok(json!({ "area": area, "found": found, "label": label(&Kind::Jo, target.number) }))
    }
}
