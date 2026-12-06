//! 번호 기호 글자. 사용자는 기호를 치지 않는다(`docs/backend-design.md` 6.3).

use crate::model::{AnnexKind, Kind, Num};

const GANADA: [char; 14] = [
    '가', '나', '다', '라', '마', '바', '사', '아', '자', '차', '카', '타', '파', '하',
];
const GEONEODEO: [char; 14] = [
    '거', '너', '더', '러', '머', '버', '서', '어', '저', '처', '커', '터', '퍼', '허',
];

/// 1 → 가, 15 → 거. 범위 밖이면 숫자 그대로.
pub fn hangul_order(n: u32) -> String {
    let i = n as usize;
    match i {
        1..=14 => GANADA[i - 1].to_string(),
        15..=28 => GEONEODEO[i - 15].to_string(),
        _ => n.to_string(),
    }
}

/// 1 → ①. 50 넘으면 괄호 숫자.
pub fn circled(n: u32) -> String {
    let c = match n {
        1..=20 => char::from_u32(0x2460 + n - 1),
        21..=35 => char::from_u32(0x3251 + n - 21),
        36..=50 => char::from_u32(0x32B1 + n - 36),
        _ => None,
    };
    c.map_or_else(|| format!("({n})"), |c| c.to_string())
}

fn with_branch(n: Num, sep: &str) -> String {
    if n.branch > 0 {
        format!("{}{sep}{}", n.main, n.branch)
    } else {
        n.main.to_string()
    }
}

/// 제3조, 제3조의2.
fn je(n: Num, unit: &str) -> String {
    if n.branch > 0 {
        format!("제{}{unit}의{}", n.main, n.branch)
    } else {
        format!("제{}{unit}", n.main)
    }
}

/// 별표 2, 별표 2의2, 별지 제1호서식, 별지 제3호의2서식. 번호 0은 하나뿐인 것: 별표, 별지 서식.
/// [기준 p.740, 773]
pub fn annex_label(kind: &AnnexKind, n: Num) -> String {
    let b = if n.branch > 0 {
        format!("의{}", n.branch)
    } else {
        String::new()
    };
    match (kind, n.main) {
        (AnnexKind::Byeolpyo, 0) => "별표".into(),
        (AnnexKind::Byeolpyo, m) => format!("별표 {m}{b}"),
        (AnnexKind::Seosik | AnnexKind::Byeolji, 0) => "별지 서식".into(),
        (AnnexKind::Seosik | AnnexKind::Byeolji, m) => format!("별지 제{m}호{b}서식"),
    }
}

/// 조문 앞에 붙는 번호 글자. 번호 없는 단계는 빈 글자.
pub fn label(kind: &Kind, n: Num) -> String {
    match kind {
        Kind::Pyeon => je(n, "편"),
        Kind::Jang => je(n, "장"),
        Kind::Jeol => je(n, "절"),
        Kind::Gwan => je(n, "관"),
        Kind::Jo => je(n, "조"),
        Kind::Hang => circled(n.main),
        Kind::Ho => format!("{}.", with_branch(n, "의")),
        Kind::Mok => format!("{}.", hangul_order(n.main)),
        Kind::Sub1 => format!("{})", with_branch(n, "-")),
        Kind::Sub2 => format!("{})", hangul_order(n.main)),
        Kind::Sub3 => format!("({})", with_branch(n, "-")),
        Kind::Sub4 => format!("({})", hangul_order(n.main)),
        Kind::Free(sym) => sym.clone(),
        Kind::Text | Kind::Table | Kind::Image(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(label(&Kind::Jo, Num::new(3, 0)), "제3조");
        assert_eq!(label(&Kind::Jo, Num::new(3, 2)), "제3조의2");
        assert_eq!(label(&Kind::Jang, Num::new(2, 0)), "제2장");
        assert_eq!(label(&Kind::Jang, Num::new(2, 2)), "제2장의2");
        assert_eq!(label(&Kind::Pyeon, Num::new(1, 0)), "제1편");
        assert_eq!(label(&Kind::Hang, Num::new(2, 0)), "②");
        assert_eq!(label(&Kind::Hang, Num::new(21, 0)), "㉑");
        assert_eq!(label(&Kind::Hang, Num::new(36, 0)), "㊱");
        assert_eq!(label(&Kind::Ho, Num::new(1, 2)), "1의2.");
        assert_eq!(label(&Kind::Mok, Num::new(15, 0)), "거.");
        assert_eq!(label(&Kind::Sub1, Num::new(1, 2)), "1-2)");
        assert_eq!(label(&Kind::Sub4, Num::new(2, 0)), "(나)");
    }

    #[test]
    fn annex_labels() {
        assert_eq!(annex_label(&AnnexKind::Byeolpyo, Num::new(0, 0)), "별표");
        assert_eq!(
            annex_label(&AnnexKind::Byeolpyo, Num::new(2, 2)),
            "별표 2의2"
        );
        assert_eq!(annex_label(&AnnexKind::Seosik, Num::new(0, 0)), "별지 서식");
        assert_eq!(
            annex_label(&AnnexKind::Byeolji, Num::new(3, 2)),
            "별지 제3호의2서식"
        );
    }
}
