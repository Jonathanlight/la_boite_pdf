//! Écriture Word (OOXML) : document fluide, styles Titre 1 à 3, listes,
//! tableaux à bordures, liens et images en ligne.

use super::{png, xml, zip};
use crate::error::Result;
use crate::layout::{Block, PageLayout, Span};

const EMU_PER_PT: f64 = 12_700.0;

struct Doc {
    body: String,
    /// (identifiant, type, attributs de cible déjà échappés).
    rels: Vec<(String, String, String)>,
    media: Vec<(String, Vec<u8>)>,
    next_id: usize,
}

impl Doc {
    fn rel(&mut self, kind: &str, target: String, external: bool) -> String {
        let id = format!("rId{}", self.rels.len() + 10);
        let target = if external {
            format!("{target}\" TargetMode=\"External")
        } else {
            target
        };
        self.rels.push((
            id.clone(),
            format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}"),
            target,
        ));
        id
    }
}

fn runs(doc: &mut Doc, spans: &[Span]) -> String {
    let mut out = String::new();
    for s in spans {
        // Les segments portent leurs espaces de bord.
        let text = &s.text;
        let mut props = String::new();
        if s.bold {
            props.push_str("<w:b/>");
        }
        if s.italic {
            props.push_str("<w:i/>");
        }
        if s.link.is_some() {
            props.push_str("<w:rStyle w:val=\"Hyperlink\"/>");
        }
        let run = format!(
            "<w:r><w:rPr>{props}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
            xml(text)
        );
        match &s.link {
            Some(url) => {
                let id = doc.rel("hyperlink", xml(url), true);
                out.push_str(&format!("<w:hyperlink r:id=\"{id}\">{run}</w:hyperlink>"));
            }
            None => out.push_str(&run),
        }
    }
    out
}

fn paragraph(style: Option<&str>, extra: &str, content: &str) -> String {
    let ppr = match style {
        Some(st) => format!("<w:pPr><w:pStyle w:val=\"{st}\"/>{extra}</w:pPr>"),
        None if !extra.is_empty() => format!("<w:pPr>{extra}</w:pPr>"),
        None => String::new(),
    };
    format!("<w:p>{ppr}{content}</w:p>")
}

