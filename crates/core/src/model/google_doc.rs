//! Links to Google Docs, Sheets and Slides: which file one names, and the address that shows it in
//! a frame (嵌入, `model::EmbedTarget::Google`). Every address is built from checked parts, never
//! from the link as written, so nothing but a Google file can end up in a frame.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind { Docs, Sheets, Slides }

impl Kind {
    pub fn label(self) -> &'static str { match self { Kind::Docs => "Google Docs", Kind::Sheets => "Google Sheets", Kind::Slides => "Google Slides" } }
    fn path(self) -> &'static str { match self { Kind::Docs => "document", Kind::Sheets => "spreadsheets", Kind::Slides => "presentation" } }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GoogleDoc {
    pub kind: Kind,
    pub id: String,
    /// Where in it: a document's `tab`, a sheet's `gid`, a presentation's `slide`.
    at: Option<String>,
    /// What an older file shared by link asks for beside its id.
    key: Option<String>,
}

fn safe(s: &str) -> bool { !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')) }

/// The file `url` names: `https://docs.google.com/{document,spreadsheets,presentation}/d/<id>…`, with
/// an account (`/u/1/`) or an older Workspace address (`/a/example.com/`) before it or not. A page
/// published to the web (`/d/e/…`) is no file by its id, so it stays a link.
pub fn parse(url: &str) -> Option<GoogleDoc> {
    let url = url.trim();
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?.strip_prefix("docs.google.com/")?;
    let (rest, frag) = rest.split_once('#').unwrap_or((rest, ""));
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let mut p = path.split('/').peekable();
    if p.peek() == Some(&"a") { p.nth(1)?; }
    let kind = match p.next()? { "document" => Kind::Docs, "spreadsheets" => Kind::Sheets, "presentation" => Kind::Slides, _ => return None };
    if p.peek() == Some(&"u") { p.nth(1)?; }
    if p.next()? != "d" { return None }
    let id = p.next().filter(|id| id.len() >= 20 && safe(id))?.to_string();
    let get = |name: &str| frag.split('&').chain(query.split('&')).find_map(|kv| kv.strip_prefix(name)?.strip_prefix('=')).filter(|v| safe(v)).map(str::to_string);
    let at = get(match kind { Kind::Docs => "tab", Kind::Sheets => "gid", Kind::Slides => "slide" });
    Some(GoogleDoc { kind, id, at, key: get("resourcekey") })
}

impl GoogleDoc {
    /// The address that shows it read-only in a frame; who may see it is Google's to say.
    pub fn embed_url(&self) -> String {
        let mut q: Vec<String> = match self.kind { Kind::Slides => vec!["start=false".into(), "loop=false".into()], _ => vec![] };
        if let Some(k) = &self.key { q.push(format!("resourcekey={k}")) }
        let mut frag = String::new();
        if let Some(at) = &self.at {
            match self.kind { Kind::Docs => q.push(format!("tab={at}")), Kind::Sheets => { q.push(format!("gid={at}")); frag = format!("#gid={at}") } Kind::Slides => q.push(format!("slide={at}")) }
        }
        let q = if q.is_empty() { String::new() } else { format!("?{}", q.join("&")) };
        format!("https://docs.google.com/{}/d/{}/{}{q}{frag}", self.kind.path(), self.id, if self.kind == Kind::Slides { "embed" } else { "preview" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "1AbC_dEf-GhIjKlMnOpQrStUvWxYz012345";

    #[test]
    fn a_google_link_names_its_file_and_frame() {
        let e = |u: String| parse(&u).map(|g| g.embed_url());
        assert_eq!(e(format!("https://docs.google.com/document/d/{ID}/edit?tab=t.0#heading=h.abc")).unwrap(), format!("https://docs.google.com/document/d/{ID}/preview?tab=t.0"));
        assert_eq!(e(format!("https://docs.google.com/spreadsheets/u/1/d/{ID}/edit?usp=sharing#gid=42")).unwrap(), format!("https://docs.google.com/spreadsheets/d/{ID}/preview?gid=42#gid=42"));
        assert_eq!(e(format!("https://docs.google.com/a/example.com/presentation/d/{ID}/edit?resourcekey=0-x#slide=id.p3")).unwrap(), format!("https://docs.google.com/presentation/d/{ID}/embed?start=false&loop=false&resourcekey=0-x&slide=id.p3"));
        assert_eq!(e(format!("https://docs.google.com/document/d/{ID}")).unwrap(), format!("https://docs.google.com/document/d/{ID}/preview"));
    }

    #[test]
    fn other_links_are_none() {
        for u in [format!("https://docs.google.com.evil.com/document/d/{ID}/edit"), format!("https://evil.com/docs.google.com/document/d/{ID}"), format!("https://x@docs.google.com/document/d/{ID}"),
            format!("javascript:https://docs.google.com/document/d/{ID}"), format!("https://docs.google.com/forms/d/{ID}/edit"), format!("https://docs.google.com/document/d/e/2PACX-{ID}/pub"),
            "https://docs.google.com/document/d/short/edit".into(), format!("https://docs.google.com/document/d/{ID}\"onload=x/edit"), "https://docs.google.com/document/u/0/".into()] {
            assert_eq!(parse(&u), None, "{u}");
        }
        // a part that is not plain is left out, not passed on
        assert_eq!(parse(&format!("https://docs.google.com/spreadsheets/d/{ID}/edit#gid=1\"x")).unwrap().embed_url(), format!("https://docs.google.com/spreadsheets/d/{ID}/preview"));
    }
}
