//! 글꼴·글자 모양·문단 모양·스타일·테두리 목록(`Contents/header.xml`).
//!
//! 있던 항목은 한 글자도 바꾸지 않고, 필요한 항목은 목록 끝에 더한 뒤 개수(`itemCnt`)만 고친다.

use std::sync::LazyLock;

use regex::Regex;

use crate::section::attr_of;

static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\bid="(\d+)""#).unwrap());

pub struct Header {
    pub xml: String,
}

/// 스타일 한 줄의 값.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyleRef {
    pub id: u32,
    pub para: u32,
    pub chars: u32,
}

impl Header {
    pub fn new(xml: String) -> Self {
        Self { xml }
    }

    /// `<hh:charPr id="3" …>…</hh:charPr>` 같은 항목 하나.
    pub fn item(&self, tag: &str, id: u32) -> Option<String> {
        let open = format!("<hh:{tag} id=\"{id}\"");
        let i = self.xml.find(&open)?;
        let rest = &self.xml[i..];
        let gt = rest.find('>')?;
        if rest[..gt].ends_with('/') {
            return Some(rest[..=gt].to_string());
        }
        let close = format!("</hh:{tag}>");
        let j = rest.find(&close)? + close.len();
        Some(rest[..j].to_string())
    }

    pub fn style(&self, name: &str) -> Option<StyleRef> {
        let needle = format!(" name=\"{name}\"");
        let mut from = 0;
        while let Some(k) = self.xml[from..].find("<hh:style ") {
            let i = from + k;
            let j = i + self.xml[i..].find('>')?;
            let tag = &self.xml[i..=j];
            if tag.contains(&needle) && attr_of(tag, "type").as_deref() == Some("PARA") {
                return Some(StyleRef {
                    id: attr_of(tag, "id")?.parse().ok()?,
                    para: attr_of(tag, "paraPrIDRef")?.parse().ok()?,
                    chars: attr_of(tag, "charPrIDRef")?.parse().ok()?,
                });
            }
            from = j;
        }
        None
    }

    fn list_span(&self, list: &str) -> Option<(usize, usize)> {
        let open = format!("<hh:{list} ");
        let i = self.xml.find(&open)?;
        let close = format!("</hh:{list}>");
        let j = self.xml[i..].find(&close)? + i;
        Some((i, j))
    }

    /// 목록의 항목 수(실제로 센 값).
    pub fn count(&self, list: &str, item: &str) -> usize {
        self.list_span(list).map_or(0, |(i, j)| {
            self.xml[i..j].matches(&format!("<hh:{item} ")).count()
        })
    }

    /// 목록 머리의 `itemCnt`.
    pub fn declared(&self, list: &str) -> Option<usize> {
        let (i, _) = self.list_span(list)?;
        let tag = &self.xml[i..i + self.xml[i..].find('>')?];
        attr_of(tag, "itemCnt")?.parse().ok()
    }

    /// 목록 끝에 항목을 더하고 새 번호를 돌려준다. `item_xml`의 id는 새 번호로 바꾼다.
    pub fn append(&mut self, list: &str, item: &str, item_xml: &str) -> u32 {
        let (i, j) = self.list_span(list).expect("목록이 있어야 한다");
        // 하위 요소에도 id가 있을 수 있어 항목 머리만 본다.
        let new_id = self.xml[i..j]
            .match_indices(&format!("<hh:{item} "))
            .filter_map(|(k, _)| {
                let tag = &self.xml[i + k..i + k + self.xml[i + k..].find('>')?];
                attr_of(tag, "id")?.parse::<u32>().ok()
            })
            .max()
            .map_or(0, |m| m + 1);
        let fixed = ID
            .replace(item_xml, format!("id=\"{new_id}\"").as_str())
            .into_owned();
        self.xml.insert_str(j, &fixed);
        let n = self.count(list, item);
        self.set_count(list, n);
        new_id
    }

