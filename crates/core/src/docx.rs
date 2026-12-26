//! A Word file (`.docx`) as an HTML page to read, for the web client's preview: a browser has no viewer of
//! its own for one, and the file stays on this computer. Paragraphs, headings, lists, tables, pictures and
//! the text's own look; not its pages, headers, footnotes or drawings. The page has no script or link, and
//! everything in it is escaped; it is shown in a sandboxed frame all the same.

use quick_xml::{Reader, events::{BytesStart, Event}};
use std::{collections::HashMap, fmt::Write as _, path::Path};

/// Its parts unpacked, at most: a small file can claim to hold any amount.
const MAX: usize = 100 << 20;

const CSS: &str = "body{margin:0;padding:24px 32px;background:#fff;color:#1a1a1a;font:11pt/1.5 system-ui,sans-serif;white-space:pre-wrap;tab-size:36pt;overflow-wrap:anywhere}\
table{border-collapse:collapse;margin:8px 0}td{border:1px solid #bbb;padding:4px 8px;vertical-align:top}td.on{border-top:0}img{max-width:100%;height:auto}\
.h1,.h2,.h3,.h4{font-weight:600;margin:.6em 0 .2em}.h1{font-size:20pt}.h2{font-size:16pt}.h3{font-size:13pt}";

#[derive(Default)]
struct Para { open: bool, filled: bool, look: Option<String>, heading: u8, align: &'static str, left: i32, list: Option<(String, u32)> }

#[derive(Default)]
struct Cell { open: bool, span: u32, on: bool, fill: String }

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn attr(e: &BytesStart, k: &str) -> Option<String> { e.attributes().flatten().find(|a| a.key.as_ref() == k.as_bytes()).and_then(|a| a.unescape_value().ok()).map(|v| v.into_owned()) }
fn val(e: &BytesStart) -> Option<String> { attr(e, "w:val") }
fn on(e: &BytesStart) -> bool { !matches!(val(e).as_deref(), Some("0" | "false" | "none" | "off")) }
fn hex(s: String) -> Option<String> { (s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit())).then_some(s) }

/// Each element of `xml`, as it starts.
fn starts(xml: &str, mut f: impl FnMut(&str, &BytesStart)) {
    let mut r = Reader::from_str(xml);
    while let Ok(ev) = r.read_event() {
        match ev { Event::Start(e) | Event::Empty(e) => f(&String::from_utf8_lossy(e.name().as_ref()), &e), Event::Eof => break, _ => {} }
    }
}

struct Page { out: String, paras: Vec<Para>, cells: Vec<Cell>, counts: HashMap<(String, u32), u32>, bullets: HashMap<(String, u32), bool> }

impl Page {
    fn cell(&mut self) {
        let Some(c) = self.cells.last_mut().filter(|c| !c.open) else { return };
        c.open = true;
        self.out.push_str("<td");
        if c.on { self.out.push_str(" class=\"on\""); }
        if c.span > 1 { let _ = write!(self.out, " colspan=\"{}\"", c.span); }
        if !c.fill.is_empty() { let _ = write!(self.out, " style=\"background:#{}\"", c.fill); }
        self.out.push('>');
    }

    fn para(&mut self) {
        let Some(p) = self.paras.last_mut().filter(|p| !p.open) else { return };
        p.open = true;
        self.out.push_str("<div");
        if p.heading > 0 { let _ = write!(self.out, " class=\"h{}\"", p.heading.min(4)); }
        // (a list's own indents are in its numbering, not read)
        let left = if p.left == 0 && let Some((_, l)) = &p.list { (*l).min(8) as f32 * 18. } else { p.left.clamp(0, 8000) as f32 / 20. };
        if left > 0. || !p.align.is_empty() { let _ = write!(self.out, " style=\"margin-left:{left}pt;text-align:{}\"", if p.align.is_empty() { "start" } else { p.align }); }
        self.out.push('>');
        if let Some((id, lvl)) = p.list.clone() {
            if self.bullets.get(&(id.clone(), lvl)).copied().unwrap_or(true) { self.out.push_str("•  "); } else {
                self.counts.retain(|k, _| k.0 != id || k.1 <= lvl);
                let n = self.counts.entry((id, lvl)).or_insert(0);
                *n += 1;
                let _ = write!(self.out, "{n}.  ");
            }
        }
    }

