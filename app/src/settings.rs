//! 설정(④ 7번): 지역ㆍ소속 / 공식 창구 인증키 / 부서ㆍ연락처 / 늘 쓰는 근거 / 화면. 이 컴퓨터에만 남는다.
//! 바꾸면 바로 쓴다(「확인」 없음). 묶음마다 「처음 값으로」.

use std::path::{Path, PathBuf};

use ordinance_core::notice::{Contact, local_words};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const FILE: &str = "settings.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 지역(「○○군」).
    pub local: String,
    /// 소속: office(○○군청) | council(○○군의회).
    pub affil: String,
    pub dept: String,
    pub email: String,
    pub address: String,
    pub fax: String,
    pub phone: String,
    /// 군청 공고에 더 적을 근거(「「○○군 자치법규의 입법에 관한 조례」 제4조」).
    pub basis_office: String,
    /// 의회 공고에 더 적을 근거(「「○○군의회 회의규칙」 제19조의2」).
    pub basis_council: String,
    /// 넣기ㆍ지우기 단추 자리: row(조 머리 단추 줄) | menu(마우스 오른쪽 메뉴).
    pub buttons: String,
    /// 색 묶음: navy | old | paper.
    pub theme: String,
    /// 글 크기: small | normal | large | larger.
    pub font: String,
    /// 한글 파일을 지난번에 저장한 폴더.
    pub last_dir: String,
    /// 국가법령정보 공동활용 아이디(OC). 있으면 조례를 공식 창구로 먼저 받는다. 비워 두어도 된다.
    pub oc: String,
    /// 한글 파일 개정문ㆍ부칙 본문 글꼴: 신명조(기존 법령안편집기와 같음) | 한양신명조.
    pub body_font: String,
}

impl Default for Settings {
    fn default() -> Self {
        let c = Contact::default();
        Self {
            local: String::new(),
            affil: "office".into(),
            dept: c.dept,
            email: c.email,
            address: c.address,
            fax: c.fax,
            phone: c.phone,
            basis_office: String::new(),
            basis_council: String::new(),
            buttons: "row".into(),
            theme: "navy".into(),
            font: "normal".into(),
            last_dir: String::new(),
            oc: String::new(),
            body_font: "신명조".into(),
        }
    }
}

/// 묶음별 칸 이름.
const GROUPS: [(&str, &[&str]); 6] = [
    ("place", &["local", "affil"]),
    ("law", &["oc"]),
    ("contact", &["dept", "email", "address", "fax", "phone"]),
    ("basis", &["basis_office", "basis_council"]),
    ("screen", &["buttons", "theme", "font"]),
    ("hwpx", &["body_font"]),
];

impl Settings {
    pub fn load(dir: &Path) -> Self {
        std::fs::read(dir.join(FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn store(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("설정 폴더를 만들지 못했습니다: {e}"))?;
        let path: PathBuf = dir.join(FILE);
        std::fs::write(path, serde_json::to_vec_pretty(self).unwrap_or_default())
            .map_err(|e| format!("설정을 저장하지 못했습니다: {e}"))
    }

    /// 지역을 적으면 저절로 정해지는 이름들.
    pub fn names(&self) -> Value {
        let l = self.local.trim();
        let w = local_words(l);
        json!({
            "ok": w.is_some(),
            "office": w.as_ref().map(|w| w.office.clone()),
            "head": w.as_ref().map(|w| w.head.clone()),
            "resident": w.as_ref().map(|w| w.resident.clone()),
            "council": (!l.is_empty()).then(|| format!("{l}의회")),
            "chair": (!l.is_empty()).then(|| format!("{l}의회의장")),
        })
    }

    pub fn json(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        v["names"] = self.names();
        v
    }

    /// 화면에서 받은 칸 값들을 넣는다. 모르는 칸은 무시한다.
    pub fn set(&self, values: &Value) -> Self {
        let mut v = serde_json::to_value(self).unwrap_or_default();
        if let Some(m) = values.as_object() {
            for (k, x) in m {
                if GROUPS.iter().any(|(_, ks)| ks.contains(&k.as_str())) && x.is_string() {
                    v[k] = x.clone();
                }
            }
        }
        serde_json::from_value(v).unwrap_or_else(|_| self.clone())
    }

    pub fn reset(&self, group: &str) -> Self {
        let d = serde_json::to_value(Settings::default()).unwrap_or_default();
        let keys = GROUPS
            .iter()
            .find(|(g, _)| *g == group)
            .map(|(_, ks)| *ks)
            .unwrap_or(&[]);
        let pick: serde_json::Map<String, Value> =
            keys.iter().map(|k| (k.to_string(), d[k].clone())).collect();
        self.set(&Value::Object(pick))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_then_reset_one_group() {
        let s = Settings::default()
            .set(&json!({ "local": "○○군", "dept": "기획과", "theme": "paper", "nope": "x" }));
        assert_eq!(
            (s.local.as_str(), s.dept.as_str(), s.theme.as_str()),
            ("○○군", "기획과", "paper")
        );
        assert_eq!(s.names()["office"], "○○군청");
        assert_eq!(s.names()["chair"], "○○군의회의장");
        let r = s.reset("contact");
        assert_eq!(
            (r.local.as_str(), r.dept.as_str(), r.theme.as_str()),
            ("○○군", "○○과", "paper")
        );
    }
}
