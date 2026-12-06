//! 「검사 시작」으로 부르는 검사: 검토 목록, 다른 법령 인용 확인(`ordinance_core::check::cites`, 인터넷 필요), 시행일 날짜 보기.

use std::collections::HashMap;

use ordinance_core::addenda::Unit;
use ordinance_core::amend::josa;
use ordinance_core::check::cites::{Cite, cites, jo_verdict, law_dots, name_verdict, named};
use ordinance_core::date;
use ordinance_core::import::api::Client;
use ordinance_core::import::statute::{self, Article, Statute};
use ordinance_core::import::xml::Imported;
use ordinance_core::import::{cited_by, web};
use ordinance_core::label::label;
use ordinance_core::model::{Kind, LawKind, Node, NodeId, Num, Project, WorkKind, walk};
use ordinance_core::numbering::revised_numbers;
use ordinance_core::other_law;
use serde_json::{Value, json};

use crate::official;
use crate::session::{NO_WORK, Session};

type Res = Result<Value, String>;

impl Session {
    /// 이 모듈 명령이면 Some.
    pub(crate) fn check_call(&mut self, cmd: &str, a: &Value) -> Option<Res> {
        match cmd {
            "review" => Some(self.review()),
            "cite_laws" => Some(self.cite_laws()),
            "cite_law" => Some(
                a.get("law")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "법령 이름이 없습니다".to_string())
                    .and_then(|law| self.cite_law(law)),
            ),
            "cited_list" => Some(self.cited_list()),
            "cited_one" => Some(
                a.get("seq")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "일련번호가 없습니다".to_string())
                    .and_then(|seq| self.cited_one(seq)),
            ),
            "cite_texts" => Some(
                a.get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| "칸이 없습니다".to_string())
                    .and_then(|id| self.cite_texts(id as NodeId)),
            ),
            "cited_amend" => Some(
                a.get("seq")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "일련번호가 없습니다".to_string())
                    .and_then(|seq| self.cited_amend(seq)),
            ),
            "eff_calc" => Some(eff_calc(a)),
            _ => None,
        }
    }

    fn review(&self) -> Res {
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        Ok(crate::view::review(w, &self.today))
    }

    /// 조례가 가리킨 법령 이름들. 화면이 하나씩 `cite_law`로 물어 진행 막대를 그리고 「중지」로 멈춘다.
    fn cite_laws(&self) -> Res {
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let list = cites(w.project());
        let names = named(w.project());
        let mut laws: Vec<&str> = Vec::new();
        // 조를 가리키지 않고 이름만 적은 것도 이름이 맞는지 본다.
        for law in list
            .iter()
            .map(|c| c.law.as_str())
            .chain(names.iter().map(|(_, n)| n.as_str()))
        {
            if !laws.contains(&law) {
                laws.push(law);
            }
        }
        Ok(json!({ "laws": laws, "cites": list.len() }))
    }

    /// 법령 하나를 국가법령정보센터에서 받아 이름이 맞는지, 가리킨 조가 있는지 본다. 연결이 안 되면 `offline`.
    /// 이름이 틀린 것은 조마다 한 줄로 묶고, 그 조의 칸들을 한 번에 바꾸는 `fix`를 단다.
    fn cite_law(&self, law: &str) -> Res {
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let p = w.project();
        let list = cites(p);
        let mine: Vec<&Cite> = list.iter().filter(|c| c.law == law).collect();
        // 이 이름이 적힌 칸 모두(조를 가리킨 칸, 이름만 적은 칸).
        let mut ids: Vec<NodeId> = Vec::new();
        for id in mine.iter().map(|c| c.id).chain(
            named(p)
                .into_iter()
                .filter(|(_, n)| n == law)
                .map(|(id, _)| id),
        ) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let Some(&first) = ids.first() else {
            return Ok(json!({ "items": [] }));
        };
        let jo = jo_names(p);
        let at = |id: NodeId| jo.get(&id).cloned().unwrap_or_default();
        let item = |id: NodeId, text: String, basis: Option<String>| json!({ "kind": "cite", "id": id, "jo": at(id), "text": text, "basis": basis });
        let api = official::client(&self.settings.oc, &self.data_dir);
        let mut items: Vec<Value> = match fetch(api.as_ref(), law) {
            Ok(Some(s)) => {
                let mut out = Vec::new();
                if let Some((text, basis)) = name_verdict(law, &s) {
                    let mut jos: Vec<String> = Vec::new();
                    for id in &ids {
                        if !jos.contains(&at(*id)) {
                            jos.push(at(*id));
                        }
                    }
                    for j in jos {
                        let here: Vec<NodeId> =
                            ids.iter().copied().filter(|id| at(*id) == j).collect();
                        let mut it = item(here[0], text.clone(), basis.map(|b| b.line()));
                        it["fix"] = json!({ "ids": here, "found": format!("「{law}」"), "to": format!("「{}」", s.name) });
                        out.push(it);
                    }
                }
                out.extend(mine.iter().filter_map(|c| {
                    jo_verdict(c, &s).map(|(t, b)| item(c.id, t, b.map(|b| b.line())))
                }));
                out
            }
            Ok(None) => vec![item(
                first,
                format!(
                    "「{law}」: 국가법령정보센터에 이 이름의 법령이 없습니다. 이름이 틀렸거나 바뀌었거나 없어진 법령입니다"
                ),
                None,
            )],
            Err(_) => return Ok(json!({ "items": [], "offline": true })),
        };
        // 같은 조ㆍ같은 말은 한 번만(떨어져 있어도).
        let mut seen = std::collections::HashSet::new();
        items.retain(|x| seen.insert(x.to_string()));
        Ok(json!({ "items": items }))
    }
}

