// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! XMP sidecars. Edits are spliced into the original text, so every byte this app does
//! not own (develop settings, other apps' namespaces, comments) survives unchanged.
use crate::error::{Error, Result, name_of};
use quick_xml::escape::{escape, unescape};
use quick_xml::events::Event;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const XMP: &str = "http://ns.adobe.com/xap/1.0/";
const DM: &str = "http://ns.adobe.com/xmp/1.0/DynamicMedia/";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const PS: &str = "http://ns.adobe.com/photoshop/1.0/";
const CORE: &str = "http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/";
const EXIF: &str = "http://ns.adobe.com/exif/1.0/";
const EXT: &str = "http://iptc.org/std/Iptc4xmpExt/2008-02-29/";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Text,
    /// One text per language; this app edits the default one.
    Alt,
    Bag,
    Seq,
}

pub struct Field {
    pub key: &'static str,
    ns: &'static str,
    prefix: &'static str,
    local: &'static str,
    pub kind: Kind,
}
const fn f(key: &'static str, ns: &'static str, prefix: &'static str, local: &'static str, kind: Kind) -> Field {
    Field { key, ns, prefix, local, kind }
}

pub const FIELDS: &[Field] = &[
    f("title", DC, "dc", "title", Kind::Alt),
    f("headline", PS, "photoshop", "Headline", Kind::Text),
    f("caption", DC, "dc", "description", Kind::Alt),
    f("keywords", DC, "dc", "subject", Kind::Bag),
    f("creator", DC, "dc", "creator", Kind::Seq),
    f("credit", PS, "photoshop", "Credit", Kind::Text),
    f("source", PS, "photoshop", "Source", Kind::Text),
    f("copyright", DC, "dc", "rights", Kind::Alt),
    f("event", EXT, "Iptc4xmpExt", "Event", Kind::Alt),
    f("location", CORE, "Iptc4xmpCore", "Location", Kind::Text),
    f("city", PS, "photoshop", "City", Kind::Text),
    f("state", PS, "photoshop", "State", Kind::Text),
    f("country", PS, "photoshop", "Country", Kind::Text),
    f("job", PS, "photoshop", "TransmissionReference", Kind::Text),
    f("instructions", PS, "photoshop", "Instructions", Kind::Text),
];
const RATING: Field = f("", XMP, "xmp", "Rating", Kind::Text);
const LABEL: Field = f("", XMP, "xmp", "Label", Kind::Text);
const PICK: Field = f("", DM, "xmpDM", "pick", Kind::Text);
const TAKEN: Field = f("", EXIF, "exif", "DateTimeOriginal", Kind::Text);
const CREATED: Field = f("", PS, "photoshop", "DateCreated", Kind::Text);
const DATE: Field = f("", XMP, "xmp", "MetadataDate", Kind::Text);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    One(String),
    Many(Vec<String>),
}
impl Value {
    fn list(&self) -> Vec<&str> {
        let v: Vec<&str> = match self {
            Value::One(s) => vec![s],
            Value::Many(v) => v.iter().map(String::as_str).collect(),
        };
        v.into_iter().filter(|s| !s.trim().is_empty()).collect()
    }
}
pub type Fields = BTreeMap<String, Value>;

/// A camera time the way XMP writes it, without a time zone because the camera gave none.
pub fn stamp(ms: i64) -> Option<String> {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.format("%Y-%m-%dT%H:%M:%S%.3f").to_string())
}

