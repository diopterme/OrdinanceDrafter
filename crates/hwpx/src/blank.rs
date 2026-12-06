//! 공식 서식의 바탕: 스타일이 바탕글 하나뿐인 빈 문서. 부품 꼴은 한글이 저장한 빈 문서와 같고,
//! 글꼴·용지·여백은 원본 양식 숫자(`docs/hwpx-writing-guide.md` 7절)다. 법령 스타일은 `law::official_template`가 더한다.

use crate::package::Entry;

const NS: &str = r#"xmlns:ha="http://www.hancom.co.kr/hwpml/2011/app" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" xmlns:hp10="http://www.hancom.co.kr/hwpml/2016/paragraph" xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core" xmlns:hh="http://www.hancom.co.kr/hwpml/2011/head" xmlns:hhs="http://www.hancom.co.kr/hwpml/2011/history" xmlns:hm="http://www.hancom.co.kr/hwpml/2011/master-page" xmlns:hpf="http://www.hancom.co.kr/schema/2011/hpf" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf/" xmlns:ooxmlchart="http://www.hancom.co.kr/hwpml/2016/ooxmlchart" xmlns:epub="http://www.idpf.org/2007/ops" xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0""#;
const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes" ?>"#;

/// A4 용지 크기와 여백(HWPUNIT): 좌·우 25mm, 위·아래 16mm, 머리말·꼬리말 12.7mm.
pub const PAGE: (u32, u32) = (59528, 84188);
pub const MARGIN_SIDE: u32 = 7086;
pub const MARGIN_TOP: u32 = 4535;
pub const MARGIN_HEAD: u32 = 3600;

const LANGS: [&str; 7] = [
    "HANGUL", "LATIN", "HANJA", "JAPANESE", "OTHER", "SYMBOL", "USER",
];

