//! A small XML reader for the product files of Sentinel-1.
//!
//! It handles elements, attributes (skipped), comments, declarations, CDATA and
//! the five predefined entities. No DTDs or namespaces resolution: the files
//! read here do not use them.

use crate::{Error, Result};

#[derive(Debug, Default, PartialEq)]
pub struct Element {
    pub name: String,
    pub text: String,
    pub children: Vec<Element>,
}

/// Deeper than any product file; stops hostile input from exhausting the stack.
const MAX_DEPTH: usize = 64;

impl Element {
    /// The first direct child with this name.
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }

    /// The first element anywhere below (or at) this one with this name.
    pub fn find(&self, name: &str) -> Option<&Element> {
        if self.name == name {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(name))
    }

    /// Every element below (or at) this one with this name, in document order.
    pub fn find_all<'a>(&'a self, name: &str, out: &mut Vec<&'a Element>) {
        if self.name == name {
            out.push(self);
        }
        for c in &self.children {
            c.find_all(name, out);
        }
    }

    /// Follows a `/`-separated path of direct children.
    pub fn path(&self, path: &str) -> Result<&Element> {
        path.split('/').try_fold(self, |e, name| {
            e.child(name)
                .ok_or_else(|| Error::format(format!("missing <{name}> in <{}>", e.name)))
        })
    }

    pub fn number<T: std::str::FromStr>(&self, path: &str) -> Result<T> {
        let text = &self.path(path)?.text;
        text.trim()
            .parse()
            .map_err(|_| Error::format(format!("<{path}> is not a number: {text:?}")))
    }

    /// A whitespace-separated list of numbers.
    pub fn numbers<T: std::str::FromStr>(&self, path: &str) -> Result<Vec<T>> {
        self.path(path)?
            .text
            .split_ascii_whitespace()
            .map(|w| {
                w.parse()
                    .map_err(|_| Error::format(format!("<{path}> has a bad number: {w:?}")))
            })
            .collect()
    }
}

/// Parses a document and returns its root element.
pub fn parse(source: &str) -> Result<Element> {
    let mut stack: Vec<Element> = vec![Element::default()];
    let mut rest = source;
    while let Some(open) = rest.find('<') {
        push_text(&mut stack, &rest[..open]);
        rest = &rest[open..];
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = skip_past(after, "-->")?;
        } else if let Some(after) = rest.strip_prefix("<![CDATA[") {
            let end = after.find("]]>").ok_or_else(|| unterminated("CDATA"))?;
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&after[..end]);
            }
            rest = &after[end + 3..];
        } else if let Some(after) = rest.strip_prefix("<?") {
            rest = skip_past(after, "?>")?;
        } else if let Some(after) = rest.strip_prefix("<!") {
            rest = skip_past(after, ">")?;
        } else if let Some(after) = rest.strip_prefix("</") {
            let end = after.find('>').ok_or_else(|| unterminated("closing tag"))?;
            let name = after[..end].trim();
            let done = stack.pop().unwrap_or_default();
            if done.name != name || stack.is_empty() {
                return Err(Error::format(format!("unexpected </{name}>")));
            }
            if let Some(parent) = stack.last_mut() {
                parent.children.push(done);
            }
            rest = &after[end + 1..];
        } else {
            let end = tag_end(rest).ok_or_else(|| unterminated("tag"))?;
            let inside = &rest[1..end];
            let empty = inside.ends_with('/');
            let inside = inside.strip_suffix('/').unwrap_or(inside);
            let name = inside.split_ascii_whitespace().next().unwrap_or("");
            if name.is_empty() {
                return Err(Error::format("tag without a name"));
            }
            let element = Element {
                name: name.to_owned(),
                ..Element::default()
            };
            if empty {
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(element);
                }
            } else {
                if stack.len() > MAX_DEPTH {
                    return Err(Error::format("elements nested too deeply"));
                }
                stack.push(element);
            }
            rest = &rest[end + 1..];
        }
    }
    let mut document = stack.pop().unwrap_or_default();
    if !stack.is_empty() {
        return Err(Error::format(format!(
            "<{}> is never closed",
            document.name
        )));
    }
    if document.children.len() != 1 {
        return Err(Error::format("expected exactly one root element"));
    }
    Ok(document.children.remove(0))
}

fn unterminated(what: &str) -> Error {
    Error::format(format!("unterminated {what}"))
}

fn skip_past<'a>(text: &'a str, mark: &str) -> Result<&'a str> {
    let at = text.find(mark).ok_or_else(|| unterminated(mark))?;
    Ok(&text[at + mark.len()..])
}

/// Index of the `>` that ends the tag, ignoring any inside quoted attributes.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (i, b) in tag.bytes().enumerate() {
        match (quote, b) {
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), _) if q == b => quote = None,
            (None, b'>') => return Some(i),
            _ => {}
        }
    }
    None
}

fn push_text(stack: &mut [Element], text: &str) {
    let text = text.trim();
    if let (false, Some(top)) = (text.is_empty(), stack.last_mut()) {
        let decoded = text
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&");
        top.text.push_str(&decoded);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nested_elements_attributes_and_entities() {
        let root = parse(
            "<?xml version=\"1.0\"?><!-- c --><a x='>'><b count=\"2\">1 2</b><c/><d>&amp;lt;</d></a>",
        )
        .unwrap();
        assert_eq!(root.numbers::<i32>("b").unwrap(), [1, 2]);
        assert!(root.child("c").is_some());
        assert_eq!(root.child("d").unwrap().text, "&lt;");
    }

    #[test]
    fn refuses_broken_documents() {
        for bad in ["<a><b></a>", "<a>", "</a>", "<a/><b/>", "<a", "<!-- x"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse(&"<a>".repeat(10_000)).is_err());
    }
}