/// What to change. `None` leaves a value alone; an empty text removes it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Patch {
    pub rating: Option<i8>,
    pub pick: Option<i8>,
    pub label: Option<String>,
    /// Corrected capture time, "2026-06-20T14:03:11.250". Written, never read back.
    pub taken: Option<String>,
    pub fields: Fields,
}
impl Patch {
    pub fn merge(&mut self, newer: Patch) {
        self.rating = newer.rating.or(self.rating);
        self.pick = newer.pick.or(self.pick);
        self.label = newer.label.or(self.label.take());
        self.taken = newer.taken.or(self.taken.take());
        self.fields.extend(newer.fields);
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sidecar {
    pub rating: Option<i8>,
    pub pick: Option<i8>,
    pub label: Option<String>,
    pub fields: Fields,
}

/* ---------- Tree with byte positions ---------- */

struct Attr {
    name: String,
    value: String,
    /// From the whitespace before the name to the closing quote.
    span: Range<usize>,
    value_span: Range<usize>,
}
struct Node {
    name: String,
    attrs: Vec<Attr>,
    open: Range<usize>,
    /// Start of the end tag; equals `open.end` for `<a/>`.
    inner_end: usize,
    end: usize,
    empty: bool,
    parent: Option<usize>,
    kids: Vec<usize>,
}

struct Doc<'a> {
    text: &'a str,
    nodes: Vec<Node>,
}

fn attrs(text: &str, open: &Range<usize>) -> Option<Vec<Attr>> {
    let b = text.as_bytes();
    let mut i = open.start + 1;
    while i < open.end && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
        i += 1;
    }
    let mut out = vec![];
    loop {
        let from = i;
        while i < open.end && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= open.end || b[i] == b'>' || b[i] == b'/' {
            return Some(out);
        }
        let n = i;
        while i < open.end && b[i] != b'=' && !b[i].is_ascii_whitespace() {
            i += 1;
        }
        let name = text.get(n..i)?.to_string();
        while i < open.end && (b[i].is_ascii_whitespace() || b[i] == b'=') {
            i += 1;
        }
        let q = *b.get(i).filter(|q| **q == b'"' || **q == b'\'')?;
        let v = i + 1;
        i = v + text.get(v..open.end)?.find(q as char)?;
        out.push(Attr {
            name,
            value: unescape(&text[v..i]).ok()?.into_owned(),
            span: from..i + 1,
            value_span: v..i,
        });
        i += 1;
    }
}

impl<'a> Doc<'a> {
    fn parse(text: &'a str) -> std::result::Result<Self, String> {
        let bom = if text.starts_with('\u{feff}') { 3 } else { 0 };
        let mut r = quick_xml::Reader::from_str(&text[bom..]);
        let (mut nodes, mut stack): (Vec<Node>, Vec<usize>) = (vec![], vec![]);
        loop {
            let from = bom + r.buffer_position() as usize;
            let ev = r.read_event().map_err(|e| e.to_string())?;
            let to = bom + r.buffer_position() as usize;
            match ev {
                Event::Start(_) | Event::Empty(_) => {
                    let empty = matches!(ev, Event::Empty(_));
                    let open = from..to;
                    let raw = &text[from + 1..to];
                    let end = raw.find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/').unwrap_or(raw.len());
                    let node = Node {
                        name: raw[..end].to_string(),
                        attrs: attrs(text, &open).ok_or("an attribute is malformed")?,
                        open,
                        inner_end: to,
                        end: to,
                        empty,
                        parent: stack.last().copied(),
                        kids: vec![],
                    };
                    let id = nodes.len();
                    if let Some(p) = stack.last() {
                        nodes[*p].kids.push(id);
                    }
                    nodes.push(node);
                    if !empty {
                        stack.push(id);
                    }
                }
                Event::End(_) => {
                    let id = stack.pop().ok_or("an end tag has no start")?;
                    nodes[id].inner_end = from;
                    nodes[id].end = to;
                }
                Event::Eof => break,
                _ => {}
            }
        }
        if !stack.is_empty() {
            return Err("the file ends too early".into());
        }
        Ok(Doc { text, nodes })
    }

