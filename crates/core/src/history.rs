//! 되돌리기. `docs/backend-design.md` 7절: 판 목록과 「지금」 위치만 둔다.

use crate::model::Project;

#[derive(Clone, Debug)]
pub struct History {
    versions: Vec<Project>,
    now: usize,
}

impl History {
    pub fn new(p: Project) -> Self {
        Self {
            versions: vec![p],
            now: 0,
        }
    }

    pub fn current(&self) -> &Project {
        &self.versions[self.now]
    }

    /// 새 판을 더한다. 되돌린 상태였으면 뒤쪽 판(다시 실행용)은 버린다.
    pub fn push(&mut self, p: Project) {
        self.versions.truncate(self.now + 1);
        self.versions.push(p);
        self.now += 1;
    }

    pub fn undo(&mut self) -> bool {
        let ok = self.now > 0;
        self.now -= ok as usize;
        ok
    }

    pub fn redo(&mut self) -> bool {
        let ok = self.now + 1 < self.versions.len();
        self.now += ok as usize;
        ok
    }

    pub fn can_undo(&self) -> bool {
        self.now > 0
    }

    pub fn can_redo(&self) -> bool {
        self.now + 1 < self.versions.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    fn p(next_id: NodeId) -> Project {
        Project::new(
            WorkKind::Partial,
            LawKind::Statute("법률".into()),
            String::new(),
            Doc::default(),
            Doc::default(),
            next_id,
        )
    }

    #[test]
    fn undo_redo_and_branch_drop() {
        let mut h = History::new(p(1));
        h.push(p(2));
        h.push(p(3));
        assert!(h.undo());
        assert_eq!(h.current().next_id, 2);
        assert!(h.redo());
        assert!(!h.redo());
        h.undo();
        h.push(p(9));
        assert!(!h.redo());
        assert_eq!(h.current().next_id, 9);
        assert!(h.undo() && h.undo() && !h.undo());
    }
}
