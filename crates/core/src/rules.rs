//! 부모 규칙과 단계 사슬. `docs/backend-design.md` 3.3, 6.2.

use crate::model::Kind;

/// `parent`가 None이면 최상위.
pub fn can_be_child(child: &Kind, parent: Option<&Kind>) -> bool {
    use Kind::*;
    match child {
        Pyeon => parent.is_none(),
        Jang => matches!(parent, None | Some(Pyeon)),
        Jeol => matches!(parent, Some(Jang)),
        Gwan => matches!(parent, Some(Jeol)),
        Jo => matches!(parent, None | Some(Pyeon | Jang | Jeol | Gwan)),
        Hang => matches!(parent, Some(Jo)),
        Ho => matches!(parent, Some(Jo | Hang)),
        Mok => matches!(parent, Some(Ho)),
        Sub1 => matches!(parent, Some(Mok)),
        Sub2 => matches!(parent, Some(Sub1)),
        Sub3 => matches!(parent, Some(Sub2)),
        Sub4 => matches!(parent, Some(Sub3)),
        Text | Table | Image(_) | Free(_) => true,
    }
}

const CHAIN: [Kind; 7] = [
    Kind::Hang,
    Kind::Ho,
    Kind::Mok,
    Kind::Sub1,
    Kind::Sub2,
    Kind::Sub3,
    Kind::Sub4,
];

pub fn in_chain(k: &Kind) -> bool {
    chain_pos(k).is_some()
}

fn chain_pos(k: &Kind) -> Option<usize> {
    CHAIN.iter().position(|c| c == k)
}

/// 한 단계 아래 단계. 사슬 밖이거나 맨 아래면 None.
pub fn lower(k: &Kind) -> Option<Kind> {
    chain_pos(k).and_then(|i| CHAIN.get(i + 1).cloned())
}

/// 한 단계 위 단계. 항이거나 사슬 밖이면 None.
pub fn upper(k: &Kind) -> Option<Kind> {
    chain_pos(k)
        .and_then(|i| i.checked_sub(1))
        .map(|i| CHAIN[i].clone())
}

/// 같은 부모 안에서 뒤 번호가 밀리는 단계(가지번호 없음). 나머지는 가지번호.
pub fn is_positional(k: &Kind) -> bool {
    matches!(k, Kind::Hang | Kind::Mok | Kind::Sub2 | Kind::Sub4)
}