    fn uri(&self, node: usize, prefix: &str) -> Option<&str> {
        let want = if prefix.is_empty() { "xmlns".to_string() } else { format!("xmlns:{prefix}") };
        let mut at = Some(node);
        while let Some(n) = at {
            if let Some(a) = self.nodes[n].attrs.iter().find(|a| a.name == want) {
                return Some(&a.value);
            }
            at = self.nodes[n].parent;
        }
        None
    }
    fn is(&self, node: usize, name: &str, ns: &str, local: &str, attr: bool) -> bool {
        let (p, l) = name.split_once(':').unwrap_or(("", name));
        l == local && !(attr && p.is_empty()) && self.uri(node, p) == Some(ns)
    }
    fn is_node(&self, n: usize, ns: &str, local: &str) -> bool {
        self.is(n, &self.nodes[n].name, ns, local, false)
    }
    fn descriptions(&self) -> Vec<usize> {
        let rdf = (0..self.nodes.len()).find(|&n| self.is_node(n, RDF, "RDF"));
        rdf.map(|r| self.nodes[r].kids.iter().copied().filter(|&k| self.is_node(k, RDF, "Description")).collect())
            .unwrap_or_default()
    }
    fn text_of(&self, n: usize) -> String {
        let n = &self.nodes[n];
        let raw = &self.text[n.open.end..n.inner_end.max(n.open.end)];
        unescape(raw).map(|c| c.into_owned()).unwrap_or_else(|_| raw.to_string())
    }
    /// List items with their language, for Alt, Bag and Seq values.
    fn items(&self, n: usize) -> Vec<(Option<String>, String)> {
        let Some(&c) = self.nodes[n].kids.first() else { return vec![] };
        self.nodes[c]
            .kids
            .iter()
            .filter(|&&k| self.is_node(k, RDF, "li"))
            .map(|&k| {
                let lang = self.nodes[k].attrs.iter().find(|a| a.name == "xml:lang").map(|a| a.value.clone());
                (lang, self.text_of(k))
            })
            .collect()
    }
    fn find(&self, fd: &Field) -> (Vec<(usize, usize)>, Vec<usize>) {
        let (mut at, mut el) = (vec![], vec![]);
        for d in self.descriptions() {
            for (i, a) in self.nodes[d].attrs.iter().enumerate() {
                if self.is(d, &a.name, fd.ns, fd.local, true) {
                    at.push((d, i));
                }
            }
            el.extend(self.nodes[d].kids.iter().copied().filter(|&k| self.is_node(k, fd.ns, fd.local)));
        }
        (at, el)
    }
    fn read(&self, fd: &Field) -> Vec<String> {
        let (at, el) = self.find(fd);
        if let Some((d, i)) = at.first() {
            return vec![self.nodes[*d].attrs[*i].value.clone()];
        }
        let Some(&e) = el.first() else { return vec![] };
        if self.nodes[e].kids.is_empty() {
            return vec![self.text_of(e)];
        }
        let items = self.items(e);
        if fd.kind == Kind::Alt {
            let pick = items.iter().position(|i| i.0.as_deref() == Some("x-default")).unwrap_or(0);
            return items.into_iter().nth(pick).map(|i| vec![i.1]).unwrap_or_default();
        }
        items.into_iter().map(|i| i.1).collect()
    }
}

pub fn parse(text: &str) -> std::result::Result<Sidecar, String> {
    let d = Doc::parse(text)?;
    let one = |fd: &Field| d.read(fd).into_iter().next().filter(|s| !s.is_empty());
    let mut fields = Fields::new();
    for fd in FIELDS {
        let v: Vec<String> = d.read(fd).into_iter().filter(|s| !s.is_empty()).collect();
        if !v.is_empty() {
            let v = if fd.kind == Kind::Bag { Value::Many(v) } else { Value::One(v.join("; ")) };
            fields.insert(fd.key.into(), v);
        }
    }
    Ok(Sidecar {
        rating: one(&RATING).and_then(|r| r.trim().parse::<f32>().ok()).map(|r| r.clamp(-1.0, 5.0) as i8),
        pick: one(&PICK).and_then(|r| r.trim().parse::<i8>().ok()).map(|p| p.signum()),
        label: one(&LABEL),
        fields,
    })
}

fn blank(ext: &str) -> String {
    let ext = if ext.is_empty() { String::new() } else { format!("\n    xmlns:photoshop=\"{PS}\"\n   photoshop:SidecarForExtension=\"{}\"", escape(ext)) };
    format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"Keeperlight\">\n <rdf:RDF xmlns:rdf=\"{RDF}\">\n  <rdf:Description rdf:about=\"\"\n    xmlns:xmp=\"{XMP}\"{ext}>\n  </rdf:Description>\n </rdf:RDF>\n</x:xmpmeta>\n"
    )
}

