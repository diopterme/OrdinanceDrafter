//! 개정안 번호 계산. `docs/backend-design.md` 5절, `docs/implementation-plan.md` 1단계 세부.

use std::collections::HashMap;

use crate::model::{Doc, Kind, Node, NodeId, Num, WorkKind, walk};
use crate::rules::is_positional;
use crate::status::in_lis;

/// 번호를 함께 세는 묶음 열쇠. 조는 법 전체 하나, 나머지는 (부모, 단계).
#[derive(Clone, PartialEq, Eq, Hash)]
enum GroupKey {
    AllJo,
    Siblings(Option<NodeId>, Kind),
}

fn groups(doc: &Doc) -> Vec<(GroupKey, Vec<&Node>)> {
    let mut order: Vec<GroupKey> = Vec::new();
    let mut map: HashMap<GroupKey, Vec<&Node>> = HashMap::new();
    let mut push = |key: GroupKey, n| {
        if !map.contains_key(&key) {
            order.push(key.clone());
        }
        map.entry(key).or_default().push(n);
    };
    walk(&doc.body, &mut |n, parent| {
        if !n.kind.is_numbered() {
            return;
        }
        let key = if n.kind == Kind::Jo {
            GroupKey::AllJo
        } else {
            GroupKey::Siblings(parent.map(|p| p.id), n.kind.clone())
        };
        push(key, n);
    });
    order
        .into_iter()
        .map(|k| (k.clone(), map.remove(&k).unwrap()))
        .collect()
}

/// 개정안의 노드별 번호. 번호 없는 단계(Text 등)와 제정·전부개정의 삭제 자리는 빠진다.
pub fn revised_numbers(current: &Doc, revised: &Doc, work: WorkKind) -> HashMap<NodeId, Num> {
    let mut out = HashMap::new();
    let renumber_all = matches!(work, WorkKind::Enactment | WorkKind::Full);
    let cur_groups: HashMap<GroupKey, HashMap<NodeId, (usize, Num)>> = groups(current)
        .into_iter()
        .map(|(k, nodes)| {
            let m = nodes
                .iter()
                .enumerate()
                .map(|(i, n)| (n.id, (i, n.number.unwrap_or_default())))
                .collect();
            (k, m)
        })
        .collect();

    for (key, nodes) in groups(revised) {
        if renumber_all {
            let live = nodes.iter().filter(|n| !n.deleted);
            for (i, n) in live.enumerate() {
                out.insert(n.id, Num::new(i as u32 + 1, 0));
            }
            continue;
        }
        let kind = nodes[0].kind.clone();
        let empty = HashMap::new();
        let cur = cur_groups.get(&key).unwrap_or(&empty);
        if is_positional(&kind) {
            for (id, num) in positional_numbers(&nodes, cur) {
                out.insert(id, num);
            }
            continue;
        }
        for (id, num) in branch_numbers(&nodes, cur) {
            out.insert(id, num);
        }
    }
    out
}

/// 자리 번호 단계(항·목 …)의 일부개정 번호. 현행 칸은 현행 번호에 앞에 새로 넣은 수만큼 더한다.
/// 받은 원문 번호가 ①부터가 아니거나(②ㆍ③ …) 겹쳐도(숨은 ① 뒤에 ①) 고치지 않으면 번호 변경이 생기지 않게.
/// 현행 칸 순서를 바꿨으면(맞바꿈) 자리대로 다시 센다.
fn positional_numbers(nodes: &[&Node], cur: &HashMap<NodeId, (usize, Num)>) -> Vec<(NodeId, Num)> {
    let order: Vec<usize> = nodes
        .iter()
        .filter_map(|n| cur.get(&n.id).map(|&(i, _)| i))
        .collect();
    let first = nodes
        .iter()
        .find_map(|n| cur.get(&n.id))
        .map_or(1, |&(_, c)| c.main.max(1));
    if !order.windows(2).all(|w| w[0] < w[1]) {
        return nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id, Num::new(first + i as u32, 0)))
            .collect();
    }
    let mut out = Vec::with_capacity(nodes.len());
    let (mut added, mut last) = (0u32, first.saturating_sub(1));
    for n in nodes {
        let main = match cur.get(&n.id) {
            Some(&(_, c)) => c.main.max(1) + added,
            None => {
                added += 1;
                last + 1
            }
        };
        last = main;
        out.push((n.id, Num::new(main, 0)));
    }
    out
}