impl Session {
    /// 이 조례 이름이 적혔을 수 있는 다른 자치법규들(검색 한 번). 제정은 볼 것이 없다. 연결이 안 되면 `offline`.
    fn cited_list(&self) -> Res {
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let p = w.project();
        if p.meta.work_kind == WorkKind::Enactment {
            return Ok(json!({ "list": [] }));
        }
        // 인증키가 있으면 공식 창구(본문 검색)부터. 안 되면 검색 화면으로(조례 받기와 같은 차례).
        let api = official::client(&self.settings.oc, &self.data_dir);
        let found = match api
            .as_ref()
            .map(|c| official::cited_candidates(c, &p.current.title))
        {
            Some(Ok(list)) => Ok(list),
            _ => cited_by::candidates(&p.current.title),
        };
        match found {
            Ok(list) => Ok(
                json!({ "list": list.iter().map(|c| json!({ "seq": c.seq, "title": c.title })).collect::<Vec<_>>() }),
            ),
            Err(_) => Ok(json!({ "list": [], "offline": true })),
        }
    }

    /// 하나를 받아 이름이 적힌 조를 본다.
    fn cited_one(&self, seq: &str) -> Res {
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let p = w.project();
        let api = official::client(&self.settings.oc, &self.data_dir);
        let found = match api
            .as_ref()
            .map(|c| official::cited_confirm(c, seq, &p.current.title))
        {
            Some(Ok(f)) => f,
            _ => match cited_by::confirm(seq, &p.current.title, &self.today) {
                Ok(f) => f,
                Err(_) => return Ok(json!({ "items": [], "offline": true })),
            },
        };
        let Some(c) = found else {
            return Ok(json!({ "items": [] }));
        };
        let item = |text: String| json!({ "kind": "citedby", "text": text });
        let at = c.articles.join("ㆍ");
        // 조례 부칙으로는 조례만 고친다[길라잡이 p.332]. 규칙 등은 단추 없이 따로 고치라고만 알린다.
        let ours = other_law::same_form(&p.meta.law_kind, &c.title);
        let apart = if ours {
            String::new()
        } else {
            format!(
                ". 「{}」{} 이 {} 부칙으로 고칠 수 없어 따로 고쳐야 합니다",
                c.title,
                josa::eun(&c.title).unwrap_or("은"),
                match &p.meta.law_kind {
                    LawKind::Local(k) if !k.is_empty() => k.as_str(),
                    _ => "조례",
                }
            )
        };
        // 고쳐야 할 때만 알린다: 이 조례를 폐지하거나 이름을 바꿀 때, 그 자치법규가 가리킨 조를 지우거나 번호가 바뀔 때.
        if p.meta.work_kind == WorkKind::Repeal {
            return Ok(
                json!({ "items": [item(format!("「{}」 {at}에 이 조례가 적혀 있습니다. 이 조례를 폐지하면 그 조도 고쳐야 합니다", c.title))] }),
            );
        }
        if p.current.title != p.revised.title {
            let mut x = item(format!(
                "「{}」 {at}에 이 조례 이름이 적혀 있습니다. 이름이 바뀌므로 그 조도 고쳐야 합니다{apart}",
                c.title
            ));
            if ours {
                x["amend"] = json!(seq);
            }
            return Ok(json!({ "items": [x] }));
        }
        let now = other_law::jo_fates(p);
        let jo = |n: Num| label(&Kind::Jo, n);
        let items: Vec<Value> = c
            .refs
            .iter()
            .filter_map(|(art, old)| {
                let head = format!(
                    "「{}」 {art}에서 이 조례 {}{} 가리킵니다.",
                    c.title,
                    jo(*old),
                    josa::eul(&jo(*old)).unwrap_or("을")
                );
                match now.get(old)? {
                    None => Some(item(format!(
                        "{head} {}{} 지웠으므로 그 조를 직접 고쳐야 합니다",
                        jo(*old),
                        josa::eul(&jo(*old)).unwrap_or("을")
                    ))),
                    Some(new) if new != old => {
                        let (o, n) = (jo(*old), jo(*new));
                        let mut x = item(format!(
                            "{head} {o}{} {n}{} 바뀌므로 그 조도 고쳐야 합니다{apart}",
                            josa::eun(&o).unwrap_or("은"),
                            josa::euro(&n).unwrap_or("으로")
                        ));
                        if ours {
                            x["amend"] = json!(seq);
                        }
                        Some(x)
                    }
                    Some(_) => None,
                }
            })
            .collect();
        Ok(json!({ "items": items }))
    }
}

