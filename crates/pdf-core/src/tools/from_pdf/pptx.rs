//! Écriture PowerPoint (OOXML) : une diapositive par page, chaque bloc de
//! texte en zone de texte éditable à son emplacement, images placées.
//! Une page sans texte extractible devient une image de fond.

use super::{png, xml, zip};
use crate::error::Result;
use crate::layout::{Block, PageLayout, Span};
use crate::raster;
use crate::tool::InputFile;

const EMU_PER_PT: f64 = 12_700.0;

/// Rendu des pages sans texte (image de fond), `None` ailleurs.
pub fn backgrounds(input: &InputFile, pages: &[PageLayout]) -> Result<Vec<Option<Vec<u8>>>> {
    pages
        .iter()
        .map(|p| {
            let has_text = p.blocks.iter().any(|b| !matches!(b, Block::Image { .. }));
            if has_text {
                return Ok(None);
            }
            let width = u16::try_from((p.width * 150.0 / 72.0).round() as u64).unwrap_or(u16::MAX);
            raster::render_png(input, p.number - 1, width).map(Some)
        })
        .collect()
}

fn text_runs(spans: &[Span], size: f64, bold_all: bool) -> String {
    let sz = (size.clamp(4.0, 200.0) * 100.0).round() as i64;
    let mut out = String::new();
    for s in spans {
        // Les segments portent leurs espaces de bord.
        let text = &s.text;
        out.push_str(&format!(
            "<a:r><a:rPr lang=\"fr-FR\" sz=\"{sz}\"{}{} dirty=\"0\"/><a:t>{}</a:t></a:r>",
            if s.bold || bold_all { " b=\"1\"" } else { "" },
            if s.italic { " i=\"1\"" } else { "" },
            xml(text)
        ));
    }
    out
}

fn shape(id: usize, rect: [i64; 4], paragraphs: &str) -> String {
    let [x, y, cx, cy] = rect;
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Texte {id}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap=\"square\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" rtlCol=\"0\"><a:noAutofit/></a:bodyPr><a:lstStyle/>{paragraphs}</p:txBody></p:sp>"
    )
}

fn picture(id: usize, rid: &str, rect: [i64; 4]) -> String {
    let [x, y, cx, cy] = rect;
    format!(
        "<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"Image {id}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>"
    )
}

