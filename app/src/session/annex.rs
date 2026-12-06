//! 별표ㆍ서식 원본: 넣기ㆍ바꾸기, 한글로 열어 두고 저장하면 받아 오기.

use super::*;

impl Session {
    /// 별표ㆍ서식 원본을 꺼내 한글(이 컴퓨터에서 그 파일을 여는 프로그램)로 연다. 저장하면 `annex_check`가 받아 온다.
    pub(super) fn annex_open(&mut self, id: NodeId) -> Res {
        // 한글에서 막 저장한 것이 있으면 먼저 받아 와야 덮어쓰지 않는다.
        self.annex_check()?;
        let dir = self.data_dir.join("open");
        let w = self.work()?;
        let a = w
            .project()
            .revised
            .annexes
            .iter()
            .find(|a| a.id == id)
            .ok_or("별표를 찾지 못했습니다")?;
        let name = a
            .file
            .clone()
            .ok_or("이 별표에는 원본 파일이 없습니다. 「파일 바꾸기」로 넣어 주세요")?;
        if !OPENABLE.contains(&ext_of(&name).as_str()) {
            return Err("한글 파일(hwpx, hwp)이나 PDF만 열 수 있습니다".into());
        }
        let bytes = w.files.get(&name).ok_or("작업 파일 안에 원본이 없습니다")?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("임시 폴더를 만들지 못했습니다: {e}"))?;
        let path = dir.join(&name);
        std::fs::write(&path, bytes).map_err(|e| format!("파일을 꺼내지 못했습니다: {e}"))?;
        open_external(&path)?;
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        w.watch.retain(|(i, _, _)| *i != id);
        w.watch.push((id, path, mtime));
        self.view()
    }

    /// 열어 둔 별표 파일이 저장되었으면 새 판으로 받아 온다.
    pub(super) fn annex_check(&mut self) -> Res {
        let w = self.work()?;
        let mut got = Vec::new();
        for (id, path, seen) in w.watch.iter_mut() {
            let now = std::fs::metadata(&*path).and_then(|m| m.modified()).ok();
            if now.is_some()
                && now != *seen
                && let Ok(bytes) = std::fs::read(&*path)
            {
                *seen = now;
                got.push((*id, path.clone(), bytes));
            }
        }
        let mut said = Vec::new();
        for (id, path, bytes) in got {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("hwpx");
            let p = w.hist.current();
            let name = fresh_name(&w.files, &format!("{id}_고침"), ext);
            if let Some(next) = ops::replace_annex_file(p, id, name.clone()) {
                let label = next
                    .revised
                    .annexes
                    .iter()
                    .find(|a| a.id == id)
                    .map(|a| ordinance_core::label::annex_label(&a.kind, a.number))
                    .unwrap_or_default();
                w.files.insert(name, bytes);
                w.hist.push(annex_text::fill(&next, &w.files));
                w.typing = None;
                said.push(format!("{label} 고친 파일을 받아 왔습니다"));
            }
        }
        let mut v = self.view()?;
        v["said"] = json!(said);
        Ok(v)
    }
}

/// 꺼내 열 수 있는 원본 확장자. 받은 작업 파일 속 다른 파일(실행 파일 등)은 열지 않는다.
pub(super) const OPENABLE: [&str; 3] = ["hwpx", "hwp", "pdf"];

pub(super) fn ext_of(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e.to_lowercase())
        .unwrap_or_default()
}

/// 이미 있는 원본과 겹치지 않는 이름. 저장 때 안 쓰는 파일을 지우므로 개수로 이름을 지으면 겹친다.
pub(super) fn fresh_name(files: &Files, stem: &str, ext: &str) -> String {
    (0..)
        .map(|n| format!("{stem}_{n}.{ext}"))
        .find(|x| !files.contains_key(x))
        .expect("끝없는 번호")
}
/// 별표 원본 파일 넣기ㆍ바꾸기. `path`는 사용자가 고른 한글 파일.
pub(super) fn annex_file(
    p: &Project,
    files: &mut Files,
    cmd: &str,
    a: &Value,
) -> Result<(Project, Option<NodeId>), String> {
    let path = PathBuf::from(arg_str(a, "path")?);
    let bytes = std::fs::read(&path).map_err(|e| format!("파일을 읽지 못했습니다: {e}"))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();
    if !matches!(ext.as_str(), "hwpx" | "hwp" | "pdf") {
        return Err("한글 파일(hwpx, hwp)이나 PDF만 넣을 수 있습니다".into());
    }
    let name = fresh_name(files, &p.next_id.to_string(), &ext);
    if cmd == "annex_add" {
        let kind = parts::annex_kind(arg_str(a, "kind")?).ok_or("별표인지 서식인지 골라 주세요")?;
        let num = Num::new(a.get("main").and_then(Value::as_u64).unwrap_or(0) as u32, 0);
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (next, id) = ops::add_annex(p, kind, num, &title, Some(name.clone()));
        files.insert(name, bytes);
        return Ok((next, Some(id)));
    }
    let id = arg_id(a)?;
    let next = ops::replace_annex_file(p, id, name.clone()).ok_or("별표를 찾지 못했습니다")?;
    files.insert(name, bytes);
    Ok((next, None))
}
