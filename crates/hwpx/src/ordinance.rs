//! 입법예고 서류 한 파일(단체장ㆍ의회 공고 같은 틀): 공고문 → 의견서 양식 → 조례안(번호 줄ㆍ부칙) → 대비표 또는 현행 전문.
//! 차례는 봉화군 견본 4건과 같다. 글은 `ordinance_core::notice`가 만든다.

use ordinance_core::amend::changes::{AnnexChange, changes};
use ordinance_core::amend::{self, Settings};
use ordinance_core::file::Files;
use ordinance_core::label::annex_label;
use ordinance_core::model::{Annex, AnnexKind, Doc, Project, WorkKind};
use ordinance_core::notice::{self, NoticeInfo, NoticeText};

use crate::law::{self, blank_line, law_lines, para, title};
use crate::{Block, Error, Fill, Fills, Look, Para, Run, package, section};

pub const FORM_TITLE: &str = "입법예고 사항에 대한 의견서";
pub const FORM_FIELDS: [&str; 4] = ["성명(단체명)", "주소", "생년월일", "전화번호"];
/// 표 머리. 맨 앞 칸은 「조례안 내용」ㆍ「규칙안 내용」.
pub const FORM_HEAD: [&str; 2] = ["의견", "비고"];
/// 견본 의견서 표 칸 너비 13044 : 27477 : 7667. 빈 행 높이는 견본(40170)보다 낮춰 머리 글(14pt, 230%)과 한 쪽에 들어가게 했다.
const FORM_RATIOS: [u32; 3] = [27, 57, 16];
const FORM_HEIGHT: u32 = 34000;

/// 입법예고 서류 서식.
pub fn template() -> Result<Vec<u8>, Error> {
    let marks = [
        "{{공고문}}",
        "{{의견서}}",
        "{{개정문}}",
        "{{부칙}}",
        "{{현행전문}}",
        "{{대비표}}",
    ];
    law::template_with(&marks.map(|m| (m, Look::Normal)))
}

pub(crate) fn center(text: &str, look: Look) -> Block {
    title(text, look, false)
}

/// 「봉  화  군  수」: 견본 4건 모두 글자 사이를 띄웠다.
fn spaced(s: &str) -> String {
    s.chars().map(String::from).collect::<Vec<_>>().join("  ")
}

fn notice_blocks(n: &NoticeText) -> Vec<Block> {
    let mut v = vec![
        para("법령기본스타일", n.number.clone()),
        blank_line(false),
        center(&n.title, Look::Title),
    ];
    v.extend(n.proposer.iter().map(|l| center(l, Look::Normal)));
    v.extend([
        blank_line(false),
        para("법령기본스타일", format!("  {}", n.intro)),
        blank_line(false),
        center(&n.date, Look::Normal),
        blank_line(false),
        center(&spaced(&n.signer), Look::Title),
        blank_line(false),
    ]);
    v.extend(n.items.iter().map(|l| para("법령기본스타일", l.clone())));
    v
}

fn form_blocks(n: &NoticeText) -> Vec<Block> {
    let mut v = vec![
        title(FORM_TITLE, Look::Title, true),
        blank_line(false),
        para("법령기본스타일", format!("□ 자치법규명: {}", n.form_name)),
    ];
    v.extend(
        FORM_FIELDS
            .iter()
            .map(|f| para("법령기본스타일", format!(" ○ {f}: "))),
    );
    v.push(blank_line(false));
    let head = std::iter::once(format!("{}안 내용", n.kind))
        .chain(FORM_HEAD.map(String::from))
        .collect();
    v.push(Block::Form {
        head,
        ratios: FORM_RATIOS.to_vec(),
        height: FORM_HEIGHT,
    });
    v
}

/// 조례 전문 줄. 개정문 만드는 길(제정과 같은 꼴)을 빌려 쓴다.
pub(crate) fn doc_lines(p: &Project, d: &Doc, s: &Settings) -> Vec<String> {
    let mut q = p.clone();
    q.meta.work_kind = WorkKind::Enactment;
    q.current = Doc::default();
    q.revised = d.clone();
    amend::generate(&q, s)
        .sentences
        .iter()
        .flat_map(|x| x.quotes.iter().flat_map(|q| q.lines.iter().cloned()))
        .collect()
}

/// 폐지 조례안 뒤에 붙이는 현행 전문(2절 5번): 제목, 본문, 지난 부칙.
fn current_blocks(p: &Project, s: &Settings) -> Vec<Block> {
    let mut v = vec![
        blank_line(true),
        title(&p.current.title, Look::Title, false),
    ];
    v.extend(law_lines(doc_lines(p, &p.current, s)));
    for a in &p.current.addenda {
        let head = ordinance_core::old_addenda::header(a);
        v.extend([blank_line(false), center(&head, Look::SubTitle)]);
        let body = Doc {
            body: a.body.clone(),
            ..Default::default()
        };
        v.extend(law_lines(doc_lines(p, &body, s)));
    }
    v
}

/// 제목(가운데 문단) 자리. 개정문ㆍ부칙 블록은 빈 줄 뒤 제목으로 시작한다(`law::fills`).
fn title_at(b: &[Block]) -> usize {
    b.iter()
        .position(|x| matches!(x, Block::Para(p) if p.center))
        .unwrap_or(0)
}