impl Session {
    /// 고른 칸이 든 조가 가리킨 다른 법령 조의 글(인용한 법령의 조문 보기). 법령마다 한 번 받는다.
    fn cite_texts(&self, id: NodeId) -> Res {
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let p = w.project();
        let jo = jo_names(p);
        let here = jo.get(&id).cloned();
        let mut want: Vec<Cite> = Vec::new();
        for c in cites(p) {
            if here.is_some()
                && jo.get(&c.id) == here.as_ref()
                && !want.iter().any(|x| x.law == c.law && x.jo == c.jo)
            {
                want.push(c);
            }
        }
        let api = official::client(&self.settings.oc, &self.data_dir);
        let mut got: HashMap<String, Result<Option<Statute>, String>> = HashMap::new();
        let mut out = Vec::new();
        for c in &want {
            let s = got
                .entry(c.law.clone())
                .or_insert_with(|| fetch(api.as_ref(), &c.law));
            let (state, lines) = match s {
                Err(_) => ("offline", vec![]),
                Ok(None) => ("nolaw", vec![]),
                Ok(Some(s)) => match s.articles.get(&c.jo) {
                    Some(a) => ("ok", a.lines.clone()),
                    None => ("nojo", vec![]),
                },
            };
            out.push(json!({ "law": c.law, "jo": label(&Kind::Jo, c.jo), "raw": c.raw, "state": state, "lines": lines }));
        }
        Ok(json!({ "jo": here, "list": out }))
    }

    /// 이 조례 이름이나 조 번호가 바뀔 때: 그것을 적은 자치법규를 받아 고치는 문장을 부칙 「다른 조례의 개정」에 넣는다.
    fn cited_amend(&mut self, seq: &str) -> Res {
        let (old, new, moves, kind) = {
            let p = self.work.as_ref().ok_or(NO_WORK)?.project();
            let moves: HashMap<Num, Num> = other_law::jo_fates(p)
                .into_iter()
                .filter_map(|(o, n)| Some((o, n?)))
                .collect();
            (
                p.current.title.clone(),
                p.revised.title.clone(),
                moves,
                p.meta.law_kind.clone(),
            )
        };
        let api = official::client(&self.settings.oc, &self.data_dir);
        let got = match api.as_ref().map(|c| official::by_seq(c, seq)) {
            Some(Ok(i)) => i,
            _ => web::fetch_seq(seq, &self.today)
                .map_err(|e| format!("그 자치법규를 받지 못했습니다: {e}"))?,
        };
        let other = &got.project;
        if !other_law::same_form(&kind, &other.current.title) {
            let t = &other.current.title;
            return Err(format!(
                "「{t}」{} 입법형식이 달라 이 부칙으로 고칠 수 없습니다. 따로 고쳐야 합니다",
                josa::eun(t).unwrap_or("은")
            ));
        }
        let lines = other_law::amend_lines(
            &other.current,
            &other.current.title,
            &other.meta.law_kind,
            &old,
            &new,
            &moves,
        );
        if lines.is_empty() {
            return Err(format!(
                "「{}」 본문에서 고칠 곳(이 조례 이름, 번호가 바뀐 조)을 찾지 못했습니다",
                other.current.title
            ));
        }
        let w = self.work.as_mut().ok_or(NO_WORK)?;
        let next = other_law::add_to_addendum(w.project(), &lines);
        w.hist.push(next);
        w.clear_typing();
        let mut v = self.view()?;
        v["said"] = json!([format!(
            "부칙 「다른 조례의 개정」에 「{}」를 고치는 문장을 넣었습니다",
            other.current.title
        )]);
        Ok(v)
    }
}

