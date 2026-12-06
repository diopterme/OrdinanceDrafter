//! 의회에 내는 조례안 의안의 머리: 제목, 의안번호 상자, 제안이유ㆍ주요내용ㆍ참고사항.
//!
//! 틀은 의안 견본 19건(의원 발의 9곳, 단체장 제출 10곳, `sample/sample_bills`)에 가장 많은 꼴이다.
//! 의원 발의: 「(홍길동 의원 대표발의)」, 「발의연월일」ㆍ「발 의 자」ㆍ「찬 성 자」.
//! 단체장 제출: 「제출연월일」ㆍ「제 출 자」, 참고사항에 「합의」와 「입법예고 결과」.

use crate::amend::{self, Settings};
use crate::date::dotted;
use crate::label::hangul_order;
use crate::model::{Project, WorkKind};
use crate::notice::{draft_points, indented, kind_word, local_words};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Submitter {
    /// 단체장 제출.
    #[default]
    Head,
    /// 의원 발의. `movers` 첫 사람이 대표발의. `supporters`는 찬성 의원(없으면 줄 없음).
    Member {
        movers: Vec<String>,
        supporters: Vec<String>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BillInfo {
    pub local: String,
    /// 의안번호. 비우면 칸을 비운다(의회 사무과가 매긴다).
    pub bill_no: String,
    /// 제출(발의)일 `yyyyMMdd`. 비우면 빈칸.
    pub date: String,
    pub by: Submitter,
    /// 관계법령(「「노인복지법」 제4조」).
    pub laws: String,
    /// 예산조치(「별도 조치 필요 없음」 등).
    pub budget: String,
    /// 합의 줄들(「1) 규제심사: 해당 없음」 …). 비우면 항목 없음.
    pub consult: String,
    /// 입법예고 첫날ㆍ마감일 `yyyyMMdd`. 첫날이 비면 항목 없음.
    pub notice_from: String,
    pub notice_to: String,
    /// 입법예고 결과. 비우면 「의견 없음」.
    pub notice_result: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BillText {
    pub title: String,
    /// 「(홍길동 의원 대표발의)」. 단체장 제출이면 None.
    pub proposer: Option<String>,
    pub bill_no: String,
    /// 상자 오른쪽 줄들: 「제출연월일: 2026. 10. 8.」, 「제 출 자: 봉화군수」.
    pub box_lines: Vec<String>,
    /// 1. 제안이유 … 3. 참고사항. 아래 단계는 앞 빈칸으로 들여 쓴다.
    pub items: Vec<String>,
    /// 조례안 맨 위 줄.
    pub ordinance_no: String,
    pub warnings: Vec<String>,
}

fn names(v: &[String]) -> Vec<&str> {
    v.iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn generate(p: &Project, s: &Settings, info: &BillInfo) -> BillText {
    let mut warnings = Vec::new();
    let kind = kind_word(&p.meta.law_kind);
    let date = dotted(info.date.trim());
    let (proposer, box_lines) = match &info.by {
        Submitter::Head => {
            let head = local_words(&info.local).map(|w| w.head).unwrap_or_else(|| {
                warnings.push(format!("「{}」의 단체장 말을 정하지 못했습니다. 이름 끝이 군ㆍ시ㆍ구ㆍ도인지 확인하세요", info.local));
                format!("{}장", info.local)
            });
            (
                None,
                vec![format!("제출연월일: {date}"), format!("제 출 자: {head}")],
            )
        }
        Submitter::Member { movers, supporters } => {
            let movers = names(movers);
            let supporters = names(supporters);
            if movers.is_empty() {
                warnings.push("발의 의원 이름을 적으세요".into());
            }
            let first = movers.first().copied().unwrap_or("○○○");
            // 혼자면 「발의」, 여럿이면 「대표발의」(광양ㆍ부천 견본).
            let line = if movers.len() > 1 {
                format!("({first} 의원 대표발의)")
            } else {
                format!("({first} 의원 발의)")
            };
            let count = if movers.len() > 1 {
                format!("({}인)", movers.len())
            } else {
                String::new()
            };
            let mut lines = vec![
                format!("발의연월일: {date}"),
                format!("발 의 자: {} 의원{count}", movers.join("ㆍ")),
            ];
            if !supporters.is_empty() {
                lines.push(format!(
                    "찬 성 자: {} 의원({}인)",
                    supporters.join("ㆍ"),
                    supporters.len()
                ));
            }
            (Some(line), lines)
        }
    };

    let mut reason = indented(&p.proposal.reason);
    if reason.is_empty() {
        warnings.push("제안이유를 적으세요".into());
        reason.push("  (제안이유)".into());
    }
    let mut points = indented(&p.proposal.main_points);
    if points.is_empty() && p.meta.work_kind == WorkKind::Enactment {
        points = draft_points(p).iter().map(|l| format!("  {l}")).collect();
    }
    if points.is_empty() {
        warnings.push("주요내용을 적으세요".into());
        points.push("  (주요내용)".into());
    }

    let mut refs: Vec<Vec<String>> = Vec::new();
    for (label, eul, value) in [
        ("관계법령", "을", &info.laws),
        ("예산조치", "를", &info.budget),
    ] {
        if value.trim().is_empty() {
            warnings.push(format!("참고사항 {label}{eul} 적으세요"));
        }
        refs.push(vec![format!("{label}: {}", value.trim())]);
    }
    if matches!(info.by, Submitter::Head) && !info.consult.trim().is_empty() {
        refs.push(
            std::iter::once("합의".to_string())
                .chain(indented(&info.consult))
                .collect(),
        );
    }
    if !info.notice_from.trim().is_empty() {
        let result = match info.notice_result.trim() {
            "" => "의견 없음",
            r => r,
        };
        refs.push(vec![format!(
            "입법예고({} ~ {}) 결과: {result}",
            dotted(info.notice_from.trim()),
            dotted(info.notice_to.trim())
        )]);
    }

    let mut items = vec!["1. 제안이유".to_string()];
    items.extend(reason);
    items.push("2. 주요내용".into());
    items.extend(points);
    items.push("3. 참고사항".into());
    for (i, r) in refs.iter().enumerate() {
        let order = hangul_order(i as u32 + 1);
        items.push(format!("  {order}. {}", r[0]));
        items.extend(r[1..].iter().map(|l| format!("  {l}")));
    }

    BillText {
        title: amend::generate(p, s).title,
        proposer,
        bill_no: info.bill_no.trim().to_string(),
        box_lines,
        items,
        ordinance_no: format!("{}{kind} 제     호", info.local),
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::text::parse_lines;
    use crate::model::*;

    fn project(work: WorkKind) -> Project {
        let name = "봉화군 노인건강증진비 지원 조례";
        let mut next = 1;
        let body = parse_lines(
            "제1조(목적) 목적이다.\n제2조(정의) 정의다.".lines(),
            &mut next,
        );
        let doc = Doc {
            title: name.into(),
            body,
            ..Default::default()
        };
        Project {
            proposal: Proposal {
                reason: "지원 범위를 넓히려는 것임.".into(),
                main_points: "가. 사용처를 늘림(안 제2조).".into(),
            },
            ..Project::new(
                work,
                LawKind::Local("조례".into()),
                name.into(),
                if work == WorkKind::Enactment {
                    Doc {
                        title: name.into(),
                        ..Default::default()
                    }
                } else {
                    doc.clone()
                },
                doc,
                next,
            )
        }
    }

    fn info() -> BillInfo {
        BillInfo {
            local: "봉화군".into(),
            date: "20261008".into(),
            laws: "「노인복지법」 제4조".into(),
            budget: "별도 조치 필요 없음".into(),
            ..Default::default()
        }
    }

    /// 삼척ㆍ청송ㆍ영등포ㆍ노원 견본 꼴.
    #[test]
    fn head_bill() {
        let i = BillInfo {
            consult: "1) 규제심사: 해당 없음\n2) 성별영향평가: 해당 없음".into(),
            notice_from: "20261008".into(),
            notice_to: "20261028".into(),
            ..info()
        };
        let b = generate(&project(WorkKind::Partial), &Settings::default(), &i);
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        assert_eq!(b.title, "봉화군 노인건강증진비 지원 조례 일부개정조례안");
        assert_eq!(b.proposer, None);
        assert_eq!(
            b.box_lines,
            ["제출연월일: 2026. 10. 8.", "제 출 자: 봉화군수"]
        );
        assert_eq!(b.ordinance_no, "봉화군조례 제     호");
        assert_eq!(
            b.items,
            [
                "1. 제안이유",
                "  지원 범위를 넓히려는 것임.",
                "2. 주요내용",
                "  가. 사용처를 늘림(안 제2조).",
                "3. 참고사항",
                "  가. 관계법령: 「노인복지법」 제4조",
                "  나. 예산조치: 별도 조치 필요 없음",
                "  다. 합의",
                "    1) 규제심사: 해당 없음",
                "    2) 성별영향평가: 해당 없음",
                "  라. 입법예고(2026. 10. 8. ~ 2026. 10. 28.) 결과: 의견 없음",
            ]
        );
    }

    /// 부천ㆍ유성ㆍ광양 견본 꼴. 합의는 단체장 제출에만.
    #[test]
    fn member_bill() {
        let by = Submitter::Member {
            movers: vec!["홍길동".into(), "김철수".into()],
            supporters: vec!["이영희".into()],
        };
        let i = BillInfo {
            by,
            bill_no: "98".into(),
            consult: "1) 규제심사: 해당 없음".into(),
            ..info()
        };
        let mut p = project(WorkKind::Enactment);
        p.proposal.main_points.clear();
        let b = generate(&p, &Settings::default(), &i);
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        assert_eq!(b.title, "봉화군 노인건강증진비 지원 조례안");
        assert_eq!(b.proposer.as_deref(), Some("(홍길동 의원 대표발의)"));
        assert_eq!(b.bill_no, "98");
        assert_eq!(
            b.box_lines,
            [
                "발의연월일: 2026. 10. 8.",
                "발 의 자: 홍길동ㆍ김철수 의원(2인)",
                "찬 성 자: 이영희 의원(1인)"
            ]
        );
        assert!(
            b.items.contains(&"  가. 목적(안 제1조)".to_string()),
            "{:?}",
            b.items
        );
        assert!(!b.items.iter().any(|l| l.contains("합의")), "{:?}", b.items);
        // 혼자 발의
        let one = BillInfo {
            by: Submitter::Member {
                movers: vec!["홍길동".into()],
                supporters: vec![],
            },
            ..info()
        };
        let b = generate(&p, &Settings::default(), &one);
        assert_eq!(b.proposer.as_deref(), Some("(홍길동 의원 발의)"));
        assert_eq!(b.box_lines[1], "발 의 자: 홍길동 의원");
    }

    #[test]
    fn missing_fields_warn() {
        let i = BillInfo {
            by: Submitter::Member {
                movers: vec![],
                supporters: vec![],
            },
            laws: String::new(),
            ..info()
        };
        let b = generate(&project(WorkKind::Partial), &Settings::default(), &i);
        assert_eq!(b.warnings.len(), 2, "{:?}", b.warnings);
        assert_eq!(b.box_lines[0], "발의연월일: 2026. 10. 8.");
    }
}
