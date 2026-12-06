//! 임시 저장ㆍ되살리기와 최근 작업 목록.

use super::*;

impl Session {
    pub(super) fn autosave(&mut self) -> Res {
        let dir = self.data_dir.clone();
        let Some(w) = self.work.as_ref().filter(|w| w.dirty()) else {
            return Ok(Value::Null);
        };
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("임시 저장 폴더를 만들지 못했습니다: {e}"))?;
        file::save(&dir.join(AUTOSAVE), w.project(), &w.files).map_err(|e| e.to_string())?;
        let info =
            json!({ "path": w.path, "title": w.project().revised.title, "today": self.today });
        std::fs::write(dir.join(AUTOSAVE_INFO), info.to_string())
            .map_err(|e| format!("임시 저장 정보를 쓰지 못했습니다: {e}"))?;
        Ok(Value::Null)
    }

    pub(super) fn autosave_info(&self) -> Value {
        std::fs::read(self.data_dir.join(AUTOSAVE_INFO))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(json!({}))
    }

    pub(super) fn drop_autosave(&self) {
        // 없으면 그만이다.
        let _ = std::fs::remove_file(self.data_dir.join(AUTOSAVE));
        let _ = std::fs::remove_file(self.data_dir.join(AUTOSAVE_INFO));
    }

    /// 갑자기 꺼진 뒤: 임시 저장을 연다. 원래 파일 자리는 그대로 두고, 저장할 때 그 자리에 쓴다.
    pub(super) fn recover(&mut self) -> Res {
        let (p, files) = file::open(&self.data_dir.join(AUTOSAVE)).map_err(|e| e.to_string())?;
        let path = self
            .autosave_info()
            .get("path")
            .and_then(Value::as_str)
            .map(PathBuf::from);
        let mut w = Work::new(p, files, path);
        w.force_dirty = true;
        self.work = Some(w);
        self.view()
    }
    pub(super) fn recent_path(&self) -> PathBuf {
        self.data_dir.join(RECENT_FILE)
    }

    pub(super) fn recent(&self) -> Vec<String> {
        std::fs::read(self.recent_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub(super) fn recent_list(&self) -> Vec<Value> {
        self.recent()
            .into_iter()
            .filter(|p| Path::new(p).exists())
            .map(|p| {
                let name = Path::new(&p)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                json!({ "path": p, "name": name })
            })
            .collect()
    }

    pub(super) fn remember(&self, path: &Path) {
        let p = path.to_string_lossy().into_owned();
        let mut list: Vec<String> = self.recent().into_iter().filter(|x| *x != p).collect();
        list.insert(0, p);
        list.truncate(RECENT_MAX);
        // 하던 작업 목록은 편의 기능이라 못 써도 작업은 계속한다.
        let _ = std::fs::create_dir_all(&self.data_dir);
        let _ = std::fs::write(
            self.recent_path(),
            serde_json::to_vec(&list).unwrap_or_default(),
        );
    }
}