/// 「공포 후 N개월이 경과한 날」의 실제 날짜(부칙 시행일 옆에 보인다).
fn eff_calc(a: &Value) -> Res {
    let prom = a.get("prom").and_then(Value::as_str).unwrap_or("");
    let n = a.get("n").and_then(Value::as_u64).unwrap_or(0) as u32;
    let unit = match a.get("unit").and_then(Value::as_str) {
        Some("Day") => Unit::Day,
        Some("Year") => Unit::Year,
        _ => Unit::Month,
    };
    Ok(json!({ "date": date::effective_after(prom, n, unit).map(|d| date::dotted(&d)) }))
}

/// 받은 조례ㆍ법령의 조 목록.
fn statute_of(i: &Imported) -> Statute {
    let mut articles = HashMap::new();
    walk(&i.project.current.body, &mut |n, _| {
        if let (Kind::Jo, Some(num)) = (&n.kind, n.number) {
            articles.insert(
                num,
                Article {
                    title: n.title.clone(),
                    deleted: n.deleted,
                    lines: jo_lines(n),
                },
            );
        }
    });
    Statute {
        name: i.project.current.title.clone(),
        articles,
    }
}

/// 조 하나의 글 줄(「제3조(정의) …」, 「① …」, 「1. …」).
fn jo_lines(jo: &Node) -> Vec<String> {
    let mut out = Vec::new();
    walk(std::slice::from_ref(jo), &mut |n, _| {
        let num = n
            .number
            .filter(|_| n.kind.is_numbered())
            .map(|x| label(&n.kind, x))
            .unwrap_or_default();
        let title = n
            .title
            .as_ref()
            .filter(|_| n.kind == Kind::Jo)
            .map(|t| format!("({t})"))
            .unwrap_or_default();
        let line = [format!("{num}{title}"), n.text.clone()]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if !line.is_empty() {
            out.push(line);
        }
    });
    out
}

/// 법령에서 찾고, 없으면 자치법규(「○○군 … 조례」)에서 찾는다.
/// 인증키가 있으면 공식 창구부터. 못 찾거나 오류면 검색 화면으로 한 번 더(조례 받기와 같은 차례).
/// 가운뎃점을 다른 점(·)으로 찍은 이름은 「ㆍ」로 바꿔 한 번 더 찾는다.
fn fetch(api: Option<&Client>, name: &str) -> Result<Option<Statute>, String> {
    let name = name.split("(이하").next().unwrap_or(name).trim();
    let fixed = law_dots(name);
    match fetch_one(api, name)? {
        None if fixed != name => fetch_one(api, &fixed),
        found => Ok(found),
    }
}