/// 조례안 부분(번호 줄ㆍ개정문ㆍ부칙ㆍ대비표, 폐지면 현행 전문). 입법예고 서류와 의안이 함께 쓴다.
pub(crate) fn draft_fills(
    p: &Project,
    s: &Settings,
    today: &str,
    ordinance_no: &str,
) -> (Fills, Vec<String>) {
    let (mut f, warnings) = law::fills(p, s, today);
    // 조례안은 새 쪽 맨 위 「○○군조례 제     호」 줄부터(2절 7번). 개정문 첫 문단(쪽 나눔 빈 줄)을 이 줄로 바꾼다.
    // 빈 줄은 기존 법령안편집기 조례안과 같게: 제목 뒤 하나, 부칙 제목 앞뒤 하나씩.
    if let Some(Fill::Blocks(b)) = f.map.get_mut("개정문") {
        let number = Block::Para(Para {
            page_break: true,
            ..Para::new(Some("법령기본스타일"), vec![Run::plain(ordinance_no)])
        });
        b.splice(..title_at(b), [number, blank_line(false)]);
        b.insert(title_at(b) + 1, blank_line(false));
    }
    if let Some(Fill::Blocks(b)) = f.map.get_mut("부칙") {
        b.splice(..title_at(b), [blank_line(false)]);
        b.insert(title_at(b) + 1, blank_line(false));
    }
    let full = if p.meta.work_kind == WorkKind::Repeal {
        current_blocks(p, s)
    } else {
        vec![]
    };
    f.map.insert("현행전문".into(), Fill::Blocks(full));
    (f, warnings)
}

/// 작업 내용과 공고 정보로 빈칸 값들을 만든다. `today`는 부칙 날짜 검사용(yyyyMMdd).
pub fn fills(p: &Project, s: &Settings, info: &NoticeInfo, today: &str) -> (Fills, Vec<String>) {
    let n = notice::generate(p, s, info);
    let (mut f, mut warnings) = draft_fills(p, s, today, &n.ordinance_no);
    warnings.extend(n.warnings.iter().cloned());
    f.map
        .insert("공고문".into(), Fill::Blocks(notice_blocks(&n)));
    f.map.insert("의견서".into(), Fill::Blocks(form_blocks(&n)));
    f.required = ["공고문", "의견서", "개정문", "부칙"]
        .map(String::from)
        .to_vec();
    (f, warnings)
}

/// 이번 안에 싣는 서식: 제정ㆍ전부개정은 모두, 일부개정은 새로 넣거나 바꾼 것만, 폐지는 없음.
fn forms_in_draft<'a>(p: &'a Project, s: &Settings) -> Vec<&'a Annex> {
    let is_form =
        |a: &&Annex| matches!(a.kind, AnnexKind::Seosik | AnnexKind::Byeolji) && !a.deleted;
    match p.meta.work_kind {
        WorkKind::Enactment | WorkKind::Full => p.revised.annexes.iter().filter(is_form).collect(),
        WorkKind::Partial => {
            let changed: Vec<_> = changes(p, s)
                .annexes
                .into_iter()
                .filter(|(_, c)| matches!(c, AnnexChange::New | AnnexChange::Replaced))
                .map(|(id, _)| id)
                .collect();
            p.revised
                .annexes
                .iter()
                .filter(is_form)
                .filter(|a| changed.contains(&a.id))
                .collect()
        }
        WorkKind::Repeal => vec![],
    }
}

/// 한글 파일 첫 글 줄. 옛 한글 파일(.hwp)이나 읽지 못하면 None.
fn first_line(bytes: &[u8]) -> Option<String> {
    let entries = package::read(bytes).ok()?;
    let x = package::text(&entries, "Contents/section0.xml")?;
    section::innermost_paragraphs(&x)
        .iter()
        .map(|&(a, b)| section::joined_text(&x[a..b]).trim().to_string())
        .find(|t| !t.is_empty())
}

/// 별지 서식을 조례안 옆에 따로 저장할 파일들(파일 이름, 내용). 서식 안 글은 고치지 않는다(2절 8번).
/// 첫 줄이 「[별지 제1호서식]」 꼴(기준 p.740)이 아니면 알린다.
pub fn form_files(
    p: &Project,
    s: &Settings,
    files: &Files,
) -> (Vec<(String, Vec<u8>)>, Vec<String>) {
    let draft = amend::generate(p, s).title;
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    for a in forms_in_draft(p, s) {
        let label = annex_label(&a.kind, a.number);
        let Some(bytes) = a.file.as_ref().and_then(|f| files.get(f)) else {
            warnings.push(format!("{label}의 한글 파일이 없습니다"));
            continue;
        };
        let ext = a
            .file
            .as_deref()
            .and_then(|f| std::path::Path::new(f).extension())
            .and_then(|e| e.to_str())
            .unwrap_or("hwpx");
        let head = format!("[{label}]");
        match first_line(bytes) {
            Some(t) if t.starts_with(&head) => {}
            Some(t) => warnings.push(format!(
                "{label} 첫 줄을 「{head}」로 쓰세요. 지금: 「{}」",
                t.chars().take(30).collect::<String>()
            )),
            None => warnings.push(format!(
                "{label}은 옛 한글 파일이라 첫 줄 「{head}」을 확인하지 못했습니다"
            )),
        }
        out.push((
            ordinance_core::file::safe_file_name(&format!("{draft} {label}.{ext}")),
            bytes.clone(),
        ));
    }
    (out, warnings)
}
