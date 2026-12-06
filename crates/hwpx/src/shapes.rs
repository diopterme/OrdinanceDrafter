//! 채울 문단ㆍ표 XML과, 그러려고 서식 머리(header.xml)에 더하는 글자ㆍ문단 모양.

use crate::*;

pub(crate) const OFFICIAL_FONT: &str = "한양신명조";
pub(crate) const BODY_HEIGHT: u32 = 1400;
pub(crate) const KNOWN: [&str; 11] = [
    "법령안명",
    "제명",
    "제안이유",
    "주요내용",
    "개정문",
    "부칙",
    "대비표",
    "공고문",
    "의견서",
    "현행전문",
    "의안머리",
];

/// 대비표: 칸 여백, 머리 행 높이, 표 안 한 줄 높이(14pt × 180%), 표 바깥 여백. 원본 `COM_TBL_01`.
pub(crate) const CELL_MARGIN: u32 = 566;
pub(crate) const HEAD_ROW: u32 = 2415;
pub(crate) const TABLE_LINE: u32 = 2520;
pub(crate) const TABLE_OUT: u32 = 283;
/// 표 안 여백(0.5mm).
const TABLE_IN: u32 = 141;
/// 제목ㆍ부칙 제목 글자 높이(16pt, 14pt).
const TITLE_HEIGHT: u32 = 1600;
const SUBTITLE_HEIGHT: u32 = 1400;
/// 한글이 저장하는 줄 기록의 기준선(글자 높이의 85%)과 표시(첫 줄 / 이어지는 줄).
const BASELINE: u32 = 1190;
const LINE_FIRST: u32 = 393216;
const LINE_NEXT: u32 = 1441792;

/// 채우는 동안 더한 항목 번호를 기억한다.
pub(crate) struct Shapes {
    pub(crate) header: Header,
    pub(crate) notices: Vec<String>,
    styles: HashMap<String, header::StyleRef>,
    looks: HashMap<(u32, Look), u32>,
    centered: HashMap<u32, u32>,
    borders: HashMap<&'static str, u32>,
    pub(crate) added_styles: Vec<String>,
    pub(crate) body_font: Option<String>,
}

impl Shapes {
    pub(crate) fn new(header_xml: String) -> Self {
        Self {
            header: Header::new(header_xml),
            notices: Vec::new(),
            styles: HashMap::new(),
            looks: HashMap::new(),
            centered: HashMap::new(),
            borders: HashMap::new(),
            added_styles: Vec::new(),
            body_font: None,
        }
    }

    pub(crate) fn style(&mut self, name: &str, fallback: &header::StyleRef) -> header::StyleRef {
        if let Some(s) = self.styles.get(name) {
            return s.clone();
        }
        let s = match self.header.style(name) {
            Some(s) => s,
            None => self.create_style(name, fallback),
        };
        self.styles.insert(name.to_string(), s.clone());
        s
    }

