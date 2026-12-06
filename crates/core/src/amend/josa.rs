//! 조사 고르기. `docs/amendment-rules.md` 10절.

/// 받침 상태. `Rieul`은 ㄹ받침.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Coda {
    None,
    Rieul,
    Other,
}

const CLOSERS: &[char] = &[
    ')', '”', '"', '」', '’', '\'', ']', '>', '』', '〉', '》', ' ', '.', ',',
];

/// 끝 괄호 묶음을 뗀 글. 조사는 괄호 앞 말에 맞춘다: 「봉화군(이하 “군”이라 한다)을」(봉화군 조례 개정문).
fn before_paren(s: &str) -> &str {
    let t = s.trim_end_matches(['”', '"', ' ']);
    if !t.ends_with(')') {
        return s;
    }
    let mut depth = 0;
    for (i, c) in t.char_indices().rev() {
        match c {
            ')' => depth += 1,
            '(' => {
                depth -= 1;
                if depth == 0 {
                    let before = t[..i].trim_end();
                    // 괄호가 인용 전체(「“(등록)”」)면 그대로 읽는다
                    return if before.is_empty() || before.ends_with(['“', '"', '「']) {
                        s
                    } else {
                        before
                    };
                }
            }
            _ => {}
        }
    }
    s
}

/// 마지막으로 읽히는 글자의 받침. 읽을 수 없으면(한자 등) None.
fn coda(s: &str) -> Option<Coda> {
    let t = before_paren(s).trim_end_matches(CLOSERS);
    let c = t.chars().last()?;
    if ('가'..='힣').contains(&c) {
        let jong = (c as u32 - 0xAC00) % 28;
        return Some(match jong {
            0 => Coda::None,
            8 => Coda::Rieul,
            _ => Coda::Other,
        });
    }
    if c.is_ascii_digit() {
        return Some(digit_coda(t));
    }
    if c.is_ascii_alphabetic() {
        return Some(match c.to_ascii_uppercase() {
            'L' => Coda::Rieul,
            'M' | 'N' => Coda::Other,
            _ => Coda::None,
        });
    }
    None
}

/// 숫자는 읽는 소리로. 끝자리 0은 십·백·천·만 단위로 읽는다.
fn digit_coda(t: &str) -> Coda {
    let digits: String = t.chars().rev().take_while(|c| c.is_ascii_digit()).collect();
    let last = digits.chars().next().unwrap();
    if last != '0' || digits.len() == 1 {
        return match last {
            '1' | '7' | '8' => Coda::Rieul,
            '0' | '3' | '6' => Coda::Other,
            _ => Coda::None,
        };
    }
    // 10 십(ㅂ), 100 백(ㄱ), 1000 천(ㄴ), 10000 만(ㄴ): 모두 ㄹ 아닌 받침
    Coda::Other
}

/// `을`/`를`. 읽을 수 없으면 None.
pub fn eul(s: &str) -> Option<&'static str> {
    coda(s).map(|c| if c == Coda::None { "를" } else { "을" })
}

/// `으로`/`로`.
pub fn euro(s: &str) -> Option<&'static str> {
    coda(s).map(|c| if c == Coda::Other { "으로" } else { "로" })
}

/// `과`/`와`.
pub fn gwa(s: &str) -> Option<&'static str> {
    coda(s).map(|c| if c == Coda::None { "와" } else { "과" })
}

/// `은`/`는`.
pub fn eun(s: &str) -> Option<&'static str> {
    coda(s).map(|c| if c == Coda::None { "는" } else { "은" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn josa_follows_word_before_paren() {
        assert_eq!(eul("봉화군(이하 “군”이라 한다)"), Some("을"));
        assert_eq!(eul("“봉화군(이하 “군”이라 한다)”"), Some("을"));
        assert_eq!(eul("(괄호뿐)"), Some("을"));
        assert_eq!(eul("“(등록)”"), Some("을"));
        assert_eq!(eul("제3조의 제목 “(등록)”"), Some("을"));
    }

    #[test]
    fn picks() {
        assert_eq!(eul("“시장”"), Some("을"));
        assert_eq!(eul("제3조"), Some("를"));
        assert_eq!(eul("제1항"), Some("을"));
        assert_eq!(euro("“구청장”"), Some("으로"));
        assert_eq!(euro("“서울”"), Some("로"));
        assert_eq!(euro("제2조의2"), Some("로"));
        assert_eq!(euro("제4항"), Some("으로"));
        assert_eq!(euro("“1”"), Some("로"));
        assert_eq!(euro("“3”"), Some("으로"));
        assert_eq!(eul("“10”"), Some("을"));
        assert_eq!(eul("“5”"), Some("를"));
        assert_eq!(euro("“URL”"), Some("로"));
        assert_eq!(eul("“CCTV”"), Some("를"));
        assert_eq!(eun("이 법"), Some("은"));
        assert_eq!(eul("“法”"), None);
    }
}