/// Document Word à partir des pages analysées.
pub fn build(pages: &[PageLayout]) -> Result<Vec<u8>> {
    let (pw, ph) = pages
        .first()
        .map_or((595.0, 842.0), |p| (p.width, p.height));
    let margin = 56.7; // 2 cm
    let text_width = (pw - 2.0 * margin).max(100.0);
    let mut d = Doc {
        body: String::new(),
        rels: vec![],
        media: vec![],
        next_id: 1,
    };
    for p in pages {
        for (k, b) in p.blocks.iter().enumerate() {
            match b {
                Block::Heading { level, text } => {
                    let run = format!("<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>", xml(text));
                    d.body.push_str(&paragraph(
                        Some(&format!("Heading{}", (*level).clamp(1, 3))),
                        "",
                        &run,
                    ));
                }
                Block::Paragraph { spans } => {
                    let r = runs(&mut d, spans);
                    d.body.push_str(&paragraph(None, "", &r));
                }
                Block::ListItem { number, spans } => {
                    let r = runs(&mut d, spans);
                    match number {
                        // Numéro d'origine conservé tel quel (pas de renumérotation).
                        Some(n) => {
                            let r =
                                format!("<w:r><w:t xml:space=\"preserve\">{n}.\t</w:t></w:r>{r}");
                            d.body.push_str(&paragraph(Some("ListParagraph"), "<w:tabs><w:tab w:val=\"left\" w:pos=\"720\"/></w:tabs><w:ind w:left=\"720\" w:hanging=\"360\"/>", &r));
                        }
                        None => d.body.push_str(&paragraph(
                            Some("ListParagraph"),
                            "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>",
                            &r,
                        )),
                    }
                }
                Block::Table { rows } => {
                    let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                    let w = ((text_width * 20.0) / cols as f64) as i64;
                    let mut t = String::from("<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblLook w:val=\"04A0\" w:firstRow=\"1\"/></w:tblPr><w:tblGrid>");
                    for _ in 0..cols {
                        t.push_str(&format!("<w:gridCol w:w=\"{w}\"/>"));
                    }
                    t.push_str("</w:tblGrid>");
                    for (ri, row) in rows.iter().enumerate() {
                        t.push_str("<w:tr>");
                        for c in 0..cols {
                            let cell = row.get(c).map_or("", String::as_str);
                            let rpr = if ri == 0 { "<w:rPr><w:b/></w:rPr>" } else { "" };
                            t.push_str(&format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr><w:p><w:r>{rpr}<w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:tc>", xml(cell)));
                        }
                        t.push_str("</w:tr>");
                    }
                    t.push_str("</w:tbl>");
                    d.body.push_str(&t);
                    d.body.push_str("<w:p/>");
                }
                Block::Image { index } => {
                    let Some(img) = p.images.get(*index).filter(|i| i.width() > 1) else {
                        continue;
                    };
                    let Some(bytes) = png(img) else { continue };
                    let frame = p.frames.get(k).map_or([0.0, 0.0, 200.0, 150.0], |f| f.rect);
                    let (mut w, mut h) = (
                        (frame[2] - frame[0]).max(1.0),
                        (frame[3] - frame[1]).max(1.0),
                    );
                    if w > text_width {
                        h *= text_width / w;
                        w = text_width;
                    }
                    let n = d.media.len() + 1;
                    let target = format!("media/image{n}.png");
                    d.media.push((format!("word/{target}"), bytes));
                    let rid = d.rel("image", target, false);
                    let id = d.next_id;
                    d.next_id += 1;
                    let (cx, cy) = ((w * EMU_PER_PT) as i64, (h * EMU_PER_PT) as i64);
                    d.body.push_str(&format!(
                        "<w:p><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{id}\" name=\"Image {id}\"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"image{n}.png\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
                    ));
                }
            }
        }
    }
    let tw = |pt: f64| (pt * 20.0).round() as i64;
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><w:body>{}<w:sectPr><w:pgSz w:w=\"{}\" w:h=\"{}\"/><w:pgMar w:top=\"{m}\" w:right=\"{m}\" w:bottom=\"{m}\" w:left=\"{m}\" w:header=\"709\" w:footer=\"709\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>",
        d.body,
        tw(pw),
        tw(ph),
        m = tw(margin)
    );
    let mut rels = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/>");
    for (id, kind, target) in &d.rels {
        rels.push_str(&format!(
            "<Relationship Id=\"{id}\" Type=\"{kind}\" Target=\"{target}\"/>"
        ));
    }
    rels.push_str("</Relationships>");
    let mut entries = vec![
        (
            "[Content_Types].xml".to_owned(),
            CONTENT_TYPES.as_bytes().to_vec(),
        ),
        ("_rels/.rels".to_owned(), ROOT_RELS.as_bytes().to_vec()),
        ("word/document.xml".to_owned(), document.into_bytes()),
        ("word/_rels/document.xml.rels".to_owned(), rels.into_bytes()),
        ("word/styles.xml".to_owned(), STYLES.as_bytes().to_vec()),
        (
            "word/numbering.xml".to_owned(),
            NUMBERING.as_bytes().to_vec(),
        ),
    ];
    entries.extend(d.media);
    zip(&entries)
}

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/></Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:eastAsia="Arial" w:cs="Arial"/><w:sz w:val="22"/><w:szCs w:val="22"/><w:lang w:val="fr-FR"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="264" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="360" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="36"/><w:szCs w:val="36"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="80"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="28"/><w:szCs w:val="28"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="60"/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:b/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="60"/><w:ind w:left="720"/></w:pPr></w:style><w:style w:type="character" w:styleId="Hyperlink"><w:name w:val="Hyperlink"/><w:rPr><w:color w:val="0563C1"/><w:u w:val="single"/></w:rPr></w:style><w:style w:type="table" w:styleId="TableGrid"><w:name w:val="Table Grid"/><w:tblPr><w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="808080"/><w:left w:val="single" w:sz="4" w:space="0" w:color="808080"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="808080"/><w:right w:val="single" w:sz="4" w:space="0" w:color="808080"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="808080"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="808080"/></w:tblBorders><w:tblCellMar><w:left w:w="108" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style></w:styles>"#;

const NUMBERING: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="singleLevel"/><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#;
