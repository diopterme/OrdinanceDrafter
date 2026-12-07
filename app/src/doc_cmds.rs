//! 서류 만들기ㆍ설정 명령(④).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::docs;
use crate::session::{NO_WORK, Session, arg_str, open_external};

type Res = Result<Value, String>;

fn part_of(a: &Value) -> Result<&str, String> {
    let w = arg_str(a, "what")?;
    docs::PARTS
        .contains(&w)
        .then_some(w)
        .ok_or_else(|| format!("모르는 내보내기: {w}"))
}

fn hwpx_path(a: &Value) -> Result<PathBuf, String> {
    let mut path = PathBuf::from(arg_str(a, "path")?);
    if path.extension().is_none() {
        path.set_extension("hwpx");
    }
    Ok(path)
}

fn doc_of(a: &Value) -> Result<&str, String> {
    let d = arg_str(a, "doc")?;
    docs::DOCS
        .contains(&d)
        .then_some(d)
        .ok_or_else(|| format!("모르는 서류: {d}"))
}

impl Session {
    /// 이 모듈 명령이면 Some.
    pub(crate) fn docs_call(&mut self, cmd: &str, a: &Value) -> Option<Res> {
        let r = match cmd {
            "settings" => Ok(self.settings.json()),
            // 처음 창에서 적는 동안 정해질 기관 이름만 보여 준다(저장하지 않음).
            "names_preview" => Ok(self
                .settings
                .set(&json!({ "local": arg_str(a, "local").unwrap_or("") }))
                .names()),
            "settings_set" => self.settings_update(|s| s.set(&a["values"])),
            "settings_reset" => match arg_str(a, "group") {
                Ok(g) => {
                    let g = g.to_string();
                    self.settings_update(|s| s.reset(&g))
                }
                Err(e) => Err(e),
            },
            "doc_pick" => doc_of(a)
                .map(|d| self.doc = d.to_string())
                .and_then(|_| self.view()),
            "doc_check" => self.doc_check(a),
            "doc_name" => self.doc_name(a),
            "doc_make" => self.doc_make(a),
            "doc_preview" => self.doc_preview(a),
            "open_made" => self.open_made(a),
            "part_name" => self.part_name(a),
            "part_make" => self.part_make(a),
            _ => return None,
        };
        Some(r)
    }

    fn settings_update(
        &mut self,
        f: impl FnOnce(&crate::settings::Settings) -> crate::settings::Settings,
    ) -> Res {
        let next = f(&self.settings);
        next.store(&self.data_dir)?;
        self.settings = next;
        if self.work.is_some() {
            self.view()
        } else {
            Ok(json!({ "settings": self.settings.json() }))
        }
    }

    fn doc_check(&mut self, a: &Value) -> Res {
        let d = doc_of(a)?;
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        Ok(json!(docs::empties(w.project(), &self.settings, d)))
    }

    fn doc_name(&mut self, a: &Value) -> Res {
        let d = doc_of(a)?;
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        Ok(
            json!({ "name": docs::default_name(w.project(), d, &self.today), "dir": self.settings.last_dir }),
        )
    }

    fn doc_make(&mut self, a: &Value) -> Res {
        let d = doc_of(a)?.to_string();
        let path = hwpx_path(a)?;
        let today = self.today.clone();
        let w = self.work.as_mut().ok_or(NO_WORK)?;
        let (written, notes) =
            docs::make(w.project(), &self.settings, &w.files, &d, &path, &today)?;
        let next = docs::set(w.project(), &format!("made.{d}"), &today);
        w.hist.push(next);
        w.clear_typing();
        w.made.extend(written.iter().cloned());
        self.remember_dir(&path);
        let mut v = self.view()?;
        v["made"] = json!({ "files": written.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>(), "notes": notes });
        Ok(v)
    }

    fn remember_dir(&mut self, path: &Path) {
        if let Some(dir) = path.parent() {
            let dir = dir.to_string_lossy().into_owned();
            let s = crate::settings::Settings {
                last_dir: dir,
                ..self.settings.clone()
            };
            // 폴더 기억은 편의 기능이라 못 써도 만든 파일은 그대로다.
            let _ = s.store(&self.data_dir);
            self.settings = s;
        }
    }

    fn part_name(&mut self, a: &Value) -> Res {
        let what = part_of(a)?;
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        Ok(
            json!({ "name": docs::part_name(w.project(), what, &self.today), "dir": self.settings.last_dir }),
        )
    }

    /// 결과 칸ㆍ고치는 칸의 한 부분만 한글 파일로. 작업 내용은 바꾸지 않는다.
    fn part_make(&mut self, a: &Value) -> Res {
        let what = part_of(a)?;
        let path = hwpx_path(a)?;
        let w = self.work.as_mut().ok_or(NO_WORK)?;
        let notes = docs::make_part(w.project(), &self.settings, what, &path, &self.today)?;
        w.made.push(path.clone());
        self.remember_dir(&path);
        Ok(json!({ "files": [path.to_string_lossy()], "notes": notes }))
    }

    /// 미리 보기용 임시 한글 파일을 만들어 연다.
    fn doc_preview(&mut self, a: &Value) -> Res {
        let d = doc_of(a)?;
        let dir = self.data_dir.join("preview");
        std::fs::create_dir_all(&dir).map_err(|e| format!("임시 폴더를 만들지 못했습니다: {e}"))?;
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let path = dir.join(format!(
            "미리보기_{}",
            docs::default_name(w.project(), d, &self.today)
        ));
        docs::make(w.project(), &self.settings, &w.files, d, &path, &self.today)?;
        open_external(&path)?;
        Ok(Value::Null)
    }

    /// 방금 만든 파일이나 그 폴더만 연다.
    fn open_made(&mut self, a: &Value) -> Res {
        let p = PathBuf::from(arg_str(a, "path")?);
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let known = w
            .made
            .iter()
            .any(|m| m == &p || m.parent() == Some(Path::new(&p)));
        if !known {
            return Err("이번에 만든 파일만 열 수 있습니다".into());
        }
        open_external(&p)?;
        Ok(Value::Null)
    }
}
