//! 편집 조작. `docs/backend-design.md` 6.2.
//!
//! 모든 조작은 받은 `Project`를 건드리지 않고 새 `Project`를 돌려준다.
//! 부모 규칙에 어긋나거나 대상이 없으면 `None`(아무 일도 일어나지 않음).

use crate::model::{Annex, AnnexKind, FileRef, Kind, Node, NodeId, Num, Project, find};
use crate::rules::{can_be_child, in_chain, lower, upper};

type TreePath = Vec<usize>;

fn path_of(nodes: &[Node], id: NodeId) -> Option<TreePath> {
    for (i, n) in nodes.iter().enumerate() {
        if n.id == id {
            return Some(vec![i]);
        }
        if let Some(mut p) = path_of(&n.children, id) {
            p.insert(0, i);
            return Some(p);
        }
    }
    None
}

fn list_mut<'a>(body: &'a mut Vec<Node>, parent_path: &[usize]) -> &'a mut Vec<Node> {
    parent_path
        .iter()
        .fold(body, |list, &i| &mut list[i].children)
}

fn node_at<'a>(body: &'a [Node], path: &[usize]) -> &'a Node {
    let (first, rest) = path.split_first().expect("빈 경로");
    rest.iter().fold(&body[*first], |n, &i| &n.children[i])
}

fn node_mut<'a>(body: &'a mut [Node], path: &[usize]) -> &'a mut Node {
    let (first, rest) = path.split_first().expect("빈 경로");
    rest.iter()
        .fold(&mut body[*first], |n, &i| &mut n.children[i])
}

fn parent_kind(body: &[Node], path: &[usize]) -> Option<Kind> {
    (path.len() > 1).then(|| node_at(body, &path[..path.len() - 1]).kind.clone())
}

fn take_id(p: &mut Project) -> NodeId {
    let id = p.next_id;
    p.next_id += 1;
    id
}

fn blank(p: &mut Project, kind: Kind) -> Node {
    let id = take_id(p);
    let mut n = Node::new(id, kind.clone());
    if kind == Kind::Jo {
        n.children.push(Node::new(take_id(p), Kind::Hang));
    }
    n
}

/// 부모(None = 최상위) 아래 `index` 자리에 새 노드. 새 조에는 빈 항 하나가 딸린다.
pub fn insert_at(
    p: &Project,
    parent: Option<NodeId>,
    index: usize,
    kind: Kind,
) -> Option<(Project, NodeId)> {
    let mut out = p.clone();
    let parent_path = match parent {
        Some(pid) => Some(path_of(&out.revised.body, pid)?),
        None => None,
    };
    let pkind = parent_path
        .as_ref()
        .map(|pp| node_at(&out.revised.body, pp).kind.clone());
    if !can_be_child(&kind, pkind.as_ref()) {
        return None;
    }
    let node = blank(&mut out, kind);
    let id = node.id;
    let list = list_mut(&mut out.revised.body, parent_path.as_deref().unwrap_or(&[]));
    if index > list.len() {
        return None;
    }
    list.insert(index, node);
    Some((out, id))
}

/// 맨 앞 조로 새 조: 첫 조와 같은 부모(제1장 등) 안 그 앞. 조가 없으면 맨 앞.
pub fn insert_first_jo(p: &Project) -> Option<(Project, NodeId)> {
    fn first_jo(nodes: &[Node], parent: Option<NodeId>) -> Option<(Option<NodeId>, usize)> {
        nodes.iter().enumerate().find_map(|(i, n)| match n.kind {
            Kind::Jo => Some((parent, i)),
            Kind::Pyeon | Kind::Jang | Kind::Jeol | Kind::Gwan => first_jo(&n.children, Some(n.id)),
            _ => None,
        })
    }
    let (parent, index) = first_jo(&p.revised.body, None).unwrap_or((None, 0));
    insert_at(p, parent, index, Kind::Jo)
}

/// 같은 부모 안 바로 뒤에 새 노드.
pub fn insert_after(p: &Project, id: NodeId, kind: Kind) -> Option<(Project, NodeId)> {
    let path = path_of(&p.revised.body, id)?;
    let parent = (path.len() > 1).then(|| node_at(&p.revised.body, &path[..path.len() - 1]).id);
    insert_at(p, parent, path[path.len() - 1] + 1, kind)
}