    fn set_count(&mut self, list: &str, n: usize) {
        let (i, _) = self.list_span(list).unwrap();
        let gt = i + self.xml[i..].find('>').unwrap();
        let tag = self.xml[i..gt].to_string();
        let new_tag = match attr_of(&tag, "itemCnt") {
            Some(old) => tag.replacen(
                &format!("itemCnt=\"{old}\""),
                &format!("itemCnt=\"{n}\""),
                1,
            ),
            None => tag,
        };
        self.xml.replace_range(i..gt, &new_tag);
    }

    /// 글꼴 이름의 번호(언어별 목록마다). 없으면 더한다.
    pub fn ensure_font(&mut self, face: &str) -> Vec<(String, u32)> {
        let langs = [
            "HANGUL", "LATIN", "HANJA", "JAPANESE", "OTHER", "SYMBOL", "USER",
        ];
        let mut out = Vec::new();
        for lang in langs {
            let open = format!("<hh:fontface lang=\"{lang}\"");
            let Some(i) = self.xml.find(&open) else {
                continue;
            };
            let j = i + self.xml[i..].find("</hh:fontface>").unwrap();
            let block = &self.xml[i..j];
            let face = &crate::section::escape(face);
            let existing = block.match_indices("<hh:font ").find_map(|(k, _)| {
                let tag = &block[k..k + block[k..].find('>')?];
                (attr_of(tag, "face").as_deref() == Some(face.as_str()))
                    .then(|| attr_of(tag, "id")?.parse::<u32>().ok())
                    .flatten()
            });
            let id = match existing {
                Some(id) => id,
                None => {
                    let n = block.matches("<hh:font ").count() as u32;
                    let font = format!(
                        r#"<hh:font id="{n}" face="{face}" type="HFT" isEmbedded="0"><hh:typeInfo familyType="FCAT_MYUNGJO" weight="0" proportion="0" contrast="0" strokeVariation="0" armStyle="0" letterform="0" midline="0" xHeight="0"/></hh:font>"#
                    );
                    self.xml.insert_str(j, &font);
                    let gt = i + self.xml[i..].find('>').unwrap();
                    let tag = self.xml[i..gt].to_string();
                    if let Some(old) = attr_of(&tag, "fontCnt") {
                        let new_tag = tag.replacen(
                            &format!("fontCnt=\"{old}\""),
                            &format!("fontCnt=\"{}\"", n + 1),
                            1,
                        );
                        self.xml.replace_range(i..gt, &new_tag);
                    }
                    n
                }
            };
            out.push((lang.to_ascii_lowercase(), id));
        }
        out
    }
}

/// 글자 모양 복사본 고치기.
pub mod chars {
    fn replace_attr(xml: &str, name: &str, value: &str) -> String {
        let key = format!(" {name}=\"");
        match xml.find(&key) {
            Some(i) => {
                let s = i + key.len();
                let e = s + xml[s..].find('"').unwrap();
                format!("{}{value}{}", &xml[..s], &xml[e..])
            }
            None => xml.to_string(),
        }
    }

    /// 하위 요소를 스키마 순서에 맞는 자리(offset·italic·bold 뒤)에 넣는다.
    fn insert_after_basics(xml: &str, el: &str) -> String {
        let anchors = ["<hh:underline", "<hh:bold/>", "<hh:italic/>"];
        for a in anchors {
            if let Some(i) = xml.find(a) {
                let end = i + xml[i..].find("/>").unwrap() + 2;
                return format!("{}{el}{}", &xml[..end], &xml[end..]);
            }
        }
        let i = xml
            .find("<hh:offset")
            .map(|i| i + xml[i..].find("/>").unwrap() + 2)
            .unwrap_or(xml.rfind("</hh:charPr>").unwrap());
        format!("{}{el}{}", &xml[..i], &xml[i..])
    }

    pub fn underline(xml: &str) -> String {
        let u = r##"<hh:underline type="BOTTOM" shape="SOLID" color="#000000"/>"##;
        if let Some(i) = xml.find("<hh:underline") {
            let e = i + xml[i..].find("/>").unwrap() + 2;
            return format!("{}{u}{}", &xml[..i], &xml[e..]);
        }
        insert_after_basics(xml, u)
    }

