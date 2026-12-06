//! 알림 옆에 보일 기준 책 규정. 사용자 고름(2026-11-29): 책 그 쪽 글을 글로 바로 보인다.
//! 글은 책에서 고치지 않고 그대로 옮겼다(가운뎃점 글자만 「ㆍ」로 맞춤). 쪽은 책에 찍힌 쪽 번호.
//! 근거를 찾지 못한 알림(괄호 짝, 겹 빈칸, 번호 빠짐ㆍ겹침, 조 제목 차례, 지운 조를 가리킴)에는 붙이지 않는다.

#[derive(Debug, PartialEq, Eq)]
pub struct Basis {
    pub book: &'static str,
    pub page: u32,
    pub text: &'static str,
}

impl Basis {
    /// 알림 옆에 보일 한 줄: 「법령 입안ㆍ심사 기준(2026) 746쪽: …」.
    pub fn line(&self) -> String {
        format!("{} {}쪽: {}", self.book, self.page, self.text)
    }
}

const REVIEW: &str = "법령 입안ㆍ심사 기준(2026)";
const PLAIN: &str = "알기 쉬운 법령 정비기준(제10판)";

pub static JOINED_UNITS: Basis = Basis {
    book: REVIEW,
    page: 746,
    text: "개정 부분을 인용할 때에는 조ㆍ항ㆍ호ㆍ목을 붙여 쓰고, 본문ㆍ단서, 전단ㆍ후단은 띄어 쓰며, “중”은 맞춤법에 맞게 띄어 쓴다.",
};

pub static ANNEX_NAME: Basis = Basis {
    book: REVIEW,
    page: 740,
    text: "별표 또는 별지 서식의 제목에서는 “[별표]”, “[별지 서식]”과 같이 “[ ]”를 붙여 표시하고, 법령문에서 이를 인용할 때에는 “[ ]”를 쓰지 않고 “별표”, “별지 서식”과 같이 인용한다.",
};

pub static FORM_NAME: Basis = Basis {
    book: REVIEW,
    page: 773,
    text: "서식을 개정할 때에는 “[별지 제2호서식]을 별지와 같이 한다”와 같이 괄호[ ]를 사용하지 않고, “별지 제2호서식을 별지와 같이 한다”로 한다.",
};

pub static OTHER_LAW: Basis = Basis {
    book: REVIEW,
    page: 737,
    text: "어떤 법령 중에서 다른 법령의 조항을 인용할 경우에는 다른 법령의 제명과 해당 조항을 함께 표기하되, 둘 이상의 조항을 연이어 인용할 때에는 “「○○법」 제○조ㆍ 제○조 및 제○조”와 같이 다른 법령의 제명은 처음 나올 때에만 표기한다.",
};

pub static ABBR_PURPOSE: Basis = Basis {
    book: REVIEW,
    page: 799,
    text: "법령에서 약칭을 사용하려면 최초로 나오는 용어에서 약칭을 사용하되, 목적조항에서는 약칭을 사용하지 않기로 한다.",
};

pub static ABBR_FIRST: Basis = Basis {
    book: REVIEW,
    page: 799,
    text: "법령에서 약칭을 사용하려면 최초로 나오는 용어에서 약칭을 사용하되, 목적조항에서는 약칭을 사용하지 않기로 한다. 다만, 최초로 나오는 용어가 그 용어가 빈번히 사용되는 부분과 떨어져 있으면 자주 사용되는 부분의 첫 번째 용어에서 약칭할 수 있다.",
};

pub static ABBR_HEADING: Basis = Basis {
    book: REVIEW,
    page: 800,
    text: "해당 근거 조문이나 장ㆍ절에 앞서서 그 용어가 자주 사용될 때에는 최초로 나오는 조문에서 그 용어의 약칭을 사용하되, 해당 설립 근거 조문이나 장ㆍ절의 제목에서는 정식 명칭을 사용한다.",
};

pub static HANJA_ONCE: Basis = Basis {
    book: PLAIN,
    page: 28,
    text: "한자 병기는 법령에서 해당 용어가 맨 처음 나오는 곳에서 한 번만 병기하는 것을 원칙으로 한다. 다만, 해당 법령에서 혼동의 우려가 있으면 여러 번 할 수 있다.",
};

pub static SHIFTED_REFS: Basis = Basis {
    book: REVIEW,
    page: 756,
    text: "10개의 조로 된 법령에 제3조를 신설하는 경우 제3조를 신설하여 기존의 제3조부터 제10조까지를 제4조부터 제11조로 개정해야 하고 만약 조문의 내용에 제3조나 그 후의 조를 인용하는 경우에 이를 개정된 조번호로 일일이 개정해야 한다.",
};

pub static RENAMED_LAW: Basis = Basis {
    book: REVIEW,
    page: 721,
    text: "법령의 제명이나 용어가 바뀐 경우 그를 인용하고 있는 다른 법령의 해당 부분의 정리를 위한 개정",
};
