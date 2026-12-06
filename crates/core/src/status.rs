//! 상태 계산. `docs/backend-design.md` 4절.

use std::collections::HashMap;

use crate::model::{Doc, Node, NodeId, walk};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    New,
    Deleted,
    Kept { modified: bool, moved: bool },
}

/// 노드 하나가 놓인 자리: 부모와 형제 사이 순서.
pub(crate) struct Place {
    pub parent: Option<NodeId>,
    pub index: usize,
}

pub(crate) fn places(doc: &Doc) -> HashMap<NodeId, (Place, &Node)> {
    let mut out = HashMap::new();
    fn go<'a>(
        nodes: &'a [Node],
        parent: Option<NodeId>,
        out: &mut HashMap<NodeId, (Place, &'a Node)>,
    ) {
        for (index, n) in nodes.iter().enumerate() {
            out.insert(n.id, (Place { parent, index }, n));
            go(&n.children, Some(n.id), out);
        }
    }
    go(&doc.body, None, &mut out);
    out
}

/// 순서를 지키는 가장 긴 부분열에 드는 원소 표시.
// ponytail: O(n²). 형제 수·조 수(수천)에서는 충분하다. 느려지면 이분 탐색판으로.
pub(crate) fn in_lis(seq: &[usize]) -> Vec<bool> {
    let n = seq.len();
    let mut len = vec![1usize; n];
    let mut prev = vec![usize::MAX; n];
    for i in 0..n {
        for j in 0..i {
            if seq[j] < seq[i] && len[j] + 1 > len[i] {
                len[i] = len[j] + 1;
                prev[i] = j;
            }
        }
    }
    let mut keep = vec![false; n];
    let Some(mut i) = (0..n).max_by_key(|&i| (len[i], std::cmp::Reverse(i))) else {
        return keep;
    };
    loop {
        keep[i] = true;
        if prev[i] == usize::MAX {
            break;
        }
        i = prev[i];
    }
    keep
}

pub fn statuses(current: &Doc, revised: &Doc) -> HashMap<NodeId, Change> {
    let cur = places(current);
    let mut out = HashMap::new();
    let mut moved: HashMap<NodeId, bool> = HashMap::new();

    // 이동: 부모가 바뀐 것, 같은 부모 안에서 LIS 밖인 것.
    let mut sibling_groups: Vec<(Option<NodeId>, &[Node])> = vec![(None, &revised.body)];
    walk(&revised.body, &mut |n, _| {
        sibling_groups.push((Some(n.id), &n.children))
    });
    for (parent, kids) in sibling_groups {
        let mut same_parent = Vec::new();
        for k in kids {
            match cur.get(&k.id) {
                Some((p, _)) if p.parent == parent => same_parent.push((k.id, p.index)),
                Some(_) => {
                    moved.insert(k.id, true);
                }
                None => {}
            }
        }
        let seq: Vec<usize> = same_parent.iter().map(|&(_, i)| i).collect();
        for (&(id, _), keep) in same_parent.iter().zip(in_lis(&seq)) {
            moved.insert(id, !keep);
        }
    }

    walk(&revised.body, &mut |n, _| {
        let change = match cur.get(&n.id) {
            None => Change::New,
            Some((_, c)) if n.deleted && !c.deleted => Change::Deleted,
            Some((_, c)) => Change::Kept {
                modified: !n.deleted && (n.title != c.title || n.text != c.text),
                moved: moved.get(&n.id).copied().unwrap_or(false),
            },
        };
        out.insert(n.id, change);
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, Num};

    fn jo(id: NodeId, n: u32, text: &str) -> Node {
        let mut hang = Node::new(id * 100, Kind::Hang);
        hang.text = text.into();
        let mut jo = Node::new(id, Kind::Jo);
        jo.number = Some(Num::new(n, 0));
        jo.children = vec![hang];
        jo
    }

    #[test]
    fn lis_picks_longest_order() {
        assert_eq!(
            in_lis(&[0, 4, 1, 2, 3]),
            vec![true, false, true, true, true]
        );
        assert_eq!(in_lis(&[]), Vec::<bool>::new());
    }

    #[test]
    fn moving_one_jo_marks_only_that_jo() {
        let current = Doc {
            body: vec![jo(1, 1, "a"), jo(2, 2, "b"), jo(3, 3, "c"), jo(4, 4, "d")],
            ..Default::default()
        };
        let mut revised = current.clone();
        let j4 = revised.body.remove(3);
        revised.body.insert(1, j4);
        let s = statuses(&current, &revised);
        assert_eq!(
            s[&4],
            Change::Kept {
                modified: false,
                moved: true
            }
        );
        for id in [1, 2, 3] {
            assert_eq!(
                s[&id],
                Change::Kept {
                    modified: false,
                    moved: false
                }
            );
        }
    }

    #[test]
    fn new_deleted_modified() {
        let current = Doc {
            body: vec![jo(1, 1, "a"), jo(2, 2, "b")],
            ..Default::default()
        };
        let mut revised = current.clone();
        revised.body[0].children[0].text = "a2".into();
        revised.body[1].deleted = true;
        revised.body[1].children.clear();
        revised.body.push(jo(9, 0, "new"));
        let s = statuses(&current, &revised);
        assert_eq!(
            s[&100],
            Change::Kept {
                modified: true,
                moved: false
            }
        );
        assert_eq!(
            s[&1],
            Change::Kept {
                modified: false,
                moved: false
            }
        );
        assert_eq!(s[&2], Change::Deleted);
        assert_eq!(s[&9], Change::New);
        assert_eq!(s[&900], Change::New);
    }
}