    pub fn bold(xml: &str, height: u32) -> String {
        let x = replace_attr(xml, "height", &height.to_string());
        if x.contains("<hh:bold/>") {
            return x;
        }
        // bold는 italic 뒤, underline 앞
        if let Some(i) = x.find("<hh:underline") {
            return format!("{}<hh:bold/>{}", &x[..i], &x[i..]);
        }
        insert_after_basics(&x, "<hh:bold/>")
    }

    pub fn plain(xml: &str, height: u32, fonts: &[(String, u32)]) -> String {
        let mut x = replace_attr(xml, "height", &height.to_string());
        if let Some(i) = x.find("<hh:fontRef ") {
            let e = i + x[i..].find("/>").unwrap() + 2;
            let mut tag = x[i..e].to_string();
            for (lang, id) in fonts {
                tag = replace_attr(&tag, lang, &id.to_string());
            }
            x.replace_range(i..e, &tag);
        }
        // 밑줄·굵게 없는 보통 글자
        x = x.replace("<hh:bold/>", "").replace("<hh:italic/>", "");
        // 밑줄 없음도 요소로 남긴다(한글 저장 꼴)
        if let Some(i) = x.find("<hh:underline") {
            let e = i + x[i..].find("/>").unwrap() + 2;
            x.replace_range(
                i..e,
                r##"<hh:underline type="NONE" shape="SOLID" color="#000000"/>"##,
            );
        }
        x
    }
}

/// 문단 모양 복사본 고치기.
pub mod paras {
    use std::sync::LazyLock;

    use regex::Regex;

    static INTENT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"<hc:intent value="-?\d+""#).unwrap());
    static LINE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"<hh:lineSpacing type="\w+" value="\d+""#).unwrap());
    static ALIGN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"<hh:align horizontal="\w+""#).unwrap());
    static LEFT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"<hc:(left|prev|next) value="-?\d+""#).unwrap());

    /// `intent`는 HWPUNIT(1pt = 100). `<hp:case>` 칸은 그대로, 그 밖(`<hp:default>`, 옛 모양)은 2배로 적는다.
    pub fn shaped(xml: &str, intent: i32, line_percent: u32, center: bool) -> String {
        let case_end = xml.find("</hp:case>");
        let case_start = xml.find("<hp:case");
        let mut out = String::new();
        let mut last = 0;
        for m in INTENT.find_iter(xml) {
            let in_case = matches!((case_start, case_end), (Some(s), Some(e)) if m.start() > s && m.start() < e);
            let v = if in_case { intent } else { intent * 2 };
            out.push_str(&xml[last..m.start()]);
            out.push_str(&format!("<hc:intent value=\"{v}\""));
            last = m.end();
        }
        out.push_str(&xml[last..]);
        let out = LEFT
            .replace_all(&out, |c: &regex::Captures| {
                format!("<hc:{} value=\"0\"", &c[1])
            })
            .into_owned();
        let out = LINE
            .replace_all(
                &out,
                format!("<hh:lineSpacing type=\"PERCENT\" value=\"{line_percent}\"").as_str(),
            )
            .into_owned();
        let align = if center { "CENTER" } else { "JUSTIFY" };
        ALIGN
            .replace_all(&out, format!("<hh:align horizontal=\"{align}\"").as_str())
            .into_owned()
    }