fn edit(p: &Project, id: NodeId, f: impl FnOnce(&mut Node)) -> Option<Project> {
    let mut out = p.clone();
    let path = path_of(&out.revised.body, id)?;
    f(node_mut(&mut out.revised.body, &path));
    Some(out)
}

pub fn set_text(p: &Project, id: NodeId, text: &str) -> Option<Project> {
    edit(p, id, |n| n.text = text.to_string())
}

pub fn set_title(p: &Project, id: NodeId, title: Option<&str>) -> Option<Project> {
    edit(p, id, |n| n.title = title.map(str::to_string))
}

pub fn set_shift_after(p: &Project, id: NodeId, on: bool) -> Option<Project> {
    edit(p, id, |n| n.shift_after = on)
}

/// 현행에 있던 노드는 자리를 남기고(「제5조 삭제」), 새로 넣은 노드는 아예 뺀다.
pub fn delete(p: &Project, id: NodeId) -> Option<Project> {
    if find(&p.current.body, id).is_none() {
        let mut out = p.clone();
        let path = path_of(&out.revised.body, id)?;
        let (last, parent) = path.split_last().unwrap();
        list_mut(&mut out.revised.body, parent).remove(*last);
        return Some(out);
    }
    edit(p, id, |n| {
        n.deleted = true;
        n.text.clear();
        n.title = None;
        n.children.clear();
    })
}

/// 현행 내용으로 되돌리기. 지운 자식은 개정안 다른 곳에 없는 것만 되살린다.
pub fn restore(p: &Project, id: NodeId) -> Option<Project> {
    let cur = find(&p.current.body, id)?.clone();
    let mut out = p.clone();
    let path = path_of(&out.revised.body, id)?;
    let mut kids = cur.children.clone();
    retain_absent(&mut kids, &out.revised.body);
    let n = node_mut(&mut out.revised.body, &path);
    n.title = cur.title;
    n.text = cur.text;
    n.deleted = cur.deleted;
    if n.children.is_empty() {
        n.children = kids;
    }
    Some(out)
}

fn retain_absent(nodes: &mut Vec<Node>, revised: &[Node]) {
    nodes.retain(|n| find(revised, n.id).is_none());
    for n in nodes {
        retain_absent(&mut n.children, revised);
    }
}

fn swap(p: &Project, id: NodeId, up: bool) -> Option<Project> {
    let mut out = p.clone();
    let path = path_of(&out.revised.body, id)?;
    let (&i, parent) = path.split_last().unwrap();
    let list = list_mut(&mut out.revised.body, parent);
    let j = if up { i.checked_sub(1)? } else { i + 1 };
    if j >= list.len() {
        return None;
    }
    list.swap(i, j);
    Some(out)
}

pub fn move_up(p: &Project, id: NodeId) -> Option<Project> {
    swap(p, id, true)
}

pub fn move_down(p: &Project, id: NodeId) -> Option<Project> {
    swap(p, id, false)
}

/// 노드와 딸린 줄의 단계를 한 칸씩 바꾼다. 사슬 밖 단계(Text 등)는 그대로.
fn restep(n: &Node, step: fn(&Kind) -> Option<Kind>) -> Option<Node> {
    let mut out = n.clone();
    if in_chain(&n.kind) {
        out.kind = step(&n.kind)?;
    }
    out.children = n
        .children
        .iter()
        .map(|c| restep(c, step))
        .collect::<Option<_>>()?;
    Some(out)
}

/// 새 ID를 아래 줄까지 모두 새로 단다(옮겨 넣는 사본).
fn fresh_ids(p: &mut Project, n: &mut Node) {
    n.id = take_id(p);
    n.number = None;
    for c in &mut n.children {
        fresh_ids(p, c);
    }
}

/// ID와 번호를 빼고 같은 내용인가.
fn same_content(a: &Node, b: &Node) -> bool {
    a.kind == b.kind
        && a.title == b.title
        && a.text == b.text
        && a.deleted == b.deleted
        && a.children.len() == b.children.len()
        && a.children
            .iter()
            .zip(&b.children)
            .all(|(x, y)| same_content(x, y))
}

/// 단계를 바꿔 옮기는 노드. 현행에 있던 노드는 그 자리에 「삭제」 자리를 남기고(「제2호 삭제」),
/// 옮겨 가는 것은 새 ID 사본이다(「제1호에 가목을 신설」). 번호가 비지 않고 개정문으로 나타낼 수 있다.
/// 돌려줌: (옛 자리에 둘 것, 옮겨 갈 것).
fn leave_slot(p: &mut Project, n: &Node, moved: Node) -> (Option<Node>, Node) {
    if find(&p.current.body, n.id).is_none() {
        return (None, moved);
    }
    let mut slot = n.clone();
    slot.deleted = true;
    slot.text.clear();
    slot.title = None;
    slot.children.clear();
    let mut copy = moved;
    fresh_ids(p, &mut copy);
    (Some(slot), copy)
}

