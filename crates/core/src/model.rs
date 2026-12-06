//! 데이터 모델. `docs/backend-design.md` 3절.

use serde::{Deserialize, Serialize};

pub type NodeId = u32;
/// 작업 파일 안 `files/` 아래 경로.
pub type FileRef = String;

pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub format_version: u32,
    pub meta: Meta,
    /// 현행. 불러온 그대로, 읽기 전용.
    pub current: Doc,
    /// 개정안. current와 같은 ID를 공유한다.
    pub revised: Doc,
    pub proposal: Proposal,
    /// 사용자가 개정문에 대해 고른 것.
    #[serde(default)]
    pub choices: Choices,
    /// 이번 개정안의 새 부칙.
    #[serde(default)]
    pub addendum: crate::addenda::NewAddendum,
    pub next_id: NodeId,
}

impl Project {
    /// 출처ㆍ제안 이유ㆍ고른 것ㆍ새 부칙이 빈 작업.
    pub fn new(
        work_kind: WorkKind,
        law_kind: LawKind,
        law_name: String,
        current: Doc,
        revised: Doc,
        next_id: NodeId,
    ) -> Self {
        Self {
            format_version: FORMAT_VERSION,
            meta: Meta {
                work_kind,
                law_kind,
                law_name,
                source: None,
            },
            current,
            revised,
            proposal: Proposal::default(),
            choices: Choices::default(),
            addendum: Default::default(),
            next_id,
        }
    }
}

/// 노드별 「자동 / 자구 변경 / 전부 고침」. `docs/amendment-rules.md` 5절.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rewrite {
    Words,
    Full,
}

/// 일괄 변경 용어. `docs/amendment-rules.md` 7절.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulkTerm {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choices {
    /// 없으면 자동.
    #[serde(default)]
    pub rewrite: std::collections::BTreeMap<NodeId, Rewrite>,
    #[serde(default)]
    pub bulk: Vec<BulkTerm>,
    /// 서류 값 칸(공고 번호ㆍ날짜ㆍ연락처 …). 이름은 화면이 정한다. 작업 파일에 같이 남는다.
    #[serde(default)]
    pub docs: std::collections::BTreeMap<String, String>,
    /// 예전 부칙을 개정문에서 가리키는 말(부칙 ID별). 없으면 프로그램이 정한다(`old_addenda::label`).
    #[serde(default)]
    pub addendum_labels: std::collections::BTreeMap<NodeId, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkKind {
    Enactment,
    Partial,
    Full,
    Repeal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LawKind {
    /// 법률·대통령령·총리령·부령. 값은 종류 이름(「법률」 등).
    Statute(String),
    /// 훈령·예규·고시 등.
    AdminRule(String),
    /// 조례·규칙 등.
    Local(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApiTarget {
    Eflaw,
    Admrul,
    Ordin,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub work_kind: WorkKind,
    pub law_kind: LawKind,
    pub law_name: String,
    pub source: Option<Source>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub target: ApiTarget,
    pub law_id: String,
    pub serial: String,
    pub effective_date: String,
    pub promulgation_no: String,
    pub promulgation_date: String,
    pub fetched_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    pub reason: String,
    pub main_points: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    pub title: String,
    pub body: Vec<Node>,
    pub addenda: Vec<Addendum>,
    pub annexes: Vec<Annex>,
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Num {
    pub main: u32,
    /// 가지번호. 없으면 0. 제3조의2 = {3, 2}.
    pub branch: u32,
}

impl Num {
    /// 범위(「제3조부터 제5조까지」)를 번호 하나하나로 풀 때 사이 개수 상한. 넘으면 양 끝만 본다:
    /// 받은 글에 「제1조부터 제4000000000조까지」가 섞여도 멈추지 않게.
    pub const MAX_SPAN: u32 = 1000;

    pub const fn new(main: u32, branch: u32) -> Self {
        Self { main, branch }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Pyeon,
    Jang,
    Jeol,
    Gwan,
    Jo,
    Hang,
    Ho,
    Mok,
    /// `1)`
    Sub1,
    /// `가)`
    Sub2,
    /// `(1)`
    Sub3,
    /// `(가)`
    Sub4,
    Text,
    Table,
    Image(FileRef),
    /// 비정형 기호. 기호 그대로, 자동 번호 없음.
    Free(String),
}

impl Kind {
    /// 편ㆍ장ㆍ절ㆍ관(조를 묶는 자리).
    pub fn is_place(&self) -> bool {
        matches!(self, Kind::Pyeon | Kind::Jang | Kind::Jeol | Kind::Gwan)
    }

    pub fn is_numbered(&self) -> bool {
        !matches!(
            self,
            Kind::Text | Kind::Table | Kind::Image(_) | Kind::Free(_)
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    pub kind: Kind,
    /// current에서만 의미 있음. revised 번호는 계산한다.
    pub number: Option<Num>,
    pub title: Option<String>,
    pub text: String,
    pub deleted: bool,
    /// revised의 조·호만. 사이에 넣을 때 가지번호 대신 뒤 번호 밀기.
    #[serde(default)]
    pub shift_after: bool,
    #[serde(default)]
    pub history: Vec<String>,
    #[serde(default)]
    pub children: Vec<Node>,
}

impl Node {
    pub fn new(id: NodeId, kind: Kind) -> Self {
        Self {
            id,
            kind,
            number: None,
            title: None,
            text: String::new(),
            deleted: false,
            shift_after: false,
            history: Vec::new(),
            children: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Addendum {
    pub id: NodeId,
    /// None = 이번 개정안의 새 부칙.
    pub header: Option<AddendumHeader>,
    pub body: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddendumHeader {
    pub promulgation_no: String,
    pub promulgation_date: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnnexKind {
    Byeolpyo,
    Seosik,
    Byeolji,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Annex {
    pub id: NodeId,
    pub kind: AnnexKind,
    pub number: Num,
    pub title: String,
    pub text: String,
    pub file: Option<FileRef>,
    pub deleted: bool,
    /// 파일에서 읽은 글(칸 단위 개정문용). `annex_text::fill`이 채운다.
    #[serde(default)]
    pub content: Option<crate::annex_text::AnnexText>,
}

/// 트리 걷기 도우미.
pub fn walk<'a>(nodes: &'a [Node], f: &mut impl FnMut(&'a Node, Option<&'a Node>)) {
    fn go<'a>(
        nodes: &'a [Node],
        parent: Option<&'a Node>,
        f: &mut impl FnMut(&'a Node, Option<&'a Node>),
    ) {
        for n in nodes {
            f(n, parent);
            go(&n.children, Some(n), f);
        }
    }
    go(nodes, None, f);
}

pub fn find(nodes: &[Node], id: NodeId) -> Option<&Node> {
    nodes.iter().find_map(|n| {
        if n.id == id {
            Some(n)
        } else {
            find(&n.children, id)
        }
    })
}