    /// `html` in the paragraph being written, looking as `look` says (the runs alike in one go: Thai and
    /// Arabic letters join across them).
    fn put(&mut self, look: &str, html: &str) {
        self.para();
        let Some(p) = self.paras.last_mut() else { return };
        p.filled = true;
        if p.look.as_deref() != Some(look) {
            if p.look.is_some() { self.out.push_str("</span>"); }
            let _ = write!(self.out, "<span style=\"{look}\">");
            p.look = Some(look.to_string());
        }
        self.out.push_str(html);
    }

    fn end_para(&mut self) {
        self.para();
        let Some(p) = self.paras.pop() else { return };
        if p.look.is_some() { self.out.push_str("</span>"); }
        if !p.filled { self.out.push_str("<br>"); }
        self.out.push_str("</div>");
    }
}

/// The Word file `docx`, called `title`, as a page; None when it isn't one.
pub fn to_html(docx: &[u8], title: &str) -> Option<String> {
    let files: HashMap<_, _> = crate::zip::files_within(docx, MAX).ok()?.into_iter().collect();
    let part = |name: &str| files.get(Path::new(name)).map(|b| String::from_utf8_lossy(b).into_owned());
    let body = part("word/document.xml")?;

    let (mut heads, mut style, mut size, mut defaults) = (HashMap::new(), String::new(), None, false);
    starts(&part("word/styles.xml").unwrap_or_default(), |n, e| match n {
        "w:docDefaults" => defaults = true,
        "w:style" => { defaults = false; style = attr(e, "w:styleId").unwrap_or_default(); }
        "w:sz" if defaults => size = size.or(val(e).and_then(|v| v.parse::<f32>().ok())),
        "w:name" => {
            let name = val(e).unwrap_or_default().to_lowercase();
            if let Some(l) = if name == "title" { Some(1) } else { name.strip_prefix("heading ").and_then(|l| l.parse::<u8>().ok()) } { heads.insert(style.clone(), l); }
        }
        _ => {}
    });
    // each list's levels: a bullet, or counted
    let (mut kinds, mut bullets, mut at, mut lvl) = (HashMap::<String, Vec<(u32, bool)>>::new(), HashMap::new(), String::new(), 0);
    starts(&part("word/numbering.xml").unwrap_or_default(), |n, e| match n {
        "w:abstractNum" => at = attr(e, "w:abstractNumId").unwrap_or_default(),
        "w:lvl" => lvl = attr(e, "w:ilvl").and_then(|v| v.parse().ok()).unwrap_or(0),
        "w:numFmt" => kinds.entry(at.clone()).or_default().push((lvl, val(e).as_deref() == Some("bullet"))),
        "w:num" => at = attr(e, "w:numId").unwrap_or_default(),
        "w:abstractNumId" => for (l, b) in kinds.get(&val(e).unwrap_or_default()).into_iter().flatten() { bullets.insert((at.clone(), *l), *b); },
        _ => {}
    });
    let mut pictures = HashMap::new();
    starts(&part("word/_rels/document.xml.rels").unwrap_or_default(), |n, e| if n == "Relationship" && let (Some(id), Some(to)) = (attr(e, "Id"), attr(e, "Target")) { pictures.insert(id, to); });

    let mut pg = Page { out: String::with_capacity(body.len() / 3), paras: vec![], cells: vec![], counts: HashMap::new(), bullets };
    let _ = write!(pg.out, "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{}</title><style>{CSS}body{{font-size:{}pt}}</style></head><body>", esc(title), size.unwrap_or(22.).clamp(8., 200.) / 2.);
    // (what is in a run; its look; the paragraph's own properties being read; an element left out, and how deep in it)
    let (mut text, mut look, mut in_ppr, mut skip, mut width) = (false, String::new(), false, 0usize, 0);
    let mut r = Reader::from_str(&body);
    loop {
        let ev = r.read_event().ok()?;
        let empty = matches!(ev, Event::Empty(_));
        let end = match &ev {
            Event::Eof => break,
            Event::Text(t) if text && skip == 0 => { pg.put(&look, &esc(&t.unescape().ok()?)); continue }
            Event::Start(_) if skip > 0 => { skip += 1; continue }
            Event::End(_) if skip > 0 => { skip -= 1; continue }
            Event::Start(e) | Event::Empty(e) if skip == 0 => {
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let p = pg.paras.last_mut();
                match name.as_str() {
                    // the same again for an older Word, and what a tracked change took out
                    "mc:Fallback" | "w:del" | "w:moveFrom" => { if !empty { skip = 1 } continue }
                    "w:p" => { if p.is_some() { pg.para(); } pg.cell(); pg.paras.push(Para::default()); }
                    "w:pPr" => in_ppr = !empty,
                    "w:pStyle" => if let Some(p) = p { p.heading = val(e).and_then(|s| heads.get(&s).copied()).unwrap_or(0) },
                    "w:jc" => if let Some(p) = p.filter(|_| in_ppr) { p.align = match val(e).as_deref() { Some("center") => "center", Some("right" | "end") => "end", Some("both") => "justify", _ => "" } },
                    "w:ind" => if let Some(p) = p { p.left = attr(e, "w:left").or_else(|| attr(e, "w:start")).and_then(|v| v.parse().ok()).unwrap_or(0) },
                    "w:ilvl" => if let Some(p) = p { p.list = Some((String::new(), val(e).and_then(|v| v.parse().ok()).unwrap_or(0))) },
                    "w:numId" => if let Some(p) = p { p.list = val(e).filter(|v| v != "0").map(|v| (v, p.list.as_ref().map_or(0, |l| l.1))) },
                    "w:r" => look.clear(),
                    _ if in_ppr => {}
                    "w:b" if on(e) => look.push_str("font-weight:700;"),
                    "w:i" if on(e) => look.push_str("font-style:italic;"),
                    "w:u" if on(e) => look.push_str("text-decoration:underline;"),
                    "w:strike" if on(e) => look.push_str("text-decoration:line-through;"),
                    "w:vanish" if on(e) => look.push_str("display:none;"),
                    "w:color" => if let Some(c) = val(e).and_then(hex) { let _ = write!(look, "color:#{c};"); },
                    "w:highlight" => if let Some(c) = val(e).filter(|c| c != "none" && c.bytes().all(|b| b.is_ascii_alphabetic())) { let _ = write!(look, "background:{};", if c == "darkYellow" { "olive" } else { &c }); },
                    "w:sz" => if let Some(s) = val(e).and_then(|v| v.parse::<f32>().ok()) { let _ = write!(look, "font-size:{}pt;", s.clamp(8., 400.) / 2.); },
                    "w:rFonts" => if let Some(f) = attr(e, "w:ascii").filter(|f| f.bytes().all(|b| b.is_ascii_alphanumeric() || b" -_".contains(&b))) { let _ = write!(look, "font-family:'{f}',system-ui,sans-serif;"); },
                    "w:vertAlign" => match val(e).as_deref() { Some("superscript") => look.push_str("vertical-align:super;"), Some("subscript") => look.push_str("vertical-align:sub;"), _ => {} },
                    "w:t" => text = !empty,
                    "w:tab" => pg.put(&look, "\t"),
                    "w:br" | "w:cr" => if attr(e, "w:type").is_none_or(|t| t == "textWrapping") { pg.put(&look, "<br>") },
                    "w:noBreakHyphen" => pg.put(&look, "\u{2011}"),
                    "wp:extent" => width = attr(e, "cx").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0) / 9525,
                    "a:blip" => if let Some((to, b)) = attr(e, "r:embed").and_then(|id| pictures.get(&id)).and_then(|to| Some((to, files.get(&Path::new("word").join(to))?))) {
                        let mime = match to.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() { "png" => "png", "jpg" | "jpeg" => "jpeg", "gif" => "gif", "webp" => "webp", "bmp" => "bmp", _ => "" };
                        use base64::Engine as _;
                        if !mime.is_empty() { pg.put("", &format!("<img alt=\"\" width=\"{}\" src=\"data:image/{mime};base64,{}\">", width.clamp(8, 4000), base64::engine::general_purpose::STANDARD.encode(b))); }
                    },
                    "w:tbl" => { pg.cell(); pg.out.push_str("<table>"); }
                    "w:tr" => pg.out.push_str("<tr>"),
                    "w:tc" => pg.cells.push(Cell::default()),
                    "w:gridSpan" => if let Some(c) = pg.cells.last_mut() { c.span = val(e).and_then(|v| v.parse().ok()).unwrap_or(1).min(200) },
                    "w:vMerge" => if let Some(c) = pg.cells.last_mut() { c.on = val(e).as_deref() != Some("restart") },
                    "w:shd" => if let Some(c) = pg.cells.last_mut().filter(|c| !c.open) { c.fill = attr(e, "w:fill").and_then(hex).unwrap_or_default() },
                    _ => {}
                }
                if !empty { continue }
                name
            }
            Event::End(e) => String::from_utf8_lossy(e.name().as_ref()).into_owned(),
            _ => continue,
        };
        match end.as_str() {
            "w:t" => text = false,
            "w:pPr" => in_ppr = false,
            "w:p" => pg.end_para(),
            "w:tc" => { pg.cell(); pg.cells.pop(); pg.out.push_str("</td>"); }
            "w:tr" => pg.out.push_str("</tr>"),
            "w:tbl" => pg.out.push_str("</table>"),
            _ => {}
        }
    }
    pg.out.push_str("</body></html>");
    Some(pg.out)
}