/// Returns the document with `patch` applied and nothing else altered.
pub fn edit(text: &str, patch: &Patch, now: Option<&str>) -> std::result::Result<String, String> {
    let d = Doc::parse(text)?;
    let home = *d.descriptions().first().ok_or("it has no rdf:Description to write into")?;
    let mut cuts: Vec<(Range<usize>, String)> = vec![];
    let (mut new_attrs, mut new_kids, mut decl) = (String::new(), String::new(), BTreeMap::<String, &str>::new());

    // A usable prefix for a namespace at the home element, declaring one when needed.
    let mut prefix = |fd: &Field| -> String {
        let mut at = Some(home);
        while let Some(n) = at {
            for a in &d.nodes[n].attrs {
                if let Some(p) = a.name.strip_prefix("xmlns:")
                    && a.value == fd.ns && d.uri(home, p) == Some(fd.ns) {
                        return p.to_string();
                    }
            }
            at = d.nodes[n].parent;
        }
        let mut p = fd.prefix.to_string();
        while d.uri(home, &p).is_some_and(|u| u != fd.ns) || decl.get(&p).is_some_and(|u| *u != fd.ns) {
            p.push('1');
        }
        decl.insert(p.clone(), fd.ns);
        p
    };

    let mut set = |fd: &Field, v: Vec<&str>| {
        let (at, el) = d.find(fd);
        let kids_gap = |n: usize| {
            // Take the indentation with the element so no blank lines are left behind.
            let s = d.nodes[n].open.start;
            s - d.text[..s].chars().rev().take_while(|c| c.is_ascii_whitespace()).count()
        };
        if fd.kind == Kind::Text && !v.is_empty() {
            let val = escape(v[0]).into_owned();
            if let Some(&(n, i)) = at.first() {
                cuts.push((d.nodes[n].attrs[i].value_span.clone(), val));
                cuts.extend(at[1..].iter().map(|&(n, i)| (d.nodes[n].attrs[i].span.clone(), String::new())));
                cuts.extend(el.iter().map(|&n| (kids_gap(n)..d.nodes[n].end, String::new())));
                return;
            }
            if let Some(&n) = el.first().filter(|&&n| !d.nodes[n].empty && d.nodes[n].kids.is_empty()) {
                cuts.push((d.nodes[n].open.end..d.nodes[n].inner_end, val));
                cuts.extend(el[1..].iter().map(|&n| (kids_gap(n)..d.nodes[n].end, String::new())));
                return;
            }
        }
        let other_langs: Vec<_> = if fd.kind == Kind::Alt {
            el.iter().flat_map(|&n| d.items(n)).filter(|i| i.0.as_deref().is_some_and(|l| l != "x-default")).collect()
        } else {
            vec![]
        };
        cuts.extend(at.iter().map(|&(n, i)| (d.nodes[n].attrs[i].span.clone(), String::new())));
        cuts.extend(el.iter().map(|&n| (kids_gap(n)..d.nodes[n].end, String::new())));
        if v.is_empty() {
            return;
        }
        let p = prefix(fd);
        if fd.kind == Kind::Text {
            new_attrs += &format!("\n   {p}:{}=\"{}\"", fd.local, escape(v[0]));
            return;
        }
        let r = d.nodes[home].name.split_once(':').map(|x| x.0).unwrap_or("rdf");
        let (tag, lang) = match fd.kind {
            Kind::Alt => ("Alt", " xml:lang=\"x-default\""),
            Kind::Bag => ("Bag", ""),
            _ => ("Seq", ""),
        };
        let mut li: String = v.iter().map(|s| format!("\n     <{r}:li{lang}>{}</{r}:li>", escape(*s))).collect();
        for (l, s) in other_langs {
            li += &format!("\n     <{r}:li xml:lang=\"{}\">{}</{r}:li>", escape(l.unwrap_or_default().as_str()), escape(s.as_str()));
        }
        new_kids += &format!("\n   <{p}:{0}>\n    <{r}:{tag}>{li}\n    </{r}:{tag}>\n   </{p}:{0}>", fd.local);
    };

    let num = |n: Option<i8>| n.map(|n| n.to_string());
    if let Some(v) = num(patch.rating) {
        set(&RATING, vec![&v]);
    }
    if let Some(v) = num(patch.pick) {
        set(&PICK, vec![&v]);
    }
    if let Some(v) = &patch.label {
        set(&LABEL, Some(v.as_str()).filter(|s| !s.is_empty()).into_iter().collect());
    }
    if let Some(v) = &patch.taken {
        set(&TAKEN, vec![v]);
        set(&CREATED, vec![v]);
    }
    for fd in FIELDS {
        if let Some(v) = patch.fields.get(fd.key) {
            let mut l = v.list();
            if fd.kind != Kind::Bag {
                l.truncate(1);
            }
            set(fd, l);
        }
    }
    if let Some(n) = now {
        set(&DATE, vec![n]);
    }

    let h = &d.nodes[home];
    let decl: String = decl.iter().map(|(p, u)| format!("\n    xmlns:{p}=\"{u}\"")).collect();
    let tag_end = h.open.end - if h.empty { 2 } else { 1 };
    let mut at = tag_end;
    while text.as_bytes()[at - 1].is_ascii_whitespace() {
        at -= 1;
    }
    cuts.push((at..at, decl + &new_attrs));
    if !new_kids.is_empty() {
        if h.empty {
            cuts.push((tag_end..h.open.end, format!(">{new_kids}\n  </{}>", h.name)));
        } else {
            let mut at = h.inner_end;
            while at > h.open.end && text.as_bytes()[at - 1].is_ascii_whitespace() {
                at -= 1;
            }
            cuts.push((at..at, new_kids));
        }
    }
    cuts.sort_by_key(|c| (c.0.start, c.0.end));
    let (mut out, mut pos) = (String::with_capacity(text.len() + 1024), 0);
    for (r, s) in cuts {
        if r.start >= pos {
            out += &text[pos..r.start];
            pos = r.end;
        } else {
            pos = pos.max(r.end);
        }
        out += &s;
    }
    out += &text[pos..];
    // Never hand back something another app could not open.
    Doc::parse(&out)?;
    Ok(out)
}