fn fetch_one(api: Option<&Client>, name: &str) -> Result<Option<Statute>, String> {
    if let Some(Ok(Some(i))) = api.map(|c| official::law_by_name(c, name)) {
        return Ok(Some(statute_of(&i)));
    }
    if let Some(s) = statute::fetch(name).map_err(|e| e.to_string())? {
        return Ok(Some(s));
    }
    if !(name.ends_with("조례") || name.ends_with("규칙")) {
        return Ok(None);
    }
    match web::fetch(name, "") {
        Ok(i) => Ok(Some(statute_of(&i))),
        Err(ordinance_core::import::api::ApiError::Import(_)) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// 칸 → 그 칸이 든 조 이름(개정안 번호).
pub(crate) fn jo_names(p: &Project) -> HashMap<NodeId, String> {
    let nums = revised_numbers(&p.current, &p.revised, p.meta.work_kind);
    jo_names_by(&p.revised.body, &nums)
}

pub(crate) fn jo_names_by(body: &[Node], nums: &HashMap<NodeId, Num>) -> HashMap<NodeId, String> {
    let mut out: HashMap<NodeId, String> = HashMap::new();
    walk(body, &mut |n, parent| {
        let name = if n.kind == Kind::Jo {
            nums.get(&n.id).map(|x| label(&Kind::Jo, *x))
        } else {
            parent.and_then(|x| out.get(&x.id).cloned())
        };
        if let Some(j) = name {
            out.insert(n.id, j);
        }
    });
    out
}

/// 찾은 글 앞뒤 12글자씩: 고르는 칸에서 문장째 보이게.
pub(crate) fn around(text: &str, start: usize, end: usize) -> (String, String) {
    let pre: Vec<char> = text
        .get(..start)
        .unwrap_or("")
        .chars()
        .rev()
        .take(12)
        .collect();
    let post = text.get(end..).unwrap_or("").chars().take(12).collect();
    (pre.into_iter().rev().collect(), post)
}

#[cfg(test)]
mod tests {
    #[test]
    fn around_takes_twelve_chars_each_side() {
        let t = "가나다라마바사아자차카타파하 찾은글 一二三四五六七八九十壹貳參";
        let s = t.find("찾은글").unwrap();
        let (pre, post) = super::around(t, s, s + "찾은글".len());
        assert_eq!(pre, "라마바사아자차카타파하 ");
        assert_eq!(post, " 一二三四五六七八九十壹");
        assert_eq!(super::around("짧음", 0, 6), (String::new(), String::new()));
    }

    use crate::session::Session;
    use serde_json::json;

    /// 조를 가리키지 않고 이름만 적은 법령도 띄어쓰기ㆍ가운뎃점을 본다(실제 공식 창구).
    /// `LAW_OC=아이디 cargo test -p ordinance-app live_bare_names -- --ignored`
    #[test]
    #[ignore]
    fn live_bare_names() {
        let oc = std::env::var("LAW_OC").expect("LAW_OC");
        let dir = std::env::temp_dir().join(format!("ordinance-bare-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.txt");
        let src = "○○군 시험 조례\n제1조(목적) 이 조례는 「노인 복지법」과 「장애인·노인·임산부 등의 편의증진 보장에 관한 법률」에 따라 「주차장법」을 지킨다.\n부칙\n이 조례는 공포한 날부터 시행한다.";
        std::fs::write(&path, src).unwrap();
        let mut s = Session::new(dir.clone());
        s.today = "20261203".into();
        s.settings.oc = oc;
        s.call("import_text", &json!({ "path": path })).unwrap();
        s.call("begin", &json!({ "work": "Partial" })).unwrap();
        let laws = s.call("cite_laws", &json!({})).unwrap();
        let laws: Vec<String> = laws["laws"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect();
        assert_eq!(laws.len(), 3, "{laws:?}");
        let check = |s: &mut Session| -> Vec<serde_json::Value> {
            let laws = s.call("cite_laws", &json!({})).unwrap()["laws"]
                .as_array()
                .unwrap()
                .clone();
            laws.iter()
                .flat_map(|l| {
                    s.call("cite_law", &json!({ "law": l })).unwrap()["items"]
                        .as_array()
                        .unwrap()
                        .clone()
                })
                .collect()
        };
        let items = check(&mut s);
        let said: Vec<&str> = items.iter().map(|i| i["text"].as_str().unwrap()).collect();
        assert!(
            said.contains(&"「노인 복지법」: 띄어쓰기가 법령 이름과 다릅니다"),
            "{said:?}"
        );
        assert!(said.contains(&"「장애인·노인·임산부 등의 편의증진 보장에 관한 법률」: 가운뎃점이 법령 이름과 다른 글자입니다"), "{said:?}");
        assert_eq!(said.len(), 2, "{said:?}");
        // 바꾸기를 누르면 법령 이름대로 고쳐지고, 다시 검사하면 걸리는 것이 없다.
        assert_eq!(items[0]["fix"]["to"], "「노인복지법」");
        for i in &items {
            let f = &i["fix"];
            s.call(
                "fix_many",
                &json!({ "ids": f["ids"], "found": f["found"], "to": f["to"] }),
            )
            .unwrap();
        }
        assert!(check(&mut s).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