/// 옮겨 갈 자리 옆이 그 노드가 떠나며 남긴 「삭제」 자리면(내렸다 다시 올림) 현행대로 되살린다.
fn back_home(p: &Project, list: &mut [Node], at: usize, moved: &Node) -> bool {
    for i in [Some(at), at.checked_sub(1)].into_iter().flatten() {
        let Some(slot) = list.get(i) else { continue };
        if !slot.deleted
            || find(&p.revised.body, moved.id).is_none()
            || find(&p.current.body, moved.id).is_some()
        {
            continue;
        }
        if let Some(cur) = find(&p.current.body, slot.id)
            && same_content(cur, moved)
        {
            list[i] = cur.clone();
            return true;
        }
    }
    false
}

/// 한 단계 아래로: 바로 위 형제의 마지막 자식이 된다.
pub fn demote(p: &Project, id: NodeId) -> Option<Project> {
    let mut out = p.clone();
    let path = path_of(&out.revised.body, id)?;
    let (&i, parent) = path.split_last().unwrap();
    let prev_i = i.checked_sub(1)?;
    let list = list_mut(&mut out.revised.body, parent);
    // 삭제 자리 아래에는 넣을 수 없다(「제2호에 가목을 신설」하면 지운 호에 목이 생긴다).
    if list[i].deleted || list[prev_i].deleted {
        return None;
    }
    let moved = restep(&list[i], lower)?;
    if !can_be_child(&moved.kind, Some(&list[prev_i].kind)) {
        return None;
    }
    let original = list[i].clone();
    let at = list[prev_i].children.len();
    if back_home(p, &mut list[prev_i].children, at, &moved) {
        list.remove(i);
        return Some(out);
    }
    let (slot, moved) = leave_slot(&mut out, &original, moved);
    let list = list_mut(&mut out.revised.body, parent);
    match slot {
        Some(s) => list[i] = s,
        None => {
            list.remove(i);
        }
    }
    list[prev_i].children.push(moved);
    Some(out)
}

/// 한 단계 위로: 부모의 바로 뒤 형제가 된다. 뒤따르던 형제는 원래 부모에 남는다.
pub fn promote(p: &Project, id: NodeId) -> Option<Project> {
    let mut out = p.clone();
    let path = path_of(&out.revised.body, id)?;
    if path.len() < 2 {
        return None;
    }
    let (&i, parent) = path.split_last().unwrap();
    let original = node_at(&out.revised.body, &path).clone();
    if original.deleted {
        return None;
    }
    let moved = restep(&original, upper)?;
    if !can_be_child(&moved.kind, parent_kind(&out.revised.body, parent).as_ref()) {
        return None;
    }
    let (&pi, grand) = parent.split_last().unwrap();
    if back_home(p, list_mut(&mut out.revised.body, grand), pi + 1, &moved) {
        list_mut(&mut out.revised.body, parent).remove(i);
        return Some(out);
    }
    let (slot, moved) = leave_slot(&mut out, &original, moved);
    let kids = list_mut(&mut out.revised.body, parent);
    match slot {
        Some(s) => kids[i] = s,
        None => {
            kids.remove(i);
        }
    }
    list_mut(&mut out.revised.body, grand).insert(pi + 1, moved);
    Some(out)
}

/// 끌어 옮기기. `index`는 옮기기 전 새 부모 목록 기준.
pub fn move_to(
    p: &Project,
    id: NodeId,
    new_parent: Option<NodeId>,
    index: usize,
) -> Option<Project> {
    if new_parent == Some(id) {
        return None;
    }
    let mut out = p.clone();
    let path = path_of(&out.revised.body, id)?;
    let target = match new_parent {
        Some(pid) => Some(path_of(&out.revised.body, pid)?),
        None => None,
    };
    let target = target.unwrap_or_default();
    if target.starts_with(&path) {
        return None; // 제 딸린 줄 안으로는 못 옮긴다
    }
    let tkind = (!target.is_empty()).then(|| node_at(&out.revised.body, &target).kind.clone());
    let node = node_at(&out.revised.body, &path).clone();
    if !can_be_child(&node.kind, tkind.as_ref())
        || index > list_mut(&mut out.revised.body, &target).len()
    {
        return None;
    }
    let (&i, parent) = path.split_last().unwrap();
    // 빼기 전에 뒤에서 앞으로 영향받는 대상 경로를 맞춘다.
    let mut target = target;
    let mut index = index;
    if parent == target.as_slice() && i < index {
        index -= 1;
    } else if target.len() > parent.len() && target.starts_with(parent) && target[parent.len()] > i
    {
        target[parent.len()] -= 1;
    }
    list_mut(&mut out.revised.body, parent).remove(i);
    list_mut(&mut out.revised.body, &target).insert(index, node);
    Some(out)
}