    /// 줄 나눔(원본 양식 값): 공백 최소 75%(condense 25), 영문·「-」은 글자 단위(줄표 덩어리가 통째로 넘어가지 않게).
    /// 표 안 가운데 줄(제명_표·편장절관_표)은 한글도 글자 단위.
    pub fn wrapping(xml: &str, by_char: bool) -> String {
        static CONDENSE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#" condense="\d+""#).unwrap());
        static LATIN: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#" breakLatinWord="\w+""#).unwrap());
        static NON_LATIN: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#" breakNonLatinWord="\w+""#).unwrap());
        let x = CONDENSE.replace(xml, r#" condense="25""#).into_owned();
        let x = LATIN
            .replace(&x, r#" breakLatinWord="BREAK_WORD""#)
            .into_owned();
        if by_char {
            NON_LATIN
                .replace(&x, r#" breakNonLatinWord="BREAK_WORD""#)
                .into_owned()
        } else {
            x
        }
    }
}

/// 표 테두리: `sides`(l·r·t·b)에 든 변만 실선 0.12mm, 나머지는 없음.
pub fn solid_border(base: &str, sides: &str) -> String {
    static SIDE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"<hh:(left|right|top|bottom)Border type="\w+" width="[^"]*""#).unwrap()
    });
    static DIAG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"<hh:diagonal type="\w+""#).unwrap());
    let x = SIDE
        .replace_all(base, |c: &regex::Captures| {
            let on = sides.contains(&c[1][..1]);
            format!(
                "<hh:{}Border type=\"{}\" width=\"0.12 mm\"",
                &c[1],
                if on { "SOLID" } else { "NONE" }
            )
        })
        .into_owned();
    DIAG.replace_all(&x, "<hh:diagonal type=\"NONE\"")
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = r#"<hh:head><hh:refList><hh:fontfaces itemCnt="1"><hh:fontface lang="HANGUL" fontCnt="1"><hh:font id="0" face="바탕" type="TTF" isEmbedded="0"/></hh:fontface></hh:fontfaces><hh:charProperties itemCnt="2"><hh:charPr id="0" height="1000"><hh:fontRef hangul="0"/><hh:offset hangul="0"/></hh:charPr><hh:charPr id="1" height="1000"><hh:fontRef hangul="0"/><hh:offset hangul="0"/></hh:charPr></hh:charProperties><hh:styles itemCnt="1"><hh:style id="0" type="PARA" name="바탕글" engName="Normal" paraPrIDRef="0" charPrIDRef="1" nextStyleIDRef="0" langID="1042" lockForm="0"/></hh:styles></hh:refList></hh:head>"#;

    #[test]
    fn append_and_count() {
        let mut h = Header::new(H.into());
        let base = h.item("charPr", 1).unwrap();
        let id = h.append("charProperties", "charPr", &chars::underline(&base));
        assert_eq!(id, 2);
        assert_eq!(h.declared("charProperties"), Some(3));
        assert_eq!(h.count("charProperties", "charPr"), 3);
        assert!(
            h.item("charPr", 2)
                .unwrap()
                .contains(r#"<hh:offset hangul="0"/><hh:underline type="BOTTOM""#)
        );
        assert_eq!(
            h.style("바탕글"),
            Some(StyleRef {
                id: 0,
                para: 0,
                chars: 1
            })
        );
        assert_eq!(h.style("조"), None);
    }

    #[test]
    fn fonts_added_once() {
        let mut h = Header::new(H.into());
        assert_eq!(h.ensure_font("한양신명조"), vec![("hangul".to_string(), 1)]);
        assert_eq!(h.ensure_font("한양신명조"), vec![("hangul".to_string(), 1)]);
        assert!(h.xml.contains(r#"fontCnt="2""#));
    }

    #[test]
    fn para_values_case_and_default() {
        let x = r#"<hh:paraPr id="0"><hh:align horizontal="LEFT" vertical="BASELINE"/><hp:switch><hp:case x="y"><hh:margin><hc:intent value="0" unit="HWPUNIT"/></hh:margin><hh:lineSpacing type="PERCENT" value="160" unit="HWPUNIT"/></hp:case><hp:default><hh:margin><hc:intent value="0" unit="HWPUNIT"/></hh:margin><hh:lineSpacing type="PERCENT" value="160" unit="HWPUNIT"/></hp:default></hp:switch></hh:paraPr>"#;
        let y = paras::shaped(x, -1400, 230, false);
        assert!(y.contains(r#"<hp:case x="y"><hh:margin><hc:intent value="-1400""#));
        assert!(y.contains(r#"<hp:default><hh:margin><hc:intent value="-2800""#));
        assert_eq!(y.matches(r#"value="230""#).count(), 2);
        assert!(y.contains(r#"horizontal="JUSTIFY""#));
    }
}