pub fn create(ext: &str, patch: &Patch) -> std::result::Result<String, String> {
    edit(&blank(ext), patch, None)
}

/* ---------- Files ---------- */

/// `IMG_1.CR3` keeps its sidecar in `IMG_1.xmp`, the name Adobe apps and Capture One use.
pub fn sidecar_path(photo: &Path) -> PathBuf {
    photo.with_extension("xmp")
}

/// Lightroom sidecars with many masks reach some megabytes. Anything far beyond is not a sidecar.
const LARGEST: u64 = 64 << 20;
/// The text of a sidecar, None when there is none.
fn text(p: &Path) -> Result<Option<String>> {
    let mut b = vec![];
    match std::fs::File::open(p).and_then(|f| std::io::Read::read_to_end(&mut std::io::Read::take(f, LARGEST + 1), &mut b)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io("Reading", p, e)),
        Ok(_) if b.len() as u64 > LARGEST => return Err(bad(p, "it is larger than 64 MB")),
        Ok(_) => {}
    }
    String::from_utf8(b).map(Some).map_err(|_| bad(p, "it is not UTF-8 text"))
}

pub fn load(photo: &Path) -> Result<Option<Sidecar>> {
    let p = sidecar_path(photo);
    text(&p)?.map(|t| parse(&t).map_err(|e| bad(&p, &e))).transpose()
}

fn bad(p: &Path, reason: &str) -> Error {
    Error::Xmp { name: name_of(p), reason: reason.into() }
}