pub fn add_annex(
    p: &Project,
    kind: AnnexKind,
    number: Num,
    title: &str,
    file: Option<FileRef>,
) -> (Project, NodeId) {
    let mut out = p.clone();
    let id = take_id(&mut out);
    out.revised.annexes.push(Annex {
        id,
        kind,
        number,
        title: title.into(),
        text: String::new(),
        file,
        deleted: false,
        content: None,
    });
    (out, id)
}

pub fn replace_annex_file(p: &Project, id: NodeId, file: FileRef) -> Option<Project> {
    let mut out = p.clone();
    out.revised.annexes.iter_mut().find(|a| a.id == id)?.file = Some(file);
    Some(out)
}

/// 별표ㆍ서식 종류ㆍ번호ㆍ제목 바꾸기.
pub fn set_annex(
    p: &Project,
    id: NodeId,
    kind: AnnexKind,
    number: Num,
    title: &str,
) -> Option<Project> {
    let mut out = p.clone();
    let a = out
        .revised
        .annexes
        .iter_mut()
        .find(|a| a.id == id && !a.deleted)?;
    a.kind = kind;
    a.number = number;
    a.title = title.to_string();
    Some(out)
}

pub fn delete_annex(p: &Project, id: NodeId) -> Option<Project> {
    let mut out = p.clone();
    let i = out.revised.annexes.iter().position(|a| a.id == id)?;
    if p.current.annexes.iter().any(|a| a.id == id) {
        out.revised.annexes[i].deleted = true;
    } else {
        out.revised.annexes.remove(i);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Doc, LawKind, WorkKind};

    fn node(id: NodeId, kind: Kind, children: Vec<Node>) -> Node {
        let mut n = Node::new(id, kind);
        n.text = format!("글{id}");
        n.children = children;
        n
    }

    /// 제1조 ①(1. 2.) ②, 제2조 ①
    fn project() -> Project {
        let body = vec![
            node(
                1,
                Kind::Jo,
                vec![
                    node(
                        2,
                        Kind::Hang,
                        vec![node(3, Kind::Ho, vec![]), node(4, Kind::Ho, vec![])],
                    ),
                    node(5, Kind::Hang, vec![]),
                ],
            ),
            node(6, Kind::Jo, vec![node(7, Kind::Hang, vec![])]),
        ];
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
            100,
        )
    }

    fn shape(nodes: &[Node]) -> String {
        nodes
            .iter()
            .map(|n| {
                if n.children.is_empty() {
                    n.id.to_string()
                } else {
                    format!("{}({})", n.id, shape(&n.children))
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn insert_jo_brings_empty_hang_and_keeps_original() {
        let p = project();
        let (q, id) = insert_after(&p, 1, Kind::Jo).unwrap();
        assert_eq!(id, 100);
        assert_eq!(shape(&q.revised.body), "1(2(3 4) 5) 100(101) 6(7)");
        assert_eq!(q.next_id, 102);
        assert_eq!(p, project());
    }

    #[test]
    fn parent_rule_blocks_bad_insert() {
        let p = project();
        assert!(insert_after(&p, 3, Kind::Hang).is_none());
        assert!(insert_at(&p, None, 0, Kind::Hang).is_none());
    }

    #[test]
    fn delete_existing_keeps_slot_new_is_removed() {
        let p = project();
        let q = delete(&p, 2).unwrap();
        let h = find(&q.revised.body, 2).unwrap();
        assert!(h.deleted && h.children.is_empty() && h.text.is_empty());
        let (q, id) = insert_after(&p, 5, Kind::Hang).unwrap();
        let q = delete(&q, id).unwrap();
        assert_eq!(q.revised.body, p.revised.body);
    }

    #[test]
    fn restore_brings_back_children() {
        let p = project();
        let q = restore(&delete(&p, 2).unwrap(), 2).unwrap();
        assert_eq!(q.revised.body, p.revised.body);
    }

    #[test]
    fn demote_and_promote() {
        let p = project();
        // ②를 한 단계 내리면 ①의 마지막 호(새 사본 100). 현행에 있던 ② 자리는 「② 삭제」로 남는다.
        let q = demote(&p, 5).unwrap();
        assert_eq!(shape(&q.revised.body), "1(2(3 4 100) 5) 6(7)");
        assert_eq!(find(&q.revised.body, 100).unwrap().kind, Kind::Ho);
        assert!(find(&q.revised.body, 5).unwrap().deleted);
        // 다시 올리면 남긴 자리로 돌아가 처음과 같다
        let r = promote(&q, 100).unwrap();
        assert_eq!(r.revised.body, p.revised.body);
        // 1.을 올리면 뒤 2.는 ①에 남고 1. 자리는 「1. 삭제」
        let s = promote(&p, 3).unwrap();
        assert_eq!(shape(&s.revised.body), "1(2(3 4) 100 5) 6(7)");
        assert!(find(&s.revised.body, 3).unwrap().deleted);
        // 맨 앞 형제는 내릴 수 없다
        assert!(demote(&p, 2).is_none());
        assert!(promote(&p, 2).is_none());
        // 바로 위가 삭제 자리면 그 아래로 내릴 수 없다(가평군 군계획 조례 「2. 삭제」 뒤 3.)
        let mut d = p.clone();
        d.revised.body[0].children[0].children[0].deleted = true;
        assert!(demote(&d, 4).is_none());
    }

    #[test]
    fn demote_carries_children_down() {
        let p = project();
        assert!(demote(&p, 6).is_none(), "조는 단계 사슬 밖");
        // 호가 딸린 ②를 ① 밑으로 내리면 ②는 호, 딸린 호는 목
        let (q, _) = insert_at(&p, Some(5), 0, Kind::Ho).unwrap();
        let q = demote(&q, 5).unwrap();
        let moved = find(&q.revised.body, 101).unwrap();
        assert_eq!(
            (moved.kind.clone(), moved.children[0].kind.clone()),
            (Kind::Ho, Kind::Mok)
        );
    }

    #[test]
    fn moves() {
        let p = project();
        assert_eq!(
            shape(&move_down(&p, 1).unwrap().revised.body),
            "6(7) 1(2(3 4) 5)"
        );
        assert!(move_up(&p, 1).is_none());
        // 1.을 제2조 ① 아래로
        let q = move_to(&p, 3, Some(7), 0).unwrap();
        assert_eq!(shape(&q.revised.body), "1(2(4) 5) 6(7(3))");
        // 같은 목록 안 뒤로
        let q = move_to(&p, 3, Some(2), 2).unwrap();
        assert_eq!(shape(&q.revised.body), "1(2(4 3) 5) 6(7)");
        // 제 딸린 줄 안으로는 안 됨
        assert!(move_to(&p, 2, Some(3), 0).is_none());
        assert!(move_to(&p, 2, None, 2).is_none(), "항은 최상위로 못 간다");
        // 앞 형제 안에서 뒤 형제 안으로: 경로 보정
        let q = move_to(&p, 3, Some(7), 0).unwrap();
        assert_eq!(find(&q.revised.body, 7).unwrap().children[0].id, 3);
        let q = move_to(&p, 1, None, 2).unwrap();
        assert_eq!(shape(&q.revised.body), "6(7) 1(2(3 4) 5)");
    }

    #[test]
    fn annex_rename_keeps_file_and_refuses_deleted() {
        let (p, id) = add_annex(
            &project(),
            AnnexKind::Seosik,
            Num::new(1, 0),
            "신청서",
            Some("a.hwpx".into()),
        );
        let q = set_annex(&p, id, AnnexKind::Seosik, Num::new(2, 0), "변경 신청서").unwrap();
        let a = q.revised.annexes.iter().find(|a| a.id == id).unwrap();
        assert_eq!(
            (a.number, a.title.as_str(), a.file.as_deref()),
            (Num::new(2, 0), "변경 신청서", Some("a.hwpx"))
        );
        let gone = delete_annex(&q, id).unwrap();
        assert!(set_annex(&gone, id, AnnexKind::Seosik, Num::new(3, 0), "x").is_none());
    }
}
