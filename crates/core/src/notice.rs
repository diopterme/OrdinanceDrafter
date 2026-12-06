//! 입법예고 서류의 글: 공고문, 의견서 양식 머리, 조례안 번호 줄. `docs/ordinance-direction.md` 2절.
//! 단체장 공고와 의회 공고(「지방자치법」 제77조, 의회 견본 13곳)를 같은 틀로 만든다. 한 장에 한 건.
//!
//! 틀은 봉화군 견본 4건이 함께 쓰는 순서이고, 글은 정석을 따른다: 「행정절차법」 제41조ㆍ제43조,
//! 날짜는 「2026. 10. 8.」(「행정업무의 운영 및 혁신에 관한 규정」 제7조제5항), 「~함에 있어」 대신 「~할 때」
//! (원본 법령안편집기 용어 정비 자료 「~에 있어 ▶ 데/데에/할 때」).

use crate::amend::{self, Settings, josa};
use crate::date::{deadline_in, dotted, parse};
use crate::label::{hangul_order, label};
use crate::model::{Kind, LawKind, Node, Project, WorkKind};
use crate::numbering::revised_numbers;

/// 의견 제출 기간. 자치법규는 20일 이상(「행정절차법」 제43조).
pub const OPINION_DAYS: i64 = 20;
/// 의회 조례안 예고 기간. 5일 이상(「지방자치법」 제77조제1항).
pub const COUNCIL_DAYS: i64 = 5;

/// 누가 공고하나.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Issuer {
    /// 단체장(「행정절차법」 제41조).
    #[default]
    Head,
    /// 의회 의장(「지방자치법」 제77조). `proposer`는 대표발의 의원 이름, 단체장 제출 안이면 빈 글.
    Council { proposer: String },
}

/// 부서ㆍ연락처. 기본값은 가짜 값이다. 실제 값은 담당자가 넣는다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contact {
    pub dept: String,
    pub email: String,
    pub address: String,
    pub fax: String,
    pub phone: String,
}