    /// 서식에 없는 스타일: 원본 숫자로 문단·글자 모양을 만들어 목록 끝에 더한다(4.4절).
    fn create_style(&mut self, name: &str, fallback: &header::StyleRef) -> header::StyleRef {
        let (intent, line, center) = style_shape(name);
        let para_base = self
            .header
            .item("paraPr", fallback.para)
            .unwrap_or_default();
        let shaped = paras::wrapping(
            &paras::shaped(&para_base, intent, line, center),
            center && name.ends_with("_표"),
        );
        let para = self.header.append("paraProperties", "paraPr", &shaped);
        let fonts = self.header.ensure_font(OFFICIAL_FONT);
        let char_base = self
            .header
            .item("charPr", fallback.chars)
            .unwrap_or_default();
        let chars = self.header.append(
            "charProperties",
            "charPr",
            &chars::plain(&char_base, BODY_HEIGHT, &fonts),
        );
        let style_xml = format!(
            r#"<hh:style id="0" type="PARA" name="{}" engName="" paraPrIDRef="{para}" charPrIDRef="{chars}" nextStyleIDRef="0" langID="1042" lockForm="0"/>"#,
            escape(name)
        );
        let id = self.header.append("styles", "style", &style_xml);
        // nextStyleIDRef는 자기 자신
        self.header.xml = self.header.xml.replacen(
            &format!(r#"id="{id}" type="PARA" name="{}" engName="" paraPrIDRef="{para}" charPrIDRef="{chars}" nextStyleIDRef="0""#, escape(name)),
            &format!(r#"id="{id}" type="PARA" name="{}" engName="" paraPrIDRef="{para}" charPrIDRef="{chars}" nextStyleIDRef="{id}""#, escape(name)),
            1,
        );
        self.added_styles.push(name.to_string());
        header::StyleRef { id, para, chars }
    }

    pub(crate) fn look(&mut self, base_char: u32, look: Look) -> u32 {
        if look == Look::Normal || (look == Look::Body && self.body_font.is_none()) {
            return base_char;
        }
        if let Some(&id) = self.looks.get(&(base_char, look)) {
            return id;
        }
        let base = self.header.item("charPr", base_char).unwrap_or_default();
        let xml = match look {
            Look::Underline => chars::underline(&base),
            Look::Title => chars::bold(&base, TITLE_HEIGHT),
            Look::SubTitle => chars::bold(&base, SUBTITLE_HEIGHT),
            Look::Body => {
                let face = self.body_font.clone().unwrap_or_default();
                let fonts = self.header.ensure_font(&face);
                let height = section::attr_of(&base, "height")
                    .and_then(|h| h.parse().ok())
                    .unwrap_or(BODY_HEIGHT);
                chars::plain(&base, height, &fonts)
            }
            Look::Normal => unreachable!(),
        };
        let id = self.header.append("charProperties", "charPr", &xml);
        self.looks.insert((base_char, look), id);
        id
    }

    fn centered(&mut self, para: u32) -> u32 {
        if let Some(&id) = self.centered.get(&para) {
            return id;
        }
        let base = self.header.item("paraPr", para).unwrap_or_default();
        let x = regex::Regex::new(r#"<hh:align horizontal="\w+""#)
            .unwrap()
            .replace_all(&base, "<hh:align horizontal=\"CENTER\"")
            .into_owned();
        let id = self.header.append("paraProperties", "paraPr", &x);
        self.centered.insert(para, id);
        id
    }

    /// 실선 테두리. `sides`는 선을 그을 변(l·r·t·b).
    fn border(&mut self, sides: &'static str) -> u32 {
        if let Some(&b) = self.borders.get(sides) {
            return b;
        }
        let base = self
            .header
            .item("borderFill", 1)
            .or_else(|| self.header.item("borderFill", 0))
            .unwrap_or_default();
        let id = self.header.append(
            "borderFills",
            "borderFill",
            &header::solid_border(&base, sides),
        );
        self.borders.insert(sides, id);
        id
    }

    /// 문단 하나의 XML.
    pub(crate) fn para_xml(&mut self, p: &Para, here: &header::StyleRef) -> String {
        let s = match &p.style {
            Some(name) => self.style(name, here),
            None => here.clone(),
        };
        let para = if p.center {
            self.centered(s.para)
        } else {
            s.para
        };
        // 글자 모양이 같은 이웃 조각은 한 run으로(한글 저장 꼴). 나뉘어 있으면 HOP가 run 경계에서 줄을 다시 나눈다.
        let mut merged: Vec<(u32, String)> = Vec::new();
        for r in &p.runs {
            let c = self.look(s.chars, r.look);
            match merged.last_mut() {
                Some((last, text)) if *last == c => text.push_str(&r.text),
                _ => merged.push((c, r.text.clone())),
            }
        }
        let mut runs = String::new();
        for (c, text) in merged.iter().filter(|(_, t)| !t.is_empty()) {
            runs.push_str(&format!(
                r#"<hp:run charPrIDRef="{c}"><hp:t>{}</hp:t></hp:run>"#,
                escape(text)
            ));
        }
        if runs.is_empty() {
            runs = format!(r#"<hp:run charPrIDRef="{}"/>"#, s.chars);
        }
        let pb = u8::from(p.page_break);
        format!(
            r#"<hp:p id="0" paraPrIDRef="{para}" styleIDRef="{}" pageBreak="{pb}" columnBreak="0" merged="0">{runs}</hp:p>"#,
            s.id
        )
    }

    /// 칸 문단: 한글이 저장하는 꼴의 줄 기록을 붙인다(줄 시작은 `layout` 어림, 한글 저장 견본 17칸과 같음).
    /// 기록이 없으면 HOP 같은 보기 프로그램이 줄표 덩어리를 통째로 다음 줄로 넘겨 바뀐 글자 자리가 어긋난다.
    fn cell_para_xml(&mut self, p: &Para, here: &header::StyleRef, text_width: u32) -> String {
        let xml = self.para_xml(p, here);
        let text = p.text();
        let utf16: Vec<usize> = text
            .chars()
            .scan(0, |n, c| {
                let at = *n;
                *n += c.len_utf16();
                Some(at)
            })
            .collect();
        let segs: String = layout::starts(&text, f64::from(text_width))
            .iter()
            .enumerate()
            .map(|(k, &i)| {
                let pos = utf16.get(i).copied().unwrap_or(0);
                let vert = k as u32 * TABLE_LINE;
                let flags = if k == 0 { LINE_FIRST } else { LINE_NEXT };
                format!(r#"<hp:lineseg textpos="{pos}" vertpos="{vert}" vertsize="{BODY_HEIGHT}" textheight="{BODY_HEIGHT}" baseline="{BASELINE}" spacing="{}" horzpos="0" horzsize="{text_width}" flags="{flags}"/>"#, TABLE_LINE - BODY_HEIGHT)
            })
            .collect();
        let end = xml.len() - "</hp:p>".len();
        format!(
            "{}<hp:linesegarray>{segs}</hp:linesegarray></hp:p>",
            &xml[..end]
        )
    }

    /// 원본 `COM_TBL_01` 모양: 머리 행 네 변 선, 내용 행 좌·우 선(행 사이 가로줄 없음), 마지막 행만 아래 선.
    /// 원본의 얇은 띠 행(283·383)은 넣지 않았다. 칸 높이는 최소값이라 줄 수 어림보다 작게 적는다.
    pub(crate) fn table_xml(
        &mut self,
        head: &[String; 2],
        rows: &[[Vec<Para>; 2]],
        here: &header::StyleRef,
        width: u32,
        tid: u32,
    ) -> String {
        let outer = self.border("lrtb");
        // 원본 칸 너비 22393 / 22396(합 44789 = 본문 폭 − 567). 오른쪽 칸 글 폭이 21264보다 좁으면 HOP가
        // 저장 줄 기록을 「안 들어간다」며 버린다(사람 대비표 실측 21260 / 21264).
        let total = width.saturating_sub(2 * TABLE_OUT + 1);
        let cols = [total / 2 - 1, total - (total / 2 - 1)];
        let cell_height = |paras: &[Para], c: usize| {
            let text_width = f64::from(cols[c] - 2 * CELL_MARGIN);
            let lines: usize = paras
                .iter()
                .map(|p| layout::lines(&p.text(), text_width))
                .sum::<usize>()
                .max(1);
            // 마지막 줄 아래 줄 간격(180% − 100%)은 빼고 적는다
            2 * CELL_MARGIN + lines as u32 * TABLE_LINE - (TABLE_LINE - BODY_HEIGHT)
        };
        let center = |t: &str| vec![Para::head_cell(vec![Run::plain(t)])];
        let all: Vec<[Vec<Para>; 2]> = std::iter::once([center(&head[0]), center(&head[1])])
            .chain(rows.iter().cloned())
            .collect();
        let mut trs = String::new();
        let mut height = 0;
        for (r, row) in all.iter().enumerate() {
            let (border, h, margin) = match r {
                0 => (outer, HEAD_ROW, None),
                _ if r == all.len() - 1 => (self.border("lrb"), 0, Some(CELL_MARGIN)),
                _ => (self.border("lr"), 0, Some(CELL_MARGIN)),
            };
            let h = if r == 0 {
                h
            } else {
                row.iter()
                    .enumerate()
                    .map(|(c, p)| cell_height(p, c))
                    .max()
                    .unwrap_or(0)
            };
            height += h;
            trs.push_str("<hp:tr>");
            for (c, paras) in row.iter().enumerate() {
                let m = margin.unwrap_or(TABLE_IN);
                let half = cols[c];
                let tw = half - 2 * m;
                let body: String = if paras.is_empty() {
                    self.cell_para_xml(&Para::empty_cell(), here, tw)
                } else {
                    paras
                        .iter()
                        .map(|p| self.cell_para_xml(p, here, tw))
                        .collect()
                };
                trs.push_str(&tc_xml(
                    &body,
                    &Tc {
                        head: r == 0,
                        has_margin: margin.is_some(),
                        valign: "TOP",
                        border,
                        col: c,
                        row: r,
                        width: half,
                        height: h,
                        margin: m,
                    },
                ));
            }
            trs.push_str("</hp:tr>");
        }
        tbl_xml(
            here,
            &trs,
            &Tbl {
                id: tid,
                repeat_head: true,
                rows: all.len(),
                cols: 2,
                border: outer,
                width: total,
                height,
            },
        )
    }
}

impl Shapes {
    /// 네 변 실선 표. 머리 행 글은 가운데, 아래 행은 비워 둔다.
    pub(crate) fn form_xml(
        &mut self,
        head: &[String],
        ratios: &[u32],
        height: u32,
        here: &header::StyleRef,
        width: u32,
        tid: u32,
    ) -> String {
        let head_row: Vec<Vec<Para>> = head
            .iter()
            .map(|t| vec![Para::head_cell(vec![Run::plain(t)])])
            .collect();
        let empty_row = vec![Vec::new(); ratios.len()];
        self.grid_xml(
            &[(HEAD_ROW, head_row, true), (height, empty_row, false)],
            ratios,
            here,
            width,
            tid,
        )
    }

    /// 한 행 상자 표(의안 머리의 「의안번호」 칸 등). 칸 글은 가운데 세로 맞춤, 높이는 글 줄 수로.
    pub(crate) fn box_xml(
        &mut self,
        cells: &[Vec<Para>],
        ratios: &[u32],
        here: &header::StyleRef,
        width: u32,
        tid: u32,
    ) -> String {
        let cols = Self::columns(ratios, width);
        let m = TABLE_IN;
        let height = cells
            .iter()
            .zip(&cols)
            .map(|(paras, &w)| {
                let lines: usize = paras
                    .iter()
                    .map(|p| layout::lines(&p.text(), f64::from(w - 2 * m)))
                    .sum::<usize>()
                    .max(1);
                2 * m + lines as u32 * TABLE_LINE
            })
            .max()
            .unwrap_or(HEAD_ROW);
        self.grid_xml(&[(height, cells.to_vec(), false)], ratios, here, width, tid)
    }

    fn columns(ratios: &[u32], width: u32) -> Vec<u32> {
        let total = width.saturating_sub(2 * TABLE_OUT + 1);
        let sum: u32 = ratios.iter().sum::<u32>().max(1);
        let mut cols: Vec<u32> = ratios.iter().map(|r| total * r / sum).collect();
        let rest = total - cols.iter().sum::<u32>();
        if let Some(last) = cols.last_mut() {
            *last += rest;
        }
        cols
    }

    /// 네 변 실선 표. 행마다 (높이, 칸 글들, 머리 행인가). 빈 칸은 빈 문단 하나.
    fn grid_xml(
        &mut self,
        rows: &[(u32, Vec<Vec<Para>>, bool)],
        ratios: &[u32],
        here: &header::StyleRef,
        width: u32,
        tid: u32,
    ) -> String {
        let border = self.border("lrtb");
        let total = width.saturating_sub(2 * TABLE_OUT + 1);
        let cols = Self::columns(ratios, width);
        let m = TABLE_IN;
        let mut trs = String::new();
        for (r, (h, cells, is_head)) in rows.iter().enumerate() {
            trs.push_str("<hp:tr>");
            for (c, &w) in cols.iter().enumerate() {
                let paras = cells
                    .get(c)
                    .filter(|p| !p.is_empty())
                    .cloned()
                    .unwrap_or_else(|| vec![Para::empty_cell()]);
                let body: String = paras
                    .iter()
                    .map(|p| self.cell_para_xml(p, here, w - 2 * m))
                    .collect();
                let valign = if *is_head || rows.len() == 1 {
                    "CENTER"
                } else {
                    "TOP"
                };
                trs.push_str(&tc_xml(
                    &body,
                    &Tc {
                        head: *is_head,
                        has_margin: false,
                        valign,
                        border,
                        col: c,
                        row: r,
                        width: w,
                        height: *h,
                        margin: m,
                    },
                ));
            }
            trs.push_str("</hp:tr>");
        }
        let height: u32 = rows.iter().map(|r| r.0).sum();
        tbl_xml(
            here,
            &trs,
            &Tbl {
                id: tid,
                repeat_head: rows.first().is_some_and(|r| r.2),
                rows: rows.len(),
                cols: cols.len(),
                border,
                width: total,
                height,
            },
        )
    }
}

/// 표 칸 하나의 모양.
struct Tc<'a> {
    head: bool,
    has_margin: bool,
    valign: &'a str,
    border: u32,
    col: usize,
    row: usize,
    width: u32,
    height: u32,
    margin: u32,
}

fn tc_xml(body: &str, t: &Tc) -> String {
    let Tc {
        head,
        has_margin,
        valign,
        border,
        col,
        row,
        width,
        height,
        margin: m,
    } = *t;
    format!(
        r#"<hp:tc name="" header="{}" hasMargin="{}" protect="0" editable="0" dirty="0" borderFillIDRef="{border}"><hp:subList id="" textDirection="HORIZONTAL" lineWrap="BREAK" vertAlign="{valign}" linkListIDRef="0" linkListNextIDRef="0" textWidth="0" textHeight="0" hasTextRef="0" hasNumRef="0">{body}</hp:subList><hp:cellAddr colAddr="{col}" rowAddr="{row}"/><hp:cellSpan colSpan="1" rowSpan="1"/><hp:cellSz width="{width}" height="{height}"/><hp:cellMargin left="{m}" right="{m}" top="{m}" bottom="{m}"/></hp:tc>"#,
        u8::from(head),
        u8::from(has_margin),
    )
}

/// 표 전체의 모양.
struct Tbl {
    id: u32,
    repeat_head: bool,
    rows: usize,
    cols: usize,
    border: u32,
    width: u32,
    height: u32,
}

/// 표를 담은 문단. 칸 행들(`trs`)은 이미 만든 것.
fn tbl_xml(here: &header::StyleRef, trs: &str, t: &Tbl) -> String {
    let Tbl {
        id,
        repeat_head,
        rows,
        cols,
        border,
        width,
        height,
    } = *t;
    format!(
        r#"<hp:p id="0" paraPrIDRef="{}" styleIDRef="{}" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="{}"><hp:tbl id="{id}" zOrder="0" numberingType="TABLE" textWrap="TOP_AND_BOTTOM" textFlow="BOTH_SIDES" lock="0" dropcapstyle="None" pageBreak="CELL" repeatHeader="{}" rowCnt="{rows}" colCnt="{cols}" cellSpacing="0" borderFillIDRef="{border}" noAdjust="0"><hp:sz width="{width}" widthRelTo="ABSOLUTE" height="{height}" heightRelTo="ABSOLUTE" protect="0"/><hp:pos treatAsChar="0" affectLSpacing="0" flowWithText="1" allowOverlap="0" holdAnchorAndSO="0" vertRelTo="PARA" horzRelTo="PARA" vertAlign="TOP" horzAlign="LEFT" vertOffset="0" horzOffset="0"/><hp:outMargin left="{TABLE_OUT}" right="{TABLE_OUT}" top="{TABLE_OUT}" bottom="{TABLE_OUT}"/><hp:inMargin left="{TABLE_IN}" right="{TABLE_IN}" top="{TABLE_IN}" bottom="{TABLE_IN}"/>{trs}</hp:tbl><hp:t/></hp:run></hp:p>"#,
        here.para,
        here.id,
        here.chars,
        u8::from(repeat_head),
    )
}
