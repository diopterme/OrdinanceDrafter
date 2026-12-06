//! 맞춤법 검사(`ordinance_spell`). 교정기(약 500MB)는 처음엔 없고, 사용자가 AI 맞춤법을 켜고 받겠다고 하면 받는다.
//!
//! 받기는 몇 분 걸려 작업 상태 잠금 밖의 스레드에서 돌고, 화면은 `spell_status`로 진행을 묻고 `spell_cancel`로 멈춘다.
//! 검사는 칸 하나씩(`spell_one`) 물어 진행 막대와 「중지」를 그린다.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use ordinance_core::check::edited;
use ordinance_core::model::NodeId;
use ordinance_spell::check::{check_one, message, whole_text};
use ordinance_spell::corrector::Corrector;
use ordinance_spell::install::{CANCELLED, install, is_installed, total_size};
use serde_json::{Value, json};

use crate::session::{NO_WORK, Session};

type Res = Result<Value, String>;

#[derive(Default)]
struct Job {
    done: u64,
    total: u64,
    running: bool,
    err: Option<String>,
}

#[derive(Default)]
pub(crate) struct Spell {
    corr: Option<Corrector>,
    job: Arc<Mutex<Job>>,
    stop: Arc<AtomicBool>,
}

impl Session {
    /// 교정기 폴더. 시험에서는 `ORDINANCE_SPELL_DIR`로 받아 둔 사본을 쓴다.
    fn spell_dir(&self) -> PathBuf {
        std::env::var_os("ORDINANCE_SPELL_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| self.data_dir.join("spell"))
    }

    pub(crate) fn spell_call(&mut self, cmd: &str, a: &Value) -> Option<Res> {
        match cmd {
            "spell_status" => Some(Ok(self.spell_status())),
            "spell_install" => Some(self.spell_install()),
            "spell_cancel" => {
                self.spell.stop.store(true, Ordering::Relaxed);
                Some(Ok(self.spell_status()))
            }
            "spell_ids" => Some(self.spell_ids()),
            "spell_one" => Some(
                a.get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| "칸이 없습니다".to_string())
                    .and_then(|id| self.spell_one(id as NodeId)),
            ),
            _ => None,
        }
    }

    fn spell_status(&self) -> Value {
        let j = self
            .spell
            .job
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        json!({ "installed": is_installed(&self.spell_dir()), "mb": total_size() / 1_000_000, "running": j.running, "done": j.done, "total": j.total, "err": j.err })
    }

    fn spell_install(&mut self) -> Res {
        let dir = self.spell_dir();
        let job = self.spell.job.clone();
        let running = {
            let mut j = job.lock().unwrap_or_else(PoisonError::into_inner);
            let was = j.running;
            if !was {
                *j = Job {
                    running: true,
                    total: total_size(),
                    ..Job::default()
                };
            }
            was
        };
        if running {
            return Ok(self.spell_status());
        }
        let stop = self.spell.stop.clone();
        stop.store(false, Ordering::Relaxed);
        std::thread::spawn(move || {
            let r = install(&dir, &stop, &mut |done, total| {
                let mut j = job.lock().unwrap_or_else(PoisonError::into_inner);
                j.done = done;
                j.total = total;
            });
            let mut j = job.lock().unwrap_or_else(PoisonError::into_inner);
            j.running = false;
            // 취소는 잘못된 것이 아니라 알리지 않는다.
            j.err = r.err().map(|e| e.0).filter(|e| e != CANCELLED);
        });
        Ok(self.spell_status())
    }

    /// 맞춤법을 볼 칸들. 교정기가 없으면 `installed: false`. 처음 부를 때 교정기를 읽는다(몇 초).
    fn spell_ids(&mut self) -> Res {
        let dir = self.spell_dir();
        if !is_installed(&dir) {
            return Ok(json!({ "installed": false }));
        }
        if self.spell.corr.is_none() {
            self.spell.corr = Some(
                Corrector::load(&dir)
                    .map_err(|e| format!("맞춤법 교정기를 읽지 못했습니다: {}", e.0))?,
            );
        }
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let ids: Vec<NodeId> = edited(w.project())
            .into_iter()
            .filter(|(n, _)| !n.text.trim().is_empty())
            .map(|(n, _)| n.id)
            .collect();
        Ok(json!({ "installed": true, "ids": ids }))
    }

    fn spell_one(&self, id: NodeId) -> Res {
        let c = self
            .spell
            .corr
            .as_ref()
            .ok_or("맞춤법 교정기를 아직 읽지 않았습니다")?;
        let w = self.work.as_ref().ok_or(NO_WORK)?;
        let p = w.project();
        let list = edited(p);
        let Some((n, old)) = list.iter().find(|(n, _)| n.id == id) else {
            return Ok(json!({ "items": [] }));
        };
        let found = check_one(c, n, *old, &whole_text(p)).map_err(|e| e.0)?;
        let jo = crate::check_cmds::jo_names(p);
        let around = |f: &ordinance_spell::check::Fix| {
            crate::check_cmds::around(&n.text, f.start, f.start + f.from.len())
        };
        let items: Vec<Value> = found
            .iter()
            .map(|f| {
                let (pre, post) = around(f);
                json!({ "kind": "spell", "id": f.id, "jo": jo.get(&f.id), "text": message(f), "start": f.start, "found": f.from, "to": f.to, "pre": pre, "post": post })
            })
            .collect();
        Ok(json!({ "items": items }))
    }
}
