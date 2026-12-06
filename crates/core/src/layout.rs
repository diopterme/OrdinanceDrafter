//! 한양신명조 14pt 줄 나눔 어림. 한글 없이 대비표 줄표 수와 칸 높이를 정하려고 한글의 줄 나눔을 흉내 낸다.
//! 근거: `notes/hwpx-research/dash-width.md` (한글 저장 견본 88줄로 맞춤).

use crate::import::text::line_kind;
use crate::model::Kind;

/// 글자 크기(HWPUNIT).
pub const EM: f64 = 1400.0;
/// 대비표 칸 글 폭: 칸 22393 − 칸 여백 566×2.
pub const CELL_WIDTH: f64 = 21261.0;
/// 줄이 넘칠 때 공백이 줄어드는 한도(condense 25).
const SPACE_MIN: f64 = 0.75;

/// 0x21–0x7E 폭(1/1000em). rhwp `ASCII_2` 표.
const ASCII: [u16; 94] = [
    325, 423, 450, 602, 920, 814, 386, 395, 374, 524, 567, 235, 572, 244, 390, 500, 500, 500, 500,
    500, 500, 500, 500, 500, 500, 276, 292, 729, 570, 734, 511, 920, 794, 704, 690, 749, 677, 654,
    742, 784, 337, 450, 792, 645, 959, 777, 748, 629, 755, 703, 648, 774, 773, 780, 1037, 754, 769,
    599, 362, 397, 352, 429, 500, 382, 509, 556, 485, 543, 482, 352, 588, 560, 277, 314, 557, 274,
    858, 564, 516, 534, 548, 405, 486, 351, 562, 581, 840, 590, 574, 474, 418, 280, 421, 500,
];

/// 글자 폭(em).
fn width(c: char) -> f64 {
    match c {
        ' ' => 0.5,
        '!'..='~' => f64::from(ASCII[c as usize - 0x21]) / 1000.0,
        '“' | '”' | '‘' | '’' => 0.446,
        '·' => 0.38,
        _ => 1.0,
    }
}

/// 글 폭(em). 화면 대비표가 한글과 같은 자리에 글을 놓을 때 쓴다.
pub fn text_width(s: &str) -> f64 {
    s.chars().map(width).sum()
}

/// 내어쓰기(HWPUNIT, 원본 양식 값). 둘째 줄부터 이만큼 좁다.
pub fn hang(kind: &Kind) -> u32 {
    match kind {
        Kind::Jo | Kind::Hang => 1400,
        Kind::Ho => 2440,
        Kind::Mok => 4540,
        Kind::Sub1 => 5420,
        Kind::Sub2 => 7520,
        Kind::Sub3 => 8780,
        Kind::Sub4 => 10880,
        _ => 0,
    }
}

/// 줄 앞 빈칸 수(원본 F-088 3.3, 사람 대비표도 같음): 편 2, 장 3, 절 4, 관 5, 조 0, 항 2(①은 1), 호 2, 목 4,
/// 세호 6, 세목 8, 세세호 10, 세세목 12.
pub fn lead_spaces(line: &str) -> usize {
    let t = line.trim_start_matches('_');
    match line_kind(t) {
        Some(Kind::Pyeon | Kind::Ho) => 2,
        Some(Kind::Jang) => 3,
        Some(Kind::Jeol | Kind::Mok) => 4,
        Some(Kind::Gwan) => 5,
        Some(Kind::Hang) => {
            if t.starts_with('①') {
                1
            } else {
                2
            }
        }
        Some(Kind::Sub1) => 6,
        Some(Kind::Sub2) => 8,
        Some(Kind::Sub3) => 10,
        Some(Kind::Sub4) => 12,
        _ => 0,
    }
}

/// 줄 첫머리에 올 수 없는 글자. 넘칠 때 앞 글자와 함께 다음 줄로 간다(한글 저장 견본 대비표 17칸으로 확인).
const NO_LINE_START: &[char] = &[
    '.', ',', ')', ']', '}', '」', '』', '”', '’', ':', ';', '!', '?', '%', 'ㆍ', '·', '…',
];

/// 글자 자리: 줄(1부터), 칸(줄 안 글자 순서, 1부터), 가로 위치(줄 머리부터, em).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
    pub x: f64,
}

/// 줄마다 시작 글자 번호. 글자 단위로 나누고, 공백은 0.75배까지 줄며, 줄 끝 공백은 폭에 넣지 않는다.
fn line_starts(chars: &[char], line_width: f64, hang: f64) -> Vec<usize> {
    let mut starts = vec![0];
    let (mut solid, mut spaces) = (0.0, 0.0);
    for (i, &c) in chars.iter().enumerate() {
        let w = width(c) * EM;
        let start = *starts.last().unwrap();
        let limit = if starts.len() == 1 {
            line_width
        } else {
            line_width - hang
        };
        if c != ' ' && i > start && solid + w + spaces * SPACE_MIN > limit {
            let b = if NO_LINE_START.contains(&c) && i - 1 > start {
                i - 1
            } else {
                i
            };
            starts.push(b);
            solid = chars[b..i]
                .iter()
                .filter(|&&d| d != ' ')
                .map(|&d| width(d) * EM)
                .sum();
            spaces = chars[b..i]
                .iter()
                .filter(|&&d| d == ' ')
                .map(|&d| width(d) * EM)
                .sum();
        }
        if c == ' ' { spaces += w } else { solid += w }
    }
    starts
}