/// Présentation à partir des pages analysées.
pub fn build(pages: &[PageLayout], backgrounds: &[Option<Vec<u8>>]) -> Result<Vec<u8>> {
    // Taille unique des diapositives : celle de la première page (bornes
    // de PowerPoint : 1 à 56 pouces).
    let (sw, sh) = pages
        .first()
        .map_or((960.0, 540.0), |p| (p.width, p.height));
    let clamp = |v: f64| (v * EMU_PER_PT).round().clamp(914_400.0, 51_206_400.0) as i64;
    let (slide_cx, slide_cy) = (clamp(sw), clamp(sh));
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut media = 0usize;
    for (n, p) in pages.iter().enumerate() {
        // Mise à l'échelle des pages d'une autre taille que la première.
        let scale = (slide_cx as f64 / (p.width * EMU_PER_PT))
            .min(slide_cy as f64 / (p.height * EMU_PER_PT));
        let emu = |r: [f64; 4]| -> [i64; 4] {
            let k = EMU_PER_PT * scale;
            [
                (r[0] * k) as i64,
                (r[1] * k) as i64,
                ((r[2] - r[0]).max(1.0) * k) as i64,
                ((r[3] - r[1]).max(1.0) * k) as i64,
            ]
        };
        let mut tree = String::new();
        let mut rels = String::from("<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>");
        let mut id = 2;
        let mut add_image = |bytes: Vec<u8>,
                             rect: [i64; 4],
                             tree: &mut String,
                             rels: &mut String,
                             id: &mut usize| {
            media += 1;
            let name = format!("image{media}.png");
            let rid = format!("rId{}", *id + 100);
            rels.push_str(&format!("<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{name}\"/>"));
            entries.push((format!("ppt/media/{name}"), bytes));
            tree.push_str(&picture(*id, &rid, rect));
            *id += 1;
        };
        if let Some(Some(bg)) = backgrounds.get(n) {
            add_image(
                bg.clone(),
                emu([0.0, 0.0, p.width, p.height]),
                &mut tree,
                &mut rels,
                &mut id,
            );
        }
        for (k, b) in p.blocks.iter().enumerate() {
            let Some(frame) = p.frames.get(k) else {
                continue;
            };
            // Un peu de marge à droite : le rendu des polices diffère.
            let mut r = frame.rect;
            r[2] += (r[2] - r[0]) * 0.04 + 2.0;
            r[3] += 2.0;
            let size = if frame.size > 0.0 { frame.size } else { 11.0 } * scale;
            let paragraphs = match b {
                Block::Heading { text, .. } => format!(
                    "<a:p>{}</a:p>",
                    text_runs(
                        &[Span {
                            text: text.clone(),
                            bold: false,
                            italic: false,
                            link: None
                        }],
                        size,
                        true
                    )
                ),
                Block::Paragraph { spans } => {
                    format!("<a:p>{}</a:p>", text_runs(spans, size, false))
                }
                Block::ListItem { number, spans } => {
                    let marker = number.map_or("•  ".to_owned(), |n| format!("{n}. "));
                    let mut all = vec![Span {
                        text: marker,
                        bold: false,
                        italic: false,
                        link: None,
                    }];
                    all.extend(spans.iter().cloned());
                    format!("<a:p>{}</a:p>", text_runs(&all, size, false))
                }
                Block::Table { rows } => rows
                    .iter()
                    .enumerate()
                    .map(|(i, row)| {
                        format!(
                            "<a:p>{}</a:p>",
                            text_runs(
                                &[Span {
                                    text: row.join("\t"),
                                    bold: i == 0,
                                    italic: false,
                                    link: None
                                }],
                                size.max(8.0),
                                false
                            )
                        )
                    })
                    .collect(),
                Block::Image { index } => {
                    if let Some(bytes) =
                        p.images.get(*index).filter(|i| i.width() > 1).and_then(png)
                    {
                        add_image(bytes, emu(frame.rect), &mut tree, &mut rels, &mut id);
                    }
                    continue;
                }
            };
            tree.push_str(&shape(id, emu(r), &paragraphs));
            id += 1;
        }
        let slide = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>{tree}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"
        );
        entries.push((format!("ppt/slides/slide{}.xml", n + 1), slide.into_bytes()));
        entries.push((format!("ppt/slides/_rels/slide{}.xml.rels", n + 1), format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>").into_bytes()));
    }
    let mut types = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/><Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/><Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/><Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>");
    let mut ids = String::new();
    let mut prels = String::from("<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/>");
    for i in 1..=pages.len() {
        types.push_str(&format!("<Override PartName=\"/ppt/slides/slide{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"));
        ids.push_str(&format!(
            "<p:sldId id=\"{}\" r:id=\"rId{}\"/>",
            255 + i,
            i + 10
        ));
        prels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{i}.xml\"/>", i + 10));
    }
    types.push_str("</Types>");
    let presentation = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" saveSubsetFonts=\"1\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx=\"{slide_cx}\" cy=\"{slide_cy}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>"
    );
    let rel_doc = |body: &str| {
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{body}</Relationships>").into_bytes()
    };
    let mut all = vec![
        ("[Content_Types].xml".to_owned(), types.into_bytes()),
        ("_rels/.rels".to_owned(), rel_doc("<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/>")),
        ("ppt/presentation.xml".to_owned(), presentation.into_bytes()),
        ("ppt/_rels/presentation.xml.rels".to_owned(), rel_doc(&prels)),
        ("ppt/slideMasters/slideMaster1.xml".to_owned(), MASTER.as_bytes().to_vec()),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels".to_owned(), rel_doc("<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"../theme/theme1.xml\"/>")),
        ("ppt/slideLayouts/slideLayout1.xml".to_owned(), LAYOUT.as_bytes().to_vec()),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels".to_owned(), rel_doc("<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"../slideMasters/slideMaster1.xml\"/>")),
        ("ppt/theme/theme1.xml".to_owned(), THEME.as_bytes().to_vec()),
    ];
    all.extend(entries);
    zip(&all)
}

const MASTER: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr><a:defRPr sz="3200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle><a:lvl1pPr><a:defRPr sz="1800"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:bodyStyle><p:otherStyle><a:lvl1pPr><a:defRPr sz="1800"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:otherStyle></p:txStyles></p:sldMaster>"#;

const LAYOUT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1"><p:cSld name="Vide"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#;

const THEME: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="La Boite PDF"><a:themeElements><a:clrScheme name="La Boite PDF"><a:dk1><a:srgbClr val="17181C"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="2A2C33"/></a:dk2><a:lt2><a:srgbClr val="F3F4F7"/></a:lt2><a:accent1><a:srgbClr val="3346D3"/></a:accent1><a:accent2><a:srgbClr val="F2B866"/></a:accent2><a:accent3><a:srgbClr val="2E8B57"/></a:accent3><a:accent4><a:srgbClr val="C0392B"/></a:accent4><a:accent5><a:srgbClr val="7F8C8D"/></a:accent5><a:accent6><a:srgbClr val="8E44AD"/></a:accent6><a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink></a:clrScheme><a:fontScheme name="La Boite PDF"><a:majorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Arial"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="La Boite PDF"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="6350"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="12700"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="19050"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#;