fn header() -> String {
    let fontfaces: String = LANGS
        .iter()
        .map(|l| format!(r#"<hh:fontface lang="{l}" fontCnt="1"><hh:font id="0" face="한양신명조" type="HFT" isEmbedded="0"><hh:typeInfo familyType="FCAT_MYUNGJO" weight="0" proportion="0" contrast="0" strokeVariation="0" armStyle="0" letterform="0" midline="0" xHeight="0"/></hh:font></hh:fontface>"#))
        .collect();
    let none = |id: u32, fill: &str| {
        format!(
            r##"<hh:borderFill id="{id}" threeD="0" shadow="0" centerLine="NONE" breakCellSeparateLine="0"><hh:slash type="NONE" Crooked="0" isCounter="0"/><hh:backSlash type="NONE" Crooked="0" isCounter="0"/><hh:leftBorder type="NONE" width="0.1 mm" color="#000000"/><hh:rightBorder type="NONE" width="0.1 mm" color="#000000"/><hh:topBorder type="NONE" width="0.1 mm" color="#000000"/><hh:bottomBorder type="NONE" width="0.1 mm" color="#000000"/><hh:diagonal type="SOLID" width="0.1 mm" color="#000000"/>{fill}</hh:borderFill>"##
        )
    };
    let all = |v: u32| {
        LANGS
            .iter()
            .map(|l| format!(r#" {}="{v}""#, l.to_ascii_lowercase()))
            .collect::<String>()
    };
    // 바탕글: 한양신명조 10pt, 왼쪽, 230% (원본 양식). 여백은 한글 저장 꼴처럼 새 판(case)·옛 판(default ×2) 두 칸에 쓴다:
    // 한 칸만 쓰면 HOP가 옛 판 값을 그대로 읽어 내어쓰기를 두 배로 잡는다.
    let char0 = format!(
        r##"<hh:charPr id="0" height="1000" textColor="#000000" shadeColor="none" useFontSpace="0" useKerning="0" symMark="NONE" borderFillIDRef="2"><hh:fontRef{}/><hh:ratio{}/><hh:spacing{}/><hh:relSz{}/><hh:offset{}/><hh:underline type="NONE" shape="SOLID" color="#000000"/><hh:strikeout shape="NONE" color="#000000"/><hh:outline type="NONE"/><hh:shadow type="NONE" color="#C0C0C0" offsetX="10" offsetY="10"/></hh:charPr>"##,
        all(0),
        all(100),
        all(0),
        all(100),
        all(0)
    );
    let para0 = r#"<hh:paraPr id="0" tabPrIDRef="0" condense="0" fontLineHeight="0" snapToGrid="1" suppressLineNumbers="0" checked="0"><hh:align horizontal="LEFT" vertical="BASELINE"/><hh:heading type="NONE" idRef="0" level="0"/><hh:breakSetting breakLatinWord="KEEP_WORD" breakNonLatinWord="KEEP_WORD" widowOrphan="0" keepWithNext="0" keepLines="0" pageBreakBefore="0" lineWrap="BREAK"/><hh:autoSpacing eAsianEng="0" eAsianNum="0"/><hp:switch><hp:case hp:required-namespace="http://www.hancom.co.kr/hwpml/2016/HwpUnitChar"><hh:margin><hc:intent value="0" unit="HWPUNIT"/><hc:left value="0" unit="HWPUNIT"/><hc:right value="0" unit="HWPUNIT"/><hc:prev value="0" unit="HWPUNIT"/><hc:next value="0" unit="HWPUNIT"/></hh:margin><hh:lineSpacing type="PERCENT" value="230" unit="HWPUNIT"/></hp:case><hp:default><hh:margin><hc:intent value="0" unit="HWPUNIT"/><hc:left value="0" unit="HWPUNIT"/><hc:right value="0" unit="HWPUNIT"/><hc:prev value="0" unit="HWPUNIT"/><hc:next value="0" unit="HWPUNIT"/></hh:margin><hh:lineSpacing type="PERCENT" value="230" unit="HWPUNIT"/></hp:default></hp:switch><hh:border borderFillIDRef="2" offsetLeft="0" offsetRight="0" offsetTop="0" offsetBottom="0" connect="0" ignoreMargin="0"/></hh:paraPr>"#;
    // 한글 기본 개요 번호(구역 설정 outlineShapeIDRef="1"이 가리킨다)
    let heads: String = [("DIGIT", "^1."), ("HANGUL_SYLLABLE", "^2."), ("DIGIT", "^3)"), ("HANGUL_SYLLABLE", "^4)"), ("DIGIT", "(^5)"), ("HANGUL_SYLLABLE", "(^6)"), ("CIRCLED_DIGIT", "^7")]
        .iter()
        .enumerate()
        .map(|(i, (f, t))| format!(r#"<hh:paraHead start="1" level="{}" align="LEFT" useInstWidth="0" autoIndent="1" widthAdjust="0" textOffsetType="PERCENT" textOffset="50" numFormat="{f}" charPrIDRef="4294967295" checkable="{}">{t}</hh:paraHead>"#, i + 1, u8::from(i == 6)))
        .chain((8..=10).map(|l| format!(r#"<hh:paraHead start="1" level="{l}" align="LEFT" useInstWidth="0" autoIndent="0" widthAdjust="0" textOffsetType="PERCENT" textOffset="0" numFormat="DIGIT" charPrIDRef="0" checkable="0"/>"#)))
        .collect();
    format!(
        r#"{XML}<hh:head {NS} version="1.2" secCnt="1"><hh:beginNum page="1" footnote="1" endnote="1" pic="1" tbl="1" equation="1"/><hh:refList><hh:fontfaces itemCnt="7">{fontfaces}</hh:fontfaces><hh:borderFills itemCnt="2">{}{}</hh:borderFills><hh:charProperties itemCnt="1">{char0}</hh:charProperties><hh:tabProperties itemCnt="1"><hh:tabPr id="0" autoTabLeft="0" autoTabRight="0"/></hh:tabProperties><hh:numberings itemCnt="1"><hh:numbering id="1" start="0">{heads}</hh:numbering></hh:numberings><hh:paraProperties itemCnt="1">{para0}</hh:paraProperties><hh:styles itemCnt="1"><hh:style id="0" type="PARA" name="바탕글" engName="Normal" paraPrIDRef="0" charPrIDRef="0" nextStyleIDRef="0" langID="1042" lockForm="0"/></hh:styles></hh:refList><hh:compatibleDocument targetProgram="HWP201X"><hh:layoutCompatibility/></hh:compatibleDocument><hh:docOption><hh:linkinfo path="" pageInherit="1" footnoteInherit="0"/></hh:docOption><hh:trackchageConfig flags="56"/></hh:head>"#,
        none(1, ""),
        none(
            2,
            r##"<hc:fillBrush><hc:winBrush faceColor="none" hatchColor="#000000" alpha="0"/></hc:fillBrush>"##
        ),
    )
}

/// 구역 설정 문단(글 없음). 본문 문단은 `law::official_template`가 뒤에 붙인다.
pub fn section_head() -> String {
    let (w, h) = PAGE;
    let note = |place: &str| {
        format!(
            r##"<hp:autoNumFormat type="DIGIT" userChar="" prefixChar="" suffixChar=")" supscript="0"/><hp:noteLine length="-1" type="SOLID" width="0.1 mm" color="#000000"/><hp:noteSpacing betweenNotes="850" belowLine="567" aboveLine="567"/><hp:numbering type="CONTINUOUS" newNum="1"/><hp:placement place="{place}" beneathText="0"/>"##
        )
    };
    let border: String = ["BOTH", "EVEN", "ODD"]
        .iter()
        .map(|t| format!(r#"<hp:pageBorderFill type="{t}" borderFillIDRef="1" textBorder="PAPER" headerInside="0" footerInside="0" fillArea="PAPER"><hp:offset left="1417" right="1417" top="1417" bottom="1417"/></hp:pageBorderFill>"#))
        .collect();
    format!(
        r#"<hp:p id="0" paraPrIDRef="0" styleIDRef="0" pageBreak="0" columnBreak="0" merged="0"><hp:run charPrIDRef="0"><hp:secPr id="" textDirection="HORIZONTAL" spaceColumns="1134" tabStop="8000" outlineShapeIDRef="1" memoShapeIDRef="0" textVerticalWidthHead="0" masterPageCnt="0"><hp:grid lineGrid="0" charGrid="0" wonggojiFormat="0"/><hp:startNum pageStartsOn="BOTH" page="0" pic="0" tbl="0" equation="0"/><hp:visibility hideFirstHeader="0" hideFirstFooter="0" hideFirstMasterPage="0" border="SHOW_ALL" fill="SHOW_ALL" hideFirstPageNum="0" hideFirstEmptyLine="0" showLineNumber="0"/><hp:lineNumberShape restartType="0" countBy="0" distance="0" startNumber="0"/><hp:pagePr landscape="WIDELY" width="{w}" height="{h}" gutterType="LEFT_ONLY"><hp:margin header="{MARGIN_HEAD}" footer="{MARGIN_HEAD}" gutter="0" left="{MARGIN_SIDE}" right="{MARGIN_SIDE}" top="{MARGIN_TOP}" bottom="{MARGIN_TOP}"/></hp:pagePr><hp:footNotePr>{}</hp:footNotePr><hp:endNotePr>{}</hp:endNotePr>{border}</hp:secPr><hp:ctrl><hp:colPr id="" type="NEWSPAPER" layout="LEFT" colCount="1" sameSz="1" sameGap="0"/></hp:ctrl></hp:run><hp:run charPrIDRef="0"><hp:t/></hp:run></hp:p>"#,
        note("EACH_COLUMN"),
        note("END_OF_DOCUMENT"),
    )
}

pub fn section(body: &str) -> String {
    format!("{XML}<hs:sec {NS}>{body}</hs:sec>")
}

/// 부품 목록. `version.xml`은 사용자 견본(한글 저장)과 같은 xmlVersion 1.4: 1.2면 보기 프로그램이 문단 여백을
/// 옛 단위로 읽어 줄 폭이 달라진다. `section0.xml`은 `section("")`로 비워 두고 부르는 쪽이 채운다.
pub fn entries() -> Vec<Entry> {
    let e = |name: &str, s: String, stored: bool| Entry {
        name: name.into(),
        data: s.into_bytes(),
        stored,
    };
    vec![
        e("mimetype", "application/hwp+zip".into(), true),
        e(
            "version.xml",
            format!(
                r#"{XML}<hv:HCFVersion xmlns:hv="http://www.hancom.co.kr/hwpml/2011/version" tagetApplication="WORDPROCESSOR" major="5" minor="1" micro="0" buildNumber="1" os="1" xmlVersion="1.4" application="Hancom Office Hangul" appVersion="11, 0, 0, 7571 WIN32LEWindows_10"/>"#
            ),
            false,
        ),
        e(
            "META-INF/container.xml",
            format!(
                r#"{XML}<ocf:container xmlns:ocf="urn:oasis:names:tc:opendocument:xmlns:container" xmlns:hpf="http://www.hancom.co.kr/schema/2011/hpf"><ocf:rootfiles><ocf:rootfile full-path="Contents/content.hpf" media-type="application/hwpml-package+xml"/></ocf:rootfiles></ocf:container>"#
            ),
            false,
        ),
        e(
            "META-INF/manifest.xml",
            format!(
                r#"{XML}<odf:manifest xmlns:odf="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"/>"#
            ),
            false,
        ),
        e(
            "Contents/content.hpf",
            format!(
                r#"{XML}<opf:package {NS} version="" unique-identifier="" id=""><opf:metadata><opf:title/><opf:language>ko</opf:language></opf:metadata><opf:manifest><opf:item id="header" href="Contents/header.xml" media-type="application/xml"/><opf:item id="section0" href="Contents/section0.xml" media-type="application/xml"/><opf:item id="settings" href="settings.xml" media-type="application/xml"/></opf:manifest><opf:spine><opf:itemref idref="header" linear="no"/><opf:itemref idref="section0" linear="yes"/></opf:spine></opf:package>"#
            ),
            false,
        ),
        e(
            "settings.xml",
            format!(
                r#"{XML}<ha:HWPApplicationSetting xmlns:ha="http://www.hancom.co.kr/hwpml/2011/app" xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0"><ha:CaretPosition listIDRef="0" paraIDRef="0" pos="0"/></ha:HWPApplicationSetting>"#
            ),
            false,
        ),
        e("Contents/header.xml", header(), false),
        e("Contents/section0.xml", section(""), false),
    ]
}
