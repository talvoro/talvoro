//! The few S3 XML responses the store reads: `ListVersionsResult` and the `Code` of an
//! `Error`. S3 writes these without namespace prefixes, attributes on the elements read here,
//! or CDATA, so a small scanner is enough and no XML crate is needed.

/// The text inside each `<tag>…</tag>` in `xml`, in order. Elements of the same name must not
/// nest, which holds for every element read here.
pub(crate) fn elements<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut found = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find(&open) {
        let after = &rest[start + open.len()..];
        let Some(end) = after.find(&close) else {
            break;
        };
        found.push(&after[..end]);
        rest = &after[end + close.len()..];
    }
    found
}

/// The unescaped text of the first `<tag>` in `xml`.
pub(crate) fn first(xml: &str, tag: &str) -> Option<String> {
    elements(xml, tag).first().and_then(|text| unescape(text))
}

/// Resolves the five predefined entities and numeric character references. `None` for an
/// unknown or malformed reference.
pub(crate) fn unescape(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let semi = after.find(';')?;
        let entity = &after[..semi];
        let ch = match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let code = if let Some(hex) = entity.strip_prefix("#x") {
                    u32::from_str_radix(hex, 16).ok()?
                } else {
                    entity.strip_prefix('#')?.parse().ok()?
                };
                char::from_u32(code)?
            }
        };
        out.push(ch);
        rest = &after[semi + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// One object version or delete marker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VersionEntry {
    pub key: String,
    pub version_id: String,
}

/// One page of `ListObjectVersions`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct VersionPage {
    /// Versions and delete markers, in document order within each kind.
    pub entries: Vec<VersionEntry>,
    /// `Some((key_marker, version_id_marker))` when there is a next page.
    pub next: Option<(String, String)>,
}

pub(crate) fn parse_version_page(xml: &str) -> Option<VersionPage> {
    if !xml.contains("<ListVersionsResult") {
        return None;
    }
    let mut entries = Vec::new();
    for tag in ["Version", "DeleteMarker"] {
        for block in elements(xml, tag) {
            entries.push(VersionEntry {
                key: first(block, "Key")?,
                version_id: first(block, "VersionId")?,
            });
        }
    }
    let truncated = first(xml, "IsTruncated").as_deref() == Some("true");
    let next = if truncated {
        Some((
            first(xml, "NextKeyMarker")?,
            first(xml, "NextVersionIdMarker").unwrap_or_default(),
        ))
    } else {
        None
    };
    Some(VersionPage { entries, next })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions_delete_markers_and_entities() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<ListVersionsResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Name>b</Name><Prefix>p/</Prefix><IsTruncated>false</IsTruncated><DeleteMarker><Key>p/a</Key><VersionId>m1</VersionId><IsLatest>true</IsLatest></DeleteMarker><Version><Key>p/a</Key><VersionId>v1</VersionId><ETag>&#34;f97c&#34;</ETag><Size>3</Size></Version><Version><Key>p/a&amp;b</Key><VersionId>null</VersionId></Version></ListVersionsResult>"#;
        let page = parse_version_page(xml).expect("parse");
        assert_eq!(
            page.entries,
            vec![
                VersionEntry {
                    key: "p/a".into(),
                    version_id: "v1".into()
                },
                VersionEntry {
                    key: "p/a&b".into(),
                    version_id: "null".into()
                },
                VersionEntry {
                    key: "p/a".into(),
                    version_id: "m1".into()
                },
            ]
        );
        assert_eq!(page.next, None);
    }

    #[test]
    fn reads_the_next_page_markers() {
        let xml = "<ListVersionsResult><IsTruncated>true</IsTruncated>\
                   <NextKeyMarker>k</NextKeyMarker><NextVersionIdMarker>v</NextVersionIdMarker>\
                   </ListVersionsResult>";
        let page = parse_version_page(xml).expect("parse");
        assert_eq!(page.next, Some(("k".into(), "v".into())));
    }

    #[test]
    fn rejects_other_documents_and_bad_entities() {
        assert_eq!(
            parse_version_page("<Error><Code>NoSuchBucket</Code></Error>"),
            None
        );
        assert_eq!(
            first("<Error><Code>NoSuchKey</Code></Error>", "Code").as_deref(),
            Some("NoSuchKey")
        );
        assert_eq!(unescape("a&bogus;b"), None);
        assert_eq!(unescape("a&amp"), None);
        assert_eq!(unescape("&#x41;&#66;&lt;").as_deref(), Some("AB<"));
    }
}