/// Reads the sidecar as it is now, changes only what `patch` names, and swaps it in atomically.
pub fn save(photo: &Path, patch: &Patch) -> Result<()> {
    let p = sidecar_path(photo);
    let ext = photo.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string();
    let old = text(&p)?.unwrap_or_else(|| blank(&ext));
    let new = edit(&old, patch, Some(&now)).map_err(|e| bad(&p, &e))?;
    crate::files::write_atomic(&p, new.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHTROOM: &str = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="Adobe XMP Core 7.0-c000">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:xmp="http://ns.adobe.com/xap/1.0/"
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
    xmlns:dc="http://purl.org/dc/elements/1.1/"
    xmlns:acme="https://acme.example/ns/"
   xmp:Rating="3"
   crs:Exposure2012="+0.35"
   acme:Secret="a &amp; b">
   <!-- keep me -->
   <crs:ToneCurvePV2012>
    <rdf:Seq>
     <rdf:li>0, 0</rdf:li>
     <rdf:li>255, 255</rdf:li>
    </rdf:Seq>
   </crs:ToneCurvePV2012>
   <crs:Look>
    <rdf:Description crs:Name="Adobe Color">
     <xmp:Rating>1</xmp:Rating>
    </rdf:Description>
   </crs:Look>
   <dc:description>
    <rdf:Alt>
     <rdf:li xml:lang="x-default">Old &lt;caption&gt;</rdf:li>
     <rdf:li xml:lang="de-DE">Alte Bildzeile</rdf:li>
    </rdf:Alt>
   </dc:description>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>"#;

    fn marks(r: i8, p: i8, l: &str) -> Patch {
        Patch { rating: Some(r), pick: Some(p), label: Some(l.into()), ..Default::default() }
    }

    #[test]
    fn a_corrected_time_is_written_and_replaced_without_touching_the_rest() {
        let side = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:exif="http://ns.adobe.com/exif/1.0/" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" exif:DateTimeOriginal="2026-06-20T13:00:00" crs:Exposure2012="+0.35"/></rdf:RDF></x:xmpmeta>"#;
        let p = Patch { taken: Some("2026-06-20T14:03:12.250".into()), ..Default::default() };
        let out = edit(side, &p, None).unwrap();
        assert_eq!(out.matches("DateTimeOriginal").count(), 1);
        assert!(out.contains(r#"exif:DateTimeOriginal="2026-06-20T14:03:12.250""#) && out.contains(r#"photoshop:DateCreated="2026-06-20T14:03:12.250""#));
        assert!(out.contains(r#"crs:Exposure2012="+0.35""#));
        assert!(create("NEF", &p).unwrap().contains("exif:DateTimeOriginal"));
    }

    #[test]
    fn changing_a_rating_alters_only_the_rating() {
        let out = edit(LIGHTROOM, &Patch { rating: Some(5), ..Default::default() }, None).unwrap();
        assert_eq!(out, LIGHTROOM.replace("xmp:Rating=\"3\"", "xmp:Rating=\"5\""));
    }

    #[test]
    fn unknown_fields_nested_settings_and_languages_survive() {
        let mut p = marks(4, 1, "Red");
        p.fields.insert("caption".into(), Value::One("New \"one\" & more".into()));
        p.fields.insert("keywords".into(), Value::Many(vec!["bride".into(), "a<b".into()]));
        let out = edit(LIGHTROOM, &p, Some("2026-12-24T10:00:00+01:00")).unwrap();
        for keep in ["crs:Exposure2012=\"+0.35\"", "acme:Secret=\"a &amp; b\"", "<!-- keep me -->", "<rdf:li>255, 255</rdf:li>", "<xmp:Rating>1</xmp:Rating>", "Alte Bildzeile", "<?xpacket end=\"w\"?>"] {
            assert!(out.contains(keep), "lost {keep}\n{out}");
        }
        let s = parse(&out).unwrap();
        assert_eq!((s.rating, s.pick, s.label.as_deref()), (Some(4), Some(1), Some("Red")));
        assert_eq!(s.fields["caption"], Value::One("New \"one\" & more".into()));
        assert_eq!(s.fields["keywords"], Value::Many(vec!["bride".into(), "a<b".into()]));
    }

    #[test]
    fn repeated_edits_are_stable() {
        let mut t = create("NEF", &marks(1, 0, "Blue")).unwrap();
        for i in 0..20 {
            let mut p = marks(i % 6, (i % 3) - 1, if i % 2 == 0 { "Green" } else { "" });
            p.fields.insert("city".into(), Value::One(if i % 4 == 0 { String::new() } else { format!("City {i}") }));
            p.fields.insert("title".into(), Value::One(format!("T{i}")));
            t = edit(&t, &p, Some("2026-01-01T00:00:00Z")).unwrap();
            let s = parse(&t).unwrap();
            assert_eq!(s.rating, Some(i % 6));
            assert_eq!(s.label.as_deref(), if i % 2 == 0 { Some("Green") } else { None });
            assert_eq!(s.fields.contains_key("city"), i % 4 != 0);
        }
        assert!(t.len() < 2200, "document keeps growing:\n{t}");
        assert_eq!(t.matches("xmlns:dc=").count(), 1);
    }

    #[test]
    fn element_style_and_foreign_prefixes_are_understood() {
        let t = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><r:RDF xmlns:r="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><r:Description r:about="" xmlns:xap="http://ns.adobe.com/xap/1.0/" xmlns:dc="urn:not-dublin-core"><xap:Rating>2</xap:Rating><dc:subject>x</dc:subject></r:Description><r:Description r:about="" xmlns:xap="http://ns.adobe.com/xap/1.0/" xap:Label="Blue"/></r:RDF></x:xmpmeta>"#;
        let s = parse(t).unwrap();
        assert_eq!((s.rating, s.label.as_deref()), (Some(2), Some("Blue")));
        let mut p = marks(-1, -1, "Red");
        p.fields.insert("keywords".into(), Value::Many(vec!["k".into()]));
        let out = edit(t, &p, None).unwrap();
        assert!(out.contains("<xap:Rating>-1</xap:Rating>") && out.contains("xap:Label=\"Red\"") && out.contains("<dc:subject>x</dc:subject>"), "{out}");
        assert_eq!(parse(&out).unwrap().fields["keywords"], Value::Many(vec!["k".into()]));
    }

    #[test]
    fn self_closing_description_and_bom() {
        let t = format!("\u{feff}<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"{RDF}\"><rdf:Description rdf:about=\"\"/></rdf:RDF></x:xmpmeta>");
        let mut p = marks(5, 1, "");
        p.fields.insert("creator".into(), Value::One("Ada".into()));
        let s = parse(&edit(&t, &p, None).unwrap()).unwrap();
        assert_eq!((s.rating, s.fields["creator"].clone()), (Some(5), Value::One("Ada".into())));
    }

    #[test]
    fn broken_sidecars_are_never_overwritten() {
        let d = tempfile::tempdir().unwrap();
        let photo = d.path().join("A.NEF");
        for bad in ["<x:xmpmeta><rdf:RDF>", "", "plain words", "<a b=c></a>"] {
            std::fs::write(d.path().join("A.xmp"), bad).unwrap();
            assert!(save(&photo, &marks(1, 0, "")).is_err(), "{bad}");
            assert_eq!(std::fs::read_to_string(d.path().join("A.xmp")).unwrap(), bad);
        }
    }

    #[test]
    fn hostile_sidecars_are_refused_and_left_alone() {
        let d = tempfile::tempdir().unwrap();
        let (photo, p) = (d.path().join("A.NEF"), d.path().join("A.xmp"));
        // Far too large, without filling the disk for the test.
        std::fs::File::create(&p).unwrap().set_len(LARGEST + 1).unwrap();
        assert!(load(&photo).is_err() && save(&photo, &marks(1, 0, "")).is_err());
        assert_eq!(std::fs::metadata(&p).unwrap().len(), LARGEST + 1);
        // Entities that would grow to gigabytes, and nesting deep enough to exhaust the stack.
        let bomb = r#"<!DOCTYPE x [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;">]><x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>&b;</dc:title></rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let deep = format!("{}{}", "<a>".repeat(300_000), "</a>".repeat(300_000));
        for t in [bomb, &deep] {
            std::fs::write(&p, t).unwrap();
            // Reading may fail or ignore it, but it must return.
            let _ = load(&photo);
            let _ = save(&photo, &marks(1, 0, ""));
        }
    }

    #[test]
    fn save_creates_then_updates_and_leaves_photo_alone() {
        let d = tempfile::tempdir().unwrap();
        let photo = d.path().join("A.NEF");
        std::fs::write(&photo, b"raw bytes").unwrap();
        save(&photo, &marks(2, 1, "Purple")).unwrap();
        save(&photo, &Patch { rating: Some(3), ..Default::default() }).unwrap();
        let s = load(&photo).unwrap().unwrap();
        assert_eq!((s.rating, s.pick, s.label.as_deref()), (Some(3), Some(1), Some("Purple")));
        assert_eq!(std::fs::read(&photo).unwrap(), b"raw bytes");
        assert!(std::fs::read_to_string(d.path().join("A.xmp")).unwrap().contains("SidecarForExtension=\"NEF\""));
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2, "no temporary files left");
    }
}
