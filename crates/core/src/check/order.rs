//! 조 제목 차례: 새로 만들거나 전부 고치는 조례에서 조를 관례 차례로 두었는지 본다.
//! (목적) 다음에 (정의), (벌칙)ㆍ(과태료)는 맨 뒤 식이다. 기준표는 원본 `CheckTitleBody`(F-262 3절).

use std::sync::LazyLock;

use regex::Regex;

use super::Finding;
use crate::label::label;
use crate::model::{Kind, Node, Project, WorkKind, walk};
use crate::numbering::revised_numbers;

/// 차례대로. 한 줄이 한 자리이고, 같은 자리끼리는 앞뒤를 따지지 않는다.
/// 원본 표에서 둘을 고쳤다(2026-11-29 실제 조례 60건에 돌려 본 결과):
/// 허가ㆍ지정ㆍ위원회 묶음과 수수료ㆍ위임ㆍ위탁 묶음은 한 자리로 합쳤다(조례는 「관리사무의 위임」을 앞에 두는 일이 많다).
/// (적용)은 뺐다(조례에서는 본문 가운데의 「적용」 조에 걸린다).
const ORDER: [&str; 14] = [
    r"^목적$",
    r"^기본이념$",
    r"^(?:정의|용어)$",
    r"^해석$",
    r"^(?:책무|책임|의무)$",
    r"^(?:범위|제외)$",
    r"^적용\s?(?:범위|제외)$",
    r"^적용(?:의)?\s?(?:배제|특례)$",
    r"^다른\s?(?:법령|법률|규칙|조례|령)(?:과|와)의\s?관계$",
    r"(?:제한|허가|허가\s?등|허가\s?기준|발급|등재|등록|신고|신고\s?등|양도|양도\s?등|승계|승계\s?등|양수|양수\s?등|지정|인허가|취소|취소\s?등|결격사유|과징금|부담금|연체금|가산금|행정강제|보조|출자|출연|융자|국유재산|재정|회계|기금|자격부여|외국인의\s?지위|검사|위원회|특수법인|겸직|영리업무의\s?금지|행정지도|행정계획|수수료|출입검사와\s?질문|보고의무|청문|위임|위탁|직무대리|행정업무의\s?대행|손실보상|손해배상|(?:동일|유사)\s?명칭의\s?사용\s?금지|벌칙\s?적용\s?시의\s?공무원\s?의제)$",
    r"^벌칙$",
    r"^(?:몰수|추징)$",
    r"^양벌\s?규정$",
    r"^과태료$",
];

/// 이 자리 앞까지가 앞머리 조(목적 ~ 다른 법령과의 관계).
const FRONT: usize = 9;

static RES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    ORDER
        .iter()
        .map(|p| Regex::new(p).expect("기준표"))
        .collect()
});

fn rank(title: &str) -> Option<usize> {
    RES.iter().position(|r| r.is_match(title.trim()))
}

pub fn check(p: &Project) -> Vec<Finding> {
    if !matches!(p.meta.work_kind, WorkKind::Enactment | WorkKind::Full) {
        return vec![];
    }
    let nums = revised_numbers(&p.current, &p.revised, p.meta.work_kind);
    let mut jos: Vec<(&Node, usize)> = Vec::new();
    let mut jang = 0;
    walk(&p.revised.body, &mut |n, _| {
        if n.kind == Kind::Jang {
            jang += 1;
        }
        // 같은 자리는 첫 조만 본다. 둘째 장부터의 (정의) 같은 앞머리 조는 그 장에서만 쓰는 말을 정한 것이라 보지 않는다.
        if let (Kind::Jo, false, Some(r)) = (&n.kind, n.deleted, n.title.as_deref().and_then(rank))
            && !(r < FRONT && jang > 1)
            && !jos.iter().any(|(_, x)| *x == r)
        {
            jos.push((n, r));
        }
    });
    let name = |n: &Node| {
        format!(
            "{}({})",
            nums.get(&n.id)
                .map(|x| label(&Kind::Jo, *x))
                .unwrap_or_default(),
            n.title.as_deref().unwrap_or("")
        )
    };
    let mut out = Vec::new();
    for (i, (b, rb)) in jos.iter().enumerate() {
        // 이 조보다 앞에 있는데 차례는 더 뒤인 첫 조.
        if let Some((a, _)) = jos[..i].iter().find(|(_, ra)| ra > rb) {
            let eun = crate::amend::josa::eun(&name(b)).unwrap_or("은");
            out.push(Finding {
                id: b.id,
                text: format!("{}{eun} {}보다 앞에 두는 것이 관례입니다", name(b), name(a)),
                basis: None,
                fix: None,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::text::parse_lines;
    use crate::model::*;

    fn project(text: &str) -> Project {
        let mut next = 1;
        let body = parse_lines(text.lines(), &mut next);
        let doc = Doc {
            title: "시험 조례".into(),
            body,
            ..Default::default()
        };
        Project::new(
            WorkKind::Enactment,
            LawKind::Local("조례".into()),
            doc.title.clone(),
            Doc::default(),
            doc,
            next,
        )
    }

    #[test]
    fn definition_after_committee_is_found() {
        let f = check(&project(
            "제1조(목적) 목.\n제2조(운영위원회) 둔다.\n제3조(정의) 뜻.",
        ));
        assert_eq!(
            f.iter().map(|x| x.text.as_str()).collect::<Vec<_>>(),
            vec!["제3조(정의)는 제2조(운영위원회)보다 앞에 두는 것이 관례입니다"]
        );
    }

    #[test]
    fn later_chapter_definition_is_fine() {
        assert!(check(&project("제1조(목적) 목.\n제2조(정의) 뜻.\n제3조(위임) 맡긴다.\n제4조(정의) 이 장에서 쓰는 말.")).is_empty());
        assert!(check(&project("제1장 총칙\n제1조(목적) 목.\n제2조(위임) 맡긴다.\n제2장 사용\n제3조(정의) 이 장에서 쓰는 말.")).is_empty());
    }

    #[test]
    fn usual_order_has_nothing() {
        assert!(check(&project("제1조(목적) 목.\n제2조(정의) 뜻.\n제3조(지원) 한다.\n제4조(위원회) 둔다.\n제5조(위임) 맡긴다.\n제6조(과태료) 낸다.")).is_empty());
    }
}