/// 가지번호 단계(편·장·절·관·조·호·`1)`·`(1)`)의 일부개정 번호.
fn branch_numbers(nodes: &[&Node], cur: &HashMap<NodeId, (usize, Num)>) -> Vec<(NodeId, Num)> {
    // 제자리: 현행 같은 묶음에 있고 현행 순서를 지키는 가장 긴 부분열에 드는 노드.
    let existing: Vec<(usize, usize)> = nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| cur.get(&n.id).map(|&(ci, _)| (i, ci)))
        .collect();
    let seq: Vec<usize> = existing.iter().map(|&(_, ci)| ci).collect();
    let mut in_place: Vec<Option<Num>> = vec![None; nodes.len()];
    for (&(i, _), keep) in existing.iter().zip(in_lis(&seq)) {
        if keep {
            in_place[i] = Some(cur[&nodes[i].id].1);
        }
    }

    // 「뒤 번호 밀기」를 켜고 옮긴 노드는 옛 자리를 비우지 않고 당겨 채운다(맞바꿈 [기준 p.764]).
    // ponytail: 가지번호(제2호의2)를 옮길 때의 빈 가지는 당기지 않는다. 필요하면 branch_shift처럼 가지별로 센다.
    let vacated: Vec<u32> = nodes
        .iter()
        .zip(&in_place)
        .filter(|(n, p)| n.shift_after && p.is_none())
        .filter_map(|(n, _)| cur.get(&n.id).map(|&(_, c)| c))
        .filter(|c| c.branch == 0)
        .map(|c| c.main)
        .collect();
    let below = |m: u32| vacated.iter().filter(|&&v| v < m).count() as u32;
    let mut main_shift = 0u32;
    let mut branch_shift: HashMap<u32, u32> = HashMap::new();
    let shifted = |c: Num, main_shift: u32, branch_shift: &HashMap<u32, u32>| Num {
        main: (c.main + main_shift).saturating_sub(below(c.main)),
        branch: if c.branch > 0 {
            c.branch + branch_shift.get(&c.main).copied().unwrap_or(0)
        } else {
            0
        },
    };

    let mut out = Vec::with_capacity(nodes.len());
    let mut last: Option<Num> = None;
    for (i, n) in nodes.iter().enumerate() {
        let num = if let Some(c) = in_place[i] {
            shifted(c, main_shift, &branch_shift)
        } else {
            let next = in_place[i + 1..].iter().flatten().next().copied();
            let next_now = next.map(|c| shifted(c, main_shift, &branch_shift));
            let candidate = last.map(|l| Num::new(l.main, l.branch.max(1) + 1));
            let fits = match (candidate, next_now) {
                (_, None) => true,
                (None, Some(_)) => false,
                (Some(c), Some(nx)) => nx.main > c.main || nx.branch > c.branch,
            };
            match (next, next_now) {
                (Some(orig), Some(nx)) if n.shift_after || !fits => {
                    if orig.branch == 0 {
                        main_shift += 1;
                    } else {
                        *branch_shift.entry(orig.main).or_default() += 1;
                    }
                    nx
                }
                (None, _) => Num::new(last.map_or(1, |l| l.main + 1), 0),
                _ => candidate.expect("fits가 참이면 앞 번호가 있다"),
            }
        };
        last = Some(num);
        out.push((n.id, num));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(id: NodeId, kind: Kind, num: Option<Num>) -> Node {
        let mut x = Node::new(id, kind);
        x.number = num;
        x
    }
    fn jo(id: NodeId, main: u32, branch: u32) -> Node {
        n(id, Kind::Jo, Some(Num::new(main, branch)))
    }
    fn doc(body: Vec<Node>) -> Doc {
        Doc {
            body,
            ..Default::default()
        }
    }
    fn nums(cur: &Doc, rev: &Doc, ids: &[NodeId]) -> Vec<(u32, u32)> {
        let m = revised_numbers(cur, rev, WorkKind::Partial);
        ids.iter().map(|id| (m[id].main, m[id].branch)).collect()
    }

    #[test]
    fn insert_between_gets_branch() {
        let cur = doc(vec![jo(1, 1, 0), jo(2, 2, 0), jo(3, 3, 0)]);
        let mut rev = cur.clone();
        rev.body.insert(2, n(10, Kind::Jo, None));
        rev.body.insert(3, n(11, Kind::Jo, None));
        assert_eq!(
            nums(&cur, &rev, &[1, 2, 10, 11, 3]),
            vec![(1, 0), (2, 0), (2, 2), (2, 3), (3, 0)]
        );
    }

    #[test]
    fn append_at_end_gets_next() {
        let cur = doc(vec![jo(1, 1, 0), jo(2, 2, 0)]);
        let mut rev = cur.clone();
        rev.body.push(n(10, Kind::Jo, None));
        rev.body.push(n(11, Kind::Jo, None));
        assert_eq!(nums(&cur, &rev, &[10, 11]), vec![(3, 0), (4, 0)]);
    }

    #[test]
    fn shift_after_pushes_following_mains() {
        // 제4조 및 제5조를 각각 제5조 및 제6조로 하고, 제4조를 신설
        let cur = doc(vec![jo(3, 3, 0), jo(4, 4, 0), jo(5, 5, 0), jo(6, 5, 2)]);
        let mut rev = cur.clone();
        let mut new = n(10, Kind::Jo, None);
        new.shift_after = true;
        rev.body.insert(1, new);
        assert_eq!(
            nums(&cur, &rev, &[3, 10, 4, 5, 6]),
            vec![(3, 0), (4, 0), (5, 0), (6, 0), (6, 2)]
        );
    }

    #[test]
    fn shift_between_branches_pushes_branches_only() {
        // 제77조의2부터를 각각 제77조의3부터로 하고, 제77조의2를 신설
        let cur = doc(vec![jo(1, 77, 0), jo(2, 77, 2), jo(3, 77, 3), jo(4, 78, 0)]);
        let mut rev = cur.clone();
        let mut new = n(10, Kind::Jo, None);
        new.shift_after = true;
        rev.body.insert(1, new);
        assert_eq!(
            nums(&cur, &rev, &[1, 10, 2, 3, 4]),
            vec![(77, 0), (77, 2), (77, 3), (77, 4), (78, 0)]
        );
    }

    #[test]
    fn no_branch_slot_falls_back_to_shift() {
        let cur = doc(vec![jo(1, 3, 0), jo(2, 3, 2)]);
        let mut rev = cur.clone();
        rev.body.insert(1, n(10, Kind::Jo, None));
        assert_eq!(nums(&cur, &rev, &[1, 10, 2]), vec![(3, 0), (3, 2), (3, 3)]);
        let mut rev = cur.clone();
        rev.body.insert(0, n(11, Kind::Jo, None));
        assert_eq!(nums(&cur, &rev, &[11, 1, 2]), vec![(3, 0), (4, 0), (4, 2)]);
    }

    #[test]
    fn moved_jo_numbered_like_new() {
        let cur = doc(vec![
            jo(1, 1, 0),
            jo(2, 2, 0),
            jo(3, 3, 0),
            jo(4, 4, 0),
            jo(5, 5, 0),
        ]);
        let mut rev = cur.clone();
        let j5 = rev.body.remove(4);
        rev.body.insert(2, j5);
        assert_eq!(nums(&cur, &rev, &[2, 5, 3]), vec![(2, 0), (2, 2), (3, 0)]);
    }

    #[test]
    fn moved_with_shift_takes_the_slot_and_closes_the_gap() {
        // 맞바꿈: 제1호를 제2호 뒤로 옮기고 뒤 번호 밀기 → 제2호가 제1호, 옮긴 것이 제2호
        let cur = doc(vec![jo(1, 1, 0), jo(2, 2, 0), jo(3, 3, 0)]);
        let mut rev = cur.clone();
        let mut a = rev.body.remove(0);
        a.shift_after = true;
        rev.body.insert(1, a);
        assert_eq!(nums(&cur, &rev, &[2, 1, 3]), vec![(1, 0), (2, 0), (3, 0)]);
        // 제5조를 제3조 자리로: 제3조ㆍ제4조가 하나씩 밀리고 제6조는 그대로
        let cur = doc((1..=6).map(|i| jo(i, i, 0)).collect());
        let mut rev = cur.clone();
        let mut j5 = rev.body.remove(4);
        j5.shift_after = true;
        rev.body.insert(2, j5);
        assert_eq!(
            nums(&cur, &rev, &[1, 2, 5, 3, 4, 6]),
            vec![(1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0)]
        );
    }

    #[test]
    fn jo_counted_across_jang() {
        let mut j1 = n(100, Kind::Jang, Some(Num::new(1, 0)));
        j1.children = vec![jo(1, 1, 0), jo(2, 2, 0)];
        let mut j2 = n(200, Kind::Jang, Some(Num::new(2, 0)));
        j2.children = vec![jo(3, 3, 0)];
        let cur = doc(vec![j1, j2]);
        let mut rev = cur.clone();
        // 제2조를 제2장 맨 앞으로: 전체 조 순서는 같아 번호 그대로
        let moved = rev.body[0].children.remove(1);
        rev.body[1].children.insert(0, moved);
        rev.body[1].children.push(n(10, Kind::Jo, None));
        assert_eq!(
            nums(&cur, &rev, &[1, 2, 3, 10, 100, 200]),
            vec![(1, 0), (2, 0), (3, 0), (4, 0), (1, 0), (2, 0)]
        );
    }

    #[test]
    fn hang_inserted_pushes_following() {
        let mut j = jo(1, 1, 0);
        j.children = (1..=3)
            .map(|i| n(10 + i, Kind::Hang, Some(Num::new(i, 0))))
            .collect();
        j.children[2].deleted = true;
        let cur = doc(vec![j]);
        let mut rev = cur.clone();
        rev.body[0].children.insert(1, n(20, Kind::Hang, None));
        assert_eq!(
            nums(&cur, &rev, &[11, 20, 12, 13]),
            vec![(1, 0), (2, 0), (3, 0), (4, 0)]
        );
    }

    /// 받은 원문에 ①이 빠진 조(가평군 주민참여예산제 운영 조례 제22조: ②ㆍ③ㆍ④)는 고치지 않으면 번호도 그대로.
    #[test]
    fn hang_missing_first_keeps_numbers() {
        let mut j = jo(1, 22, 0);
        j.children = (2..=4)
            .map(|i| n(10 + i, Kind::Hang, Some(Num::new(i, 0))))
            .collect();
        let cur = doc(vec![j]);
        assert_eq!(
            nums(&cur, &cur.clone(), &[12, 13, 14]),
            vec![(2, 0), (3, 0), (4, 0)]
        );
        let mut rev = cur.clone();
        rev.body[0].children.insert(1, n(20, Kind::Hang, None));
        assert_eq!(
            nums(&cur, &rev, &[12, 20, 13, 14]),
            vec![(2, 0), (3, 0), (4, 0), (5, 0)]
        );
    }

    /// 받은 원문에 조 글(숨은 ①) 뒤에 ①이 또 와서 번호가 겹쳐도(괴산군 주차장특별회계 설치 조례 제4조) 고치지 않으면 그대로.
    #[test]
    fn duplicate_hang_numbers_kept() {
        let mut j = jo(1, 4, 0);
        j.children = [1, 1, 2]
            .iter()
            .enumerate()
            .map(|(k, &i)| n(10 + k as u32, Kind::Hang, Some(Num::new(i, 0))))
            .collect();
        let cur = doc(vec![j]);
        assert_eq!(
            nums(&cur, &cur.clone(), &[10, 11, 12]),
            vec![(1, 0), (1, 0), (2, 0)]
        );
    }

    #[test]
    fn full_rewrite_renumbers_and_drops_deleted() {
        let cur = doc(vec![jo(1, 1, 0), jo(2, 2, 0), jo(3, 2, 2)]);
        let mut rev = cur.clone();
        rev.body[1].deleted = true;
        let m = revised_numbers(&cur, &rev, WorkKind::Full);
        assert_eq!(
            (m[&1], m.get(&2), m[&3]),
            (Num::new(1, 0), None, Num::new(2, 0))
        );
    }
}
