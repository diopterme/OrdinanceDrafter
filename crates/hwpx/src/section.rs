//! 본문 구역(`Contents/section*.xml`)의 빈칸 찾기·바꾸기. `docs/hwpx-output.md` 3절.

use std::sync::LazyLock;

use regex::Regex;

static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{\s*([^{}]+?)\s*\}\}").unwrap());
static FIELD_BEGIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<hp:ctrl><hp:fieldBegin id="(\d+)" type="CLICK_HERE" name="([^"]*)"[^>]*>.*?</hp:fieldBegin></hp:ctrl>"#).unwrap()
});
static T_TEXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<hp:t>[^<]*</hp:t>").unwrap());

/// XML 1.0이 허락하지 않는 글자(탭ㆍ줄바꿈 밖의 제어 문자, U+FFFE, U+FFFF)를 뺀 글.
/// 붙여 넣은 글에 섞여 오면 한글이 파일을 열지 못한다.
pub fn xml_chars(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '\u{0}'..='\u{8}' | '\u{B}' | '\u{C}' | '\u{E}'..='\u{1F}' | '\u{FFFE}' | '\u{FFFF}')).collect()
}

pub fn escape(s: &str) -> String {
    xml_chars(s)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// 누름틀을 같은 이름의 글자 빈칸 `{{이름}}`으로 바꾼다. 누름틀 안 글은 지운다.
pub fn fields_to_marks(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(c) = FIELD_BEGIN.captures(rest) {
        let m = c.get(0).unwrap();
        let (id, name) = (c[1].to_string(), c[2].to_string());
        out.push_str(&rest[..m.start()]);
        out.push_str(&format!("<hp:t>{{{{{}}}}}</hp:t>", escape(&name)));
        let after = &rest[m.end()..];
        let end_tag = format!("<hp:fieldEnd beginIDRef=\"{id}\"");
        match after.find(&end_tag) {
            Some(e) => {
                let close = e + after[e..]
                    .find("</hp:ctrl>")
                    .map_or(0, |x| x + "</hp:ctrl>".len());
                // 끝 표시 앞 <hp:ctrl> 여는 태그까지 지운다
                let inner_end = after[..e].rfind("<hp:ctrl>").unwrap_or(e);
                let inner = T_TEXT.replace_all(&after[..inner_end], "<hp:t/>");
                out.push_str(&inner);
                rest = &after[close..];
            }
            None => rest = after,
        }
    }
    out.push_str(rest);
    out
}

/// 가장 안쪽 문단들의 [시작, 끝) 자리(표 안 문단 포함, 표를 품은 문단 제외).
pub fn innermost_paragraphs(xml: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut stack: Vec<(usize, bool)> = Vec::new();
    let mut i = 0;
    while i < xml.len() {
        let rest = &xml[i..];
        if rest.starts_with("<hp:p ") || rest.starts_with("<hp:p>") {
            if let Some(top) = stack.last_mut() {
                top.1 = true;
            }
            stack.push((i, false));
            i += 5;
        } else if rest.starts_with("</hp:p>") {
            let end = i + "</hp:p>".len();
            if let Some((s, has_child)) = stack.pop()
                && !has_child
            {
                out.push((s, end));
            }
            i = end;
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    out.sort();
    out
}

/// 문단 안 `<hp:t>` 글 조각들의 [시작, 끝) 자리(문단 기준).
pub fn text_spans(p: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(k) = p[from..].find("<hp:t>") {
        let s = from + k + "<hp:t>".len();
        let Some(e) = p[s..].find("</hp:t>").map(|x| s + x) else {
            break;
        };
        // 조각 안 하위 태그(<hp:tab/> 등)를 경계로 나눈다
        let mut seg = s;
        for (k, _) in p[s..e].match_indices('<') {
            out.push((seg, s + k));
            seg = s + k + p[s + k..e].find('>').map_or(1, |x| x + 1);
        }
        out.push((seg, e));
        from = e;
    }
    out
}

pub fn joined_text(p: &str) -> String {
    text_spans(p)
        .iter()
        .map(|&(s, e)| unescape(&p[s..e]))
        .collect()
}

/// 문단 안 글자 빈칸을 바꾼다. 조각에 나뉜 `{{…}}`도 찾는다. 바꾼 이름들을 돌려준다.
pub fn replace_text_marks(
    p: &str,
    value: &dyn Fn(&str) -> Option<String>,
) -> (String, Vec<String>) {
    let spans = text_spans(p);
    let pieces: Vec<String> = spans.iter().map(|&(s, e)| unescape(&p[s..e])).collect();
    let joined: String = pieces.concat();
    // 이어 붙인 글의 글자 자리 → (조각 번호, 조각 안 자리)
    let mut owner = Vec::new();
    for (k, piece) in pieces.iter().enumerate() {
        for (off, _) in piece.char_indices() {
            owner.push((k, off));
        }
    }
    let byte_to_char = |b: usize| joined[..b].chars().count();
    let mut new_pieces = pieces.clone();
    let mut names = Vec::new();
    let found: Vec<(usize, usize, String)> = MARK
        .captures_iter(&joined)
        .map(|c| {
            (
                c.get(0).unwrap().start(),
                c.get(0).unwrap().end(),
                c[1].to_string(),
            )
        })
        .collect();
    // 뒤에서부터 바꾸어야 앞 자리가 흔들리지 않는다
    for (bs, be, name) in found.into_iter().rev() {
        let Some(v) = value(&name) else { continue };
        let (cs, ce) = (byte_to_char(bs), byte_to_char(be));
        let (k0, o0) = owner[cs];
        let (k1, o1) = owner[ce - 1];
        let last_char_len = new_pieces[k1][o1..]
            .chars()
            .next()
            .map_or(0, char::len_utf8);
        if k0 == k1 {
            new_pieces[k0].replace_range(o0..o1 + last_char_len, &v);
        } else {
            new_pieces[k1].replace_range(..o1 + last_char_len, "");
            for piece in new_pieces.iter_mut().take(k1).skip(k0 + 1) {
                piece.clear();
            }
            new_pieces[k0].replace_range(o0.., &v);
        }
        names.push(name);
    }
    let mut out = String::new();
    let mut last = 0;
    for (&(s, e), piece) in spans.iter().zip(&new_pieces) {
        out.push_str(&p[last..s]);
        out.push_str(&escape(piece));
        last = e;
    }
    out.push_str(&p[last..]);
    (out, names)
}

/// 문단에 들어 있는 빈칸 이름들.
pub fn marks_in(p: &str) -> Vec<String> {
    MARK.captures_iter(&joined_text(p))
        .map(|c| c[1].to_string())
        .collect()
}

/// `{{`만 있고 `}}`가 없는 문단인가.
pub fn has_open_mark(p: &str) -> bool {
    let t = MARK.replace_all(&joined_text(p), "").into_owned();
    t.contains("{{")
}

/// 문단 빈칸: 문단 글이 빈칸 하나뿐이면 그 이름.
pub fn sole_mark(p: &str) -> Option<String> {
    let t = joined_text(p);
    let c = MARK.captures(t.trim())?;
    (c.get(0)?.as_str() == t.trim()).then(|| c[1].to_string())
}

/// 이 문단이 구역 설정·조판 부호를 품었는가(통째로 바꾸면 안 됨).
pub fn has_controls(p: &str) -> bool {
    p.contains("<hp:secPr")
        || p.contains("<hp:ctrl>")
        || p.contains("<hp:tbl")
        || p.contains("<hp:pic")
}

/// 문단의 글을 모두 지운다(구역 설정은 남김).
pub fn clear_text(p: &str) -> String {
    T_TEXT.replace_all(p, "<hp:t/>").into_owned()
}

pub fn attr_of(p: &str, name: &str) -> Option<String> {
    // 여는 태그만 넘겨받아 `>`가 없을 수도 있다.
    let head = p.find('>').map_or(p, |k| &p[..k]);
    let key = format!(" {name}=\"");
    let i = head.find(&key)? + key.len();
    Some(head[i..i + head[i..].find('"')?].to_string())
}

/// 문단 첫 글자 모양 번호.
pub fn first_char_pr(p: &str) -> Option<String> {
    let i = p.find("charPrIDRef=\"")? + "charPrIDRef=\"".len();
    Some(p[i..i + p[i..].find('"')?].to_string())
}

/// 쪽 설정이 없을 때의 본문 폭: A4(210mm) − 좌우 여백 30mm씩 = 150mm.
const A4_TEXT_WIDTH: u32 = 42520;

/// 본문 폭(HWPUNIT): 용지 폭 − 왼쪽·오른쪽 여백 − 제본 여백.
pub fn text_width(section: &str) -> u32 {
    let num = |tag: &str, name: &str| {
        attr_of(tag, name)
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0)
    };
    let Some(i) = section.find("<hp:pagePr ") else {
        return A4_TEXT_WIDTH;
    };
    let page = &section[i..];
    let w = num(page, "width");
    let Some(m) = page.find("<hp:margin ") else {
        return w;
    };
    let margin = &page[m..];
    w.saturating_sub(num(margin, "left") + num(margin, "right") + num(margin, "gutter"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_mark_across_runs() {
        let p = r#"<hp:p id="0"><hp:run charPrIDRef="1"><hp:t>법령: {{법령</hp:t></hp:run><hp:run charPrIDRef="2"><hp:t>안명}} 끝</hp:t></hp:run></hp:p>"#;
        let (out, names) = replace_text_marks(p, &|n| {
            (n == "법령안명").then(|| "시험법 일부개정법률안".to_string())
        });
        assert_eq!(names, ["법령안명"]);
        assert_eq!(joined_text(&out), "법령: 시험법 일부개정법률안 끝");
        assert!(
            out.contains(r#"<hp:run charPrIDRef="1"><hp:t>법령: 시험법 일부개정법률안</hp:t>"#),
            "{out}"
        );
    }

    #[test]
    fn spaces_inside_and_escape() {
        let p = r#"<hp:p><hp:run><hp:t>{{ 제명 }}</hp:t></hp:run></hp:p>"#;
        let (out, _) = replace_text_marks(p, &|_| Some("A&B<법>".into()));
        assert!(out.contains("<hp:t>A&amp;B&lt;법&gt;</hp:t>"));
        assert_eq!(sole_mark(p).as_deref(), Some("제명"));
    }

    #[test]
    fn click_here_field_becomes_mark() {
        let x = r#"<hp:run charPrIDRef="3"><hp:ctrl><hp:fieldBegin id="20" type="CLICK_HERE" name="제안이유" editable="1"><hp:parameters cnt="0"/></hp:fieldBegin></hp:ctrl><hp:t>여기에 입력</hp:t><hp:ctrl><hp:fieldEnd beginIDRef="20" fieldid="9"/></hp:ctrl></hp:run>"#;
        let y = fields_to_marks(x);
        assert_eq!(
            y,
            r#"<hp:run charPrIDRef="3"><hp:t>{{제안이유}}</hp:t><hp:t/></hp:run>"#
        );
    }

    #[test]
    fn innermost_skips_table_holder() {
        let x = r#"<hp:p id="1"><hp:run><hp:tbl><hp:tr><hp:tc><hp:subList><hp:p id="2"><hp:run><hp:t>칸</hp:t></hp:run></hp:p></hp:subList></hp:tc></hp:tr></hp:tbl></hp:run></hp:p><hp:p id="3"><hp:run/></hp:p>"#;
        let ps = innermost_paragraphs(x);
        assert_eq!(ps.len(), 2);
        assert!(x[ps[0].0..ps[0].1].contains("칸"));
    }

    #[test]
    fn open_mark_detected() {
        assert!(has_open_mark(
            r#"<hp:p><hp:run><hp:t>{{제안</hp:t></hp:run></hp:p>"#
        ));
        assert!(!has_open_mark(
            r#"<hp:p><hp:run><hp:t>{{제안이유}}</hp:t></hp:run></hp:p>"#
        ));
    }
}