#[cfg(test)]
mod tests {
    fn page(body: &str) -> String {
        let doc = format!("<w:document><w:body>{body}</w:body></w:document>");
        let docx = crate::zip::pack(&[("word/document.xml", doc.as_bytes()),
            ("word/styles.xml", br#"<w:styles><w:docDefaults><w:sz w:val="24"/></w:docDefaults><w:style w:styleId="H"><w:name w:val="heading 2"/></w:style></w:styles>"#),
            ("word/numbering.xml", br#"<w:numbering><w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl></w:abstractNum><w:num w:numId="7"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#),
            ("word/_rels/document.xml.rels", br#"<Relationships><Relationship Id="r1" Target="media/a.png"/></Relationships>"#), ("word/media/a.png", b"png")]);
        let html = super::to_html(&docx, "a <b>").unwrap();
        html.split_once("<body>").unwrap().1.trim_end_matches("</body></html>").to_string()
    }

    #[test]
    fn a_word_file_reads_as_a_page() {
        assert_eq!(page(r#"<w:p><w:pPr><w:pStyle w:val="H"/><w:rPr><w:b/></w:rPr></w:pPr><w:r><w:t>ราคา</w:t></w:r></w:p>"#), r#"<div class="h2"><span style="">ราคา</span></div>"#);
        // runs alike are one, so letters join; a tab, a line break, an empty line
        assert_eq!(page(r#"<w:p><w:r><w:rPr><w:b/><w:color w:val="FF0000"/></w:rPr><w:t>กิ</w:t></w:r><w:r><w:rPr><w:b/><w:color w:val="FF0000"/></w:rPr><w:t>น</w:t><w:tab/></w:r><w:r><w:rPr><w:b w:val="0"/></w:rPr><w:t>5</w:t><w:br/></w:r></w:p><w:p/>"#),
            "<div><span style=\"font-weight:700;color:#FF0000;\">กิน\t</span><span style=\"\">5<br></span></div><div><br></div>");
        let li = |t: &str| format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="7"/></w:numPr></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"#);
        assert_eq!(page(&(li("a") + &li("b"))), r#"<div>1.  <span style="">a</span></div><div>2.  <span style="">b</span></div>"#);
        assert_eq!(page(r#"<w:tbl><w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/><w:shd w:fill="FFEE00"/></w:tcPr><w:p><w:r><w:t>x</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#),
            r#"<table><tr><td colspan="2" style="background:#FFEE00"><div><span style="">x</span></div></td></tr></table>"#);
        assert!(page(r#"<w:p><w:r><w:drawing><wp:extent cx="952500"/><a:blip r:embed="r1"/></w:drawing></w:r></w:p>"#).contains(r#"<img alt="" width="100" src="data:image/png;base64,cG5n">"#));
    }

    #[test]
    fn what_a_file_says_never_becomes_markup() {
        let p = page(r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="x';}&lt;script>"/><w:color w:val="red;x:&quot;"/><w:highlight w:val="a&quot;b"/></w:rPr><w:t>&lt;script>1&lt;/script></w:t></w:r><w:del><w:r><w:t>gone</w:t></w:r></w:del><mc:AlternateContent><mc:Choice><w:r><w:t>once</w:t></w:r></mc:Choice><mc:Fallback><w:r><w:t>twice</w:t></w:r></mc:Fallback></mc:AlternateContent></w:p>"#);
        assert_eq!(p, r#"<div><span style="">&lt;script&gt;1&lt;/script&gt;once</span></div>"#);
        assert!(super::to_html(b"not a zip", "").is_none() && super::to_html(&crate::zip::pack(&[("a", b"b")]), "").is_none());
    }
}