impl Default for Contact {
    fn default() -> Self {
        Self {
            dept: "○○과".into(),
            email: "○○○@○○.kr".into(),
            address: "(00000) ○○○○ ○○로 00".into(),
            fax: "000-000-0000".into(),
            phone: "000-000-0000".into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoticeInfo {
    /// 자치단체 이름(「봉화군」).
    pub local: String,
    /// 공고 번호(「2026-960」). 비우면 번호 칸을 비워 둔다.
    pub notice_no: String,
    /// 공고일 `yyyyMMdd`.
    pub date: String,
    /// 의견 마감일 `yyyyMMdd`. 비우면 공고일 다음 날부터 세어 20일째 날.
    pub deadline: String,
    /// 법률 말고 더 적을 근거. 단체장은 「「봉화군 자치법규의 입법에 관한 조례」 제4조」,
    /// 의회는 「「봉화군의회 회의규칙」 제19조의2」(조문 번호가 의회마다 다르다). 없으면 빈 글.
    pub extra_basis: String,
    pub contact: Contact,
    pub issuer: Issuer,
}

/// 자치단체 이름 끝 글자로 정하는 말(2절 1번 표).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalWords {
    /// 봉화군수, 안동시장, 중구청장, 경상북도지사
    pub head: String,
    /// 봉화군청
    pub office: String,
    /// 군민
    pub resident: String,
}

/// 특별시ㆍ광역시 등은 견본이 생길 때 넣는다. 모르는 끝 글자면 None.
pub fn local_words(local: &str) -> Option<LocalWords> {
    let last = local.chars().last()?;
    let head = match last {
        '군' => "수",
        '시' => "장",
        '구' => "청장",
        '도' => "지사",
        _ => return None,
    };
    Some(LocalWords {
        head: format!("{local}{head}"),
        office: format!("{local}청"),
        resident: format!("{last}민"),
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoticeText {
    /// 봉화군 공고 제2026-960호
    pub number: String,
    pub title: String,
    pub intro: String,
    /// 2026. 10. 8.
    pub date: String,
    /// 봉화군수, 봉화군의회의장
    pub signer: String,
    /// 제목 아래 「(홍길동 의원 대표발의)」. 의회 공고에서 의원 이름이 있을 때만.
    pub proposer: Option<String>,
    /// 1. 조례명 … 5. 의견제출. 아래 단계는 앞 빈칸으로 들여 쓴다.
    pub items: Vec<String>,
    /// 의견서 「□ 자치법규명:」 뒤 글.
    pub form_name: String,
    /// 조례안 맨 위 줄. 번호는 비워 둔다(2절 7번).
    pub ordinance_no: String,
    /// 조례ㆍ규칙
    pub kind: String,
    pub warnings: Vec<String>,
}

/// 공고일 다음 날부터 세어 20일째 날. 쉬는 날이면 다음 일하는 날(민법 제161조).
pub fn deadline(date: &str) -> Option<String> {
    deadline_in(date, OPINION_DAYS)
}

fn law_name(p: &Project) -> String {
    [&p.meta.law_name, &p.current.title, &p.revised.title]
        .into_iter()
        .find(|t| !t.is_empty())
        .cloned()
        .unwrap_or_default()
}

/// 조례ㆍ규칙. 자치법규가 아니면 「조례」로 본다.
pub(crate) fn kind_word(k: &LawKind) -> &str {
    match k {
        LawKind::Local(n) if !n.is_empty() => n,
        _ => "조례",
    }
}

/// 제정 주요내용 초안: 장이 있으면 장마다, 없으면 조마다 「가. 목적(안 제1조)」(2절 6번).
pub fn draft_points(p: &Project) -> Vec<String> {
    let nums = revised_numbers(&p.current, &p.revised, p.meta.work_kind);
    let num = |n: &Node| {
        label(
            &n.kind,
            nums.get(&n.id).copied().or(n.number).unwrap_or_default(),
        )
    };
    let live = |ns: &[Node]| -> Vec<Node> { ns.iter().filter(|n| !n.deleted).cloned().collect() };
    let mut jos = Vec::new();
    crate::model::walk(&p.revised.body, &mut |n, _| {
        if n.kind == Kind::Jo && !n.deleted {
            jos.push(n.clone());
        }
    });
    let groups: Vec<(String, Vec<Node>)> = if p.revised.body.iter().any(|n| n.kind == Kind::Jang) {
        live(&p.revised.body)
            .into_iter()
            .filter(|n| n.kind == Kind::Jang)
            .map(|j| {
                let mut v = Vec::new();
                crate::model::walk(&j.children, &mut |n, _| {
                    if n.kind == Kind::Jo && !n.deleted {
                        v.push(n.clone())
                    }
                });
                (j.title.clone().unwrap_or_default(), v)
            })
            .collect()
    } else {
        jos.into_iter()
            .map(|j| (j.title.clone().unwrap_or_default(), vec![j]))
            .collect()
    };
    groups
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .enumerate()
        .map(|(i, (t, v))| {
            let range = match (v.first(), v.last()) {
                (Some(a), Some(b)) if a.id != b.id => format!("{}~{}", num(a), num(b)),
                (Some(a), _) => num(a),
                _ => String::new(),
            };
            format!("{}. {t}(안 {range})", hangul_order(i as u32 + 1))
        })
        .collect()
}

pub(crate) fn indented(s: &str) -> Vec<String> {
    s.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| format!("  {l}"))
        .collect()
}

pub fn generate(p: &Project, s: &Settings, info: &NoticeInfo) -> NoticeText {
    let mut warnings = Vec::new();
    let law = law_name(p);
    let kind = kind_word(&p.meta.law_kind);
    let words = local_words(&info.local).unwrap_or_else(|| {
        warnings.push(format!(
            "「{}」의 단체장ㆍ주민 말을 정하지 못했습니다. 이름 끝이 군ㆍ시ㆍ구ㆍ도인지 확인하세요",
            info.local
        ));
        LocalWords {
            head: format!("{}장", info.local),
            office: format!("{}청", info.local),
            resident: "주민".into(),
        }
    });
    let title = amend::generate(p, s).title;
    let Who {
        issuer,
        signer,
        days,
        law_basis,
        to,
        reason_word,
        proposer,
        period_law,
        office,
    } = who(info, &words);

    let year = info.date.get(..4).unwrap_or("○○○○");
    let number = match info.notice_no.trim() {
        "" => format!("{issuer} 공고 제{year}-     호"),
        n => format!("{issuer} 공고 제{n}호"),
    };
    let due = due_date(info, days, period_law, &mut warnings);

    let verb = match p.meta.work_kind {
        WorkKind::Enactment => "제정",
        WorkKind::Partial | WorkKind::Full => "개정",
        WorkKind::Repeal => "폐지",
    };
    let quoted = format!("「{law}」");
    let eul = josa::eul(&quoted).unwrap_or("을");
    let basis = match info.extra_basis.trim() {
        "" => law_basis.to_string(),
        b => format!("{law_basis} 및 {b}"),
    };
    let intro = format!(
        "{quoted}{eul} {verb}할 때 그 취지와 주요 내용을 {}에게 미리 알려 의견을 듣고자 {basis}에 따라 다음과 같이 입법예고합니다.",
        words.resident
    );

    let reason_word = reason_word.map_or(format!("{verb}이유"), String::from);
    let (reason, points) = reason_and_points(p, &reason_word, &mut warnings);
    let mut items = vec![format!("1. {kind}명: {law}"), format!("2. {reason_word}")];
    items.extend(reason);
    items.push("3. 주요내용".into());
    items.extend(points);
    items.push(format!("4. {kind}안: 붙임과 같음"));
    items.push("5. 의견제출".into());
    items.extend(opinion_lines(kind, &due, &to, &office, &info.contact));

    NoticeText {
        number,
        title: format!("{title} 입법예고"),
        intro,
        date: dotted(&info.date),
        signer,
        proposer,
        items,
        form_name: title,
        ordinance_no: format!("{}{kind} 제     호", info.local),
        kind: kind.to_string(),
        warnings,
    }
}

/// 공고하는 쪽에 따라 달라지는 말.
struct Who {
    /// 공고하는 곳
    issuer: String,
    /// 서명
    signer: String,
    /// 의견 받는 최소 날수
    days: i64,
    /// 입법예고 근거 법률
    law_basis: &'static str,
    /// 의견 받는 사람
    to: String,
    /// 이유 제목(없으면 「…이유」)
    reason_word: Option<&'static str>,
    /// 「(○○○ 의원 대표발의)」
    proposer: Option<String>,
    /// 의견 제출 기간 근거
    period_law: &'static str,
    /// 문의할 기관
    office: String,
}

fn who(info: &NoticeInfo, words: &LocalWords) -> Who {
    let council = format!("{}의회", info.local);
    match &info.issuer {
        Issuer::Head => Who {
            issuer: info.local.clone(),
            signer: words.head.clone(),
            days: OPINION_DAYS,
            law_basis: "「행정절차법」 제41조",
            to: words.head.clone(),
            reason_word: None,
            proposer: None,
            period_law: "「행정절차법」 제43조",
            office: words.office.clone(),
        },
        Issuer::Council { proposer } => {
            let name = proposer.trim();
            Who {
                issuer: council.clone(),
                signer: format!("{council}의장"),
                days: COUNCIL_DAYS,
                law_basis: "「지방자치법」 제77조",
                to: format!("{council}의장"),
                reason_word: Some("제안이유"),
                proposer: (!name.is_empty()).then(|| format!("({name} 의원 대표발의)")),
                period_law: "「지방자치법」 제77조",
                office: council,
            }
        }
    }
}

/// 의견 마감일. 비었으면 공고일에서 `days`일 뒤. 날짜가 아니거나 기간이 짧으면 알린다.
fn due_date(info: &NoticeInfo, days: i64, period_law: &str, warnings: &mut Vec<String>) -> String {
    if info.date.trim().is_empty() {
        warnings.push("공고일을 적어 주세요".into());
    } else if parse(&info.date).is_none() {
        warnings.push(format!("공고일 「{}」이 날짜가 아닙니다", info.date));
    }
    let earliest = deadline_in(&info.date, days);
    match (info.deadline.trim(), &earliest) {
        ("", Some(d)) => d.clone(),
        ("", None) => String::new(),
        (d, Some(e)) => {
            if parse(d).is_none() {
                warnings.push(format!("의견 마감일 「{d}」이 날짜가 아닙니다"));
            } else if d < e.as_str() {
                warnings.push(format!(
                    "의견 제출 기간이 {days}일보다 짧습니다({period_law}). {} 이후로 하세요",
                    dotted(e)
                ));
            }
            d.to_string()
        }
        (d, None) => d.to_string(),
    }
}

/// 이유ㆍ주요내용 줄. 비었으면 자리 글을 넣고 알린다. 제정이면 주요내용을 조 제목으로 채운다.
fn reason_and_points(
    p: &Project,
    reason_word: &str,
    warnings: &mut Vec<String>,
) -> (Vec<String>, Vec<String>) {
    let mut reason = indented(&p.proposal.reason);
    if reason.is_empty() {
        warnings.push(format!("{reason_word}를 적으세요"));
        reason.push(format!("  ({reason_word})"));
    }
    let mut points = indented(&p.proposal.main_points);
    if points.is_empty() && p.meta.work_kind == WorkKind::Enactment {
        points = draft_points(p).iter().map(|l| format!("  {l}")).collect();
    }
    if points.is_empty() {
        warnings.push("주요내용을 적으세요".into());
        points.push("  (주요내용)".into());
    }
    (reason, points)
}

/// 「5. 의견제출」 아래 줄들.
fn opinion_lines(kind: &str, due: &str, to: &str, office: &str, c: &Contact) -> [String; 8] {
    let ask = format!("{office} {}({})", c.dept, c.phone);
    let ro = josa::euro(&ask).unwrap_or("로");
    [
        format!(
            "  이 {kind}안에 대하여 의견이 있는 기관ㆍ단체 또는 개인은 {}까지 다음 사항을 적은 의견서를 {}(참조: {}장)에게 제출하여 주시기 바랍니다.",
            dotted(due),
            to,
            c.dept
        ),
        "  가. 입법예고 사항에 대한 항목별 의견(찬성 또는 반대 여부와 그 이유)".into(),
        "  나. 성명(단체의 경우 단체명과 대표자 성명), 주소 및 전화번호".into(),
        "  다. 제출 방법: 전자우편, 우편, 팩스 또는 직접 방문".into(),
        format!("    - 전자우편: {}", c.email),
        format!("    - 우편: {} {office} {}", c.address, c.dept),
        format!("    - 팩스: {}", c.fax),
        format!("  라. 그 밖에 자세한 사항은 {ask}{ro} 문의하여 주시기 바랍니다."),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import::text::parse_lines;
    use crate::model::*;

    fn project(work: WorkKind, src: &str) -> Project {
        let name = "봉화군 노인건강증진비 지원 조례";
        let mut next = 1;
        let body = parse_lines(src.lines(), &mut next);
        let doc = Doc {
            title: name.into(),
            body,
            ..Default::default()
        };
        Project {
            proposal: Proposal {
                reason: "노인건강증진비 지원 범위를 넓히려는 것임.".into(),
                main_points: "가. 사용처에 세탁업소를 추가함(안 제7조제1항).".into(),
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

    fn info() -> NoticeInfo {
        NoticeInfo {
            local: "봉화군".into(),
            notice_no: "2026-960".into(),
            date: "20261008".into(),
            ..Default::default()
        }
    }

    #[test]
    fn words_by_last_letter() {
        let w = |s| local_words(s).map(|w| (w.head, w.office, w.resident));
        assert_eq!(
            w("봉화군"),
            Some(("봉화군수".into(), "봉화군청".into(), "군민".into()))
        );
        assert_eq!(
            w("안동시"),
            Some(("안동시장".into(), "안동시청".into(), "시민".into()))
        );
        assert_eq!(
            w("중구"),
            Some(("중구청장".into(), "중구청".into(), "구민".into()))
        );
        assert_eq!(
            w("경상북도"),
            Some(("경상북도지사".into(), "경상북도청".into(), "도민".into()))
        );
        assert_eq!(w("세종"), None);
    }

    /// 견본 4건의 마감일: 공고일 + 20일, 일요일이면 월요일(폐지 견본 2026. 10. 12. → 11. 2.).
    #[test]
    fn twenty_days_then_next_workday() {
        assert_eq!(deadline("20261008").as_deref(), Some("20261028"));
        assert_eq!(deadline("20261022").as_deref(), Some("20261111"));
        assert_eq!(deadline("20261012").as_deref(), Some("20261102"));
        // 소상공인 견본은 일요일(11. 29.)을 그대로 썼다. 민법 제161조대로 월요일로 미룬다.
        assert_eq!(deadline("20261109").as_deref(), Some("20261130"));
        // 12. 25.(금) → 28.(월)
        assert_eq!(deadline("20261205").as_deref(), Some("20261228"));
        assert_eq!(deadline("2026108"), None);
        assert_eq!(deadline("20260230"), None);
        assert_eq!(dotted("20261008"), "2026. 10. 8.");
    }

    #[test]
    fn partial_notice() {
        let p = project(
            WorkKind::Partial,
            "제7조(카드의 사용) 카드는 가맹점에서만 사용할 수 있다.",
        );
        let n = generate(&p, &Settings::default(), &info());
        assert!(n.warnings.is_empty(), "{:?}", n.warnings);
        assert_eq!(n.number, "봉화군 공고 제2026-960호");
        assert_eq!(
            n.title,
            "봉화군 노인건강증진비 지원 조례 일부개정조례안 입법예고"
        );
        assert_eq!(
            n.intro,
            "「봉화군 노인건강증진비 지원 조례」를 개정할 때 그 취지와 주요 내용을 군민에게 미리 알려 의견을 듣고자 「행정절차법」 제41조에 따라 다음과 같이 입법예고합니다."
        );
        assert_eq!(n.date, "2026. 10. 8.");
        assert_eq!(n.signer, "봉화군수");
        assert_eq!(
            n.form_name,
            "봉화군 노인건강증진비 지원 조례 일부개정조례안"
        );
        assert_eq!(n.ordinance_no, "봉화군조례 제     호");
        assert_eq!(
            n.items,
            [
                "1. 조례명: 봉화군 노인건강증진비 지원 조례",
                "2. 개정이유",
                "  노인건강증진비 지원 범위를 넓히려는 것임.",
                "3. 주요내용",
                "  가. 사용처에 세탁업소를 추가함(안 제7조제1항).",
                "4. 조례안: 붙임과 같음",
                "5. 의견제출",
                "  이 조례안에 대하여 의견이 있는 기관ㆍ단체 또는 개인은 2026. 10. 28.까지 다음 사항을 적은 의견서를 봉화군수(참조: ○○과장)에게 제출하여 주시기 바랍니다.",
                "  가. 입법예고 사항에 대한 항목별 의견(찬성 또는 반대 여부와 그 이유)",
                "  나. 성명(단체의 경우 단체명과 대표자 성명), 주소 및 전화번호",
                "  다. 제출 방법: 전자우편, 우편, 팩스 또는 직접 방문",
                "    - 전자우편: ○○○@○○.kr",
                "    - 우편: (00000) ○○○○ ○○로 00 봉화군청 ○○과",
                "    - 팩스: 000-000-0000",
                "  라. 그 밖에 자세한 사항은 봉화군청 ○○과(000-000-0000)로 문의하여 주시기 바랍니다.",
            ]
        );
    }

    #[test]
    fn extra_basis_and_blank_number() {
        let p = project(WorkKind::Repeal, "제1조(목적) 목적이다.");
        let i = NoticeInfo {
            notice_no: String::new(),
            extra_basis: "「봉화군 자치법규의 입법에 관한 조례」 제4조".into(),
            ..info()
        };
        let n = generate(&p, &Settings::default(), &i);
        assert_eq!(n.number, "봉화군 공고 제2026-     호");
        assert!(
            n.intro
                .starts_with("「봉화군 노인건강증진비 지원 조례」를 폐지할 때"),
            "{}",
            n.intro
        );
        assert!(
            n.intro.contains(
                "「행정절차법」 제41조 및 「봉화군 자치법규의 입법에 관한 조례」 제4조에 따라"
            ),
            "{}",
            n.intro
        );
        assert_eq!(n.items[1], "2. 폐지이유");
        assert_eq!(n.form_name, "봉화군 노인건강증진비 지원 조례 폐지조례안");
    }

    /// 중증장애인 견본처럼 조 제목으로 주요내용 초안.
    #[test]
    fn enactment_points_from_titles() {
        let src =
            "제1조(목적) 목적이다.\n제2조(정의) 정의다.\n제3조(지원대상 및 지원금액) 대상이다.";
        let mut p = project(WorkKind::Enactment, src);
        p.proposal.main_points.clear();
        let n = generate(&p, &Settings::default(), &info());
        assert!(n.warnings.is_empty(), "{:?}", n.warnings);
        assert_eq!(n.title, "봉화군 노인건강증진비 지원 조례안 입법예고");
        assert_eq!(n.items[1], "2. 제정이유");
        let pts: Vec<&str> = n
            .items
            .iter()
            .skip_while(|l| *l != "3. 주요내용")
            .skip(1)
            .take_while(|l| l.starts_with("  "))
            .map(String::as_str)
            .collect();
        assert_eq!(
            pts,
            [
                "  가. 목적(안 제1조)",
                "  나. 정의(안 제2조)",
                "  다. 지원대상 및 지원금액(안 제3조)"
            ]
        );
    }

    #[test]
    fn enactment_points_by_chapter() {
        let src = "제1장 총칙\n제1조(목적) 목적이다.\n제2조(정의) 정의다.\n제2장 지원\n제3조(지원) 지원한다.";
        let mut p = project(WorkKind::Enactment, src);
        p.proposal.main_points.clear();
        let n = generate(&p, &Settings::default(), &info());
        assert!(
            n.items.contains(&"  가. 총칙(안 제1조~제2조)".to_string()),
            "{:?}",
            n.items
        );
        assert!(
            n.items.contains(&"  나. 지원(안 제3조)".to_string()),
            "{:?}",
            n.items
        );
    }

    /// 의회 견본 13곳(봉화ㆍ진도ㆍ구로ㆍ의정부ㆍ수원ㆍ옥천ㆍ강화 등): 「지방자치법」 제77조 + 회의규칙 조문, 의장 이름, 5일.
    #[test]
    fn council_notice() {
        let p = project(
            WorkKind::Partial,
            "제7조(카드의 사용) 카드는 가맹점에서만 사용할 수 있다.",
        );
        let i = NoticeInfo {
            notice_no: "2026-19".into(),
            date: "20261014".into(),
            extra_basis: "「봉화군의회 회의규칙」 제19조의2".into(),
            contact: Contact {
                dept: "의회사무과".into(),
                ..Default::default()
            },
            issuer: Issuer::Council {
                proposer: "홍길동".into(),
            },
            ..info()
        };
        let n = generate(&p, &Settings::default(), &i);
        assert!(n.warnings.is_empty(), "{:?}", n.warnings);
        assert_eq!(n.number, "봉화군의회 공고 제2026-19호");
        assert_eq!(n.proposer.as_deref(), Some("(홍길동 의원 대표발의)"));
        assert_eq!(
            n.intro,
            "「봉화군 노인건강증진비 지원 조례」를 개정할 때 그 취지와 주요 내용을 군민에게 미리 알려 의견을 듣고자 「지방자치법」 제77조 및 「봉화군의회 회의규칙」 제19조의2에 따라 다음과 같이 입법예고합니다."
        );
        assert_eq!(n.signer, "봉화군의회의장");
        assert_eq!(n.ordinance_no, "봉화군조례 제     호");
        assert_eq!(n.items[1], "2. 제안이유");
        assert!(n.items.contains(&"  이 조례안에 대하여 의견이 있는 기관ㆍ단체 또는 개인은 2026. 10. 19.까지 다음 사항을 적은 의견서를 봉화군의회의장(참조: 의회사무과장)에게 제출하여 주시기 바랍니다.".to_string()), "{:?}", n.items);
        assert!(
            n.items
                .contains(&"    - 우편: (00000) ○○○○ ○○로 00 봉화군의회 의회사무과".to_string()),
            "{:?}",
            n.items
        );
        assert!(n.items.contains(&"  라. 그 밖에 자세한 사항은 봉화군의회 의회사무과(000-000-0000)로 문의하여 주시기 바랍니다.".to_string()), "{:?}", n.items);
        // 대표발의 의원을 비우면 줄을 넣지 않는다.
        let n = generate(
            &p,
            &Settings::default(),
            &NoticeInfo {
                issuer: Issuer::Council {
                    proposer: String::new(),
                },
                ..i.clone()
            },
        );
        assert_eq!(n.proposer, None);
        // 5일보다 짧으면 알림
        let n = generate(
            &p,
            &Settings::default(),
            &NoticeInfo {
                deadline: "20261016".into(),
                ..i
            },
        );
        assert!(
            n.warnings.iter().any(|w| w.contains("5일")
                && w.contains("「지방자치법」 제77조")
                && w.contains("2026. 10. 19.")),
            "{:?}",
            n.warnings
        );
    }

    /// 자치단체 규칙도 같은 틀(「행정절차법」 제41조ㆍ제43조), 「조례」 자리만 「규칙」.
    #[test]
    fn rule_notice() {
        let mut p = project(
            WorkKind::Partial,
            "제2조(서식) 신청서는 별지 서식에 따른다.",
        );
        p.meta.law_kind = LawKind::Local("규칙".into());
        p.meta.law_name = "영주시 노인복지 조례 시행규칙".into();
        p.current.title = p.meta.law_name.clone();
        p.revised.title = p.meta.law_name.clone();
        let n = generate(
            &p,
            &Settings::default(),
            &NoticeInfo {
                local: "영주시".into(),
                ..info()
            },
        );
        assert!(n.warnings.is_empty(), "{:?}", n.warnings);
        assert_eq!(
            n.title,
            "영주시 노인복지 조례 시행규칙 일부개정규칙안 입법예고"
        );
        assert!(
            n.intro
                .starts_with("「영주시 노인복지 조례 시행규칙」을 개정할 때"),
            "{}",
            n.intro
        );
        assert_eq!(n.signer, "영주시장");
        assert_eq!(n.items[0], "1. 규칙명: 영주시 노인복지 조례 시행규칙");
        assert!(
            n.items.contains(&"4. 규칙안: 붙임과 같음".to_string()),
            "{:?}",
            n.items
        );
        assert!(
            n.items
                .iter()
                .any(|l| l.starts_with("  이 규칙안에 대하여")),
            "{:?}",
            n.items
        );
        assert_eq!(n.ordinance_no, "영주시규칙 제     호");
        assert_eq!(n.kind, "규칙");
    }

    #[test]
    fn short_period_and_unknown_local_warn() {
        let p = project(WorkKind::Partial, "제1조(목적) 목적이다.");
        let i = NoticeInfo {
            local: "세종".into(),
            deadline: "20261020".into(),
            ..info()
        };
        let n = generate(&p, &Settings::default(), &i);
        assert_eq!(n.warnings.len(), 2, "{:?}", n.warnings);
        assert!(n.warnings[1].contains("2026. 10. 28."), "{:?}", n.warnings);
    }
}