/// 줄마다 시작 글자 번호(글자 단위). 한글이 저장하는 줄 기록(`lineseg textpos`)과 같은 값.
pub fn starts(text: &str, line_width: f64) -> Vec<usize> {
    let chars: Vec<char> = text.chars().collect();
    line_starts(&chars, line_width, text_hang(text))
}

/// 이 줄의 내어쓰기(HWPUNIT). 둘째 줄부터 이만큼 들어간다.
pub fn text_hang(text: &str) -> f64 {
    line_kind(text.trim_start()).map_or(0, |k| hang(&k)) as f64
}

/// 글자마다 자리와 맨 끝 커서 자리(글자 수 + 1개).
pub fn positions(text: &str, line_width: f64) -> Vec<Pos> {
    let chars: Vec<char> = text.chars().collect();
    let starts = starts(text, line_width);
    let mut out = Vec::with_capacity(chars.len() + 1);
    let mut line = 0;
    let mut x = 0.0;
    for (i, &c) in chars.iter().enumerate() {
        if line + 1 < starts.len() && i == starts[line + 1] {
            line += 1;
            x = 0.0;
        }
        out.push(Pos {
            line: line + 1,
            col: i - starts[line] + 1,
            x,
        });
        x += width(c);
    }
    out.push(Pos {
        line: line + 1,
        col: chars.len() - starts[line] + 1,
        x,
    });
    out
}

/// 줄 수.
pub fn lines(text: &str, line_width: f64) -> usize {
    positions(text, line_width).last().map_or(1, |p| p.line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_lines_match_measured() {
        // dash-width.md 5절: 칸 한 줄에 한글 15자, 줄표 26개
        assert_eq!(lines(&"가".repeat(15), CELL_WIDTH), 1);
        assert_eq!(lines(&"가".repeat(16), CELL_WIDTH), 2);
        assert_eq!(lines(&"-".repeat(26), CELL_WIDTH), 1);
        assert_eq!(lines(&"-".repeat(27), CELL_WIDTH), 2);
        // 「① 군수는 법 제12조에 따라 보육수요와」: 「보육수요와」는 첫 줄 18번째 칸
        let p = positions("① 군수는 법 제12조에 따라 보육수요와", CELL_WIDTH);
        assert_eq!((p[17].line, p[17].col), (1, 18));
    }

    /// 한글이 저장한 줄 시작 자리(봉화군 조례 입법예고문 대비표, 칸 글 폭 21260)와 같아야 한다.
    #[test]
    fn matches_hangul_saved_line_starts() {
        let cases: [(&str, &[usize]); 3] = [
            (
                "  ② 가맹점 등록사항을 변경하거나 해지하고자 하는 자는 별지 제5호의 서식의 복지이용권(바우처)카드 등록 변경ㆍ해지 신청서를 군수에게 제출해야 한다.",
                &[0, 18, 35, 51, 67, 82],
            ),
            (
                "제9조(업무협약 체결) ① 군수는 목욕장업소 및 이ㆍ미용업소를 운영하는 사업주(이하 “사업주”라 한다) 및 카드발급 금융업체와 「노인건강증진비 복지이용권(바우처)카드 지원 업무협약」을 체결하고, 그 협약 내용에 따라 사업비와 수수료를 지급할 수 있다.",
                &[0, 19, 35, 52, 69, 84, 99, 116, 132],
            ),
            (
                "제3조(지원대상자) ------------------------------------- 봉화군------------------------------------------------------------. -------------------------------.",
                &[0, 22, 46, 68, 92, 117, 141],
            ),
        ];
        for (text, want) in cases {
            let p = positions(text, 21260.0);
            let got: Vec<usize> = p
                .iter()
                .enumerate()
                .filter(|(_, q)| q.col == 1)
                .map(|(i, _)| i)
                .filter(|&i| i < text.chars().count())
                .collect();
            assert_eq!(got, want, "{text}");
        }
    }

    #[test]
    fn second_line_narrower_by_hang() {
        // 조: 둘째 줄은 1400 좁아 한글 14자
        let t = format!("제1조 {}", "가".repeat(40));
        let p = positions(&t, CELL_WIDTH);
        let second: Vec<_> = p.iter().filter(|x| x.line == 2).collect();
        assert_eq!(second.len(), 14);
    }
}
