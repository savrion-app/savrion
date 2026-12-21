//! Pictures in what an agent or a tool says, in the shapes of all of them.
//! MCP and ACP: `{ "type": "image", "data", "mimeType" }`, and a file as `{ "type": "resource", "resource": { "blob" } }`.
//! Claude: `{ "type": "image", "source": { "type": "base64", "data" } }`. Codex: `{ "type": "inputImage", "imageUrl": "data:..." }`.

use serde_json::Value;

/// As it came. Nobody looked at it yet: the engine judges it by its bytes, saves it and tells the chat where it is.
#[derive(Debug, Clone, PartialEq)]
pub enum Picture {
    /// In base64, and what it's said to be doesn't count.
    Data(String),
    /// Only where it is. Nobody goes there: who asked for a picture, and from where, is no business of a server.
    Address,
}

/// None: this part isn't a picture.
pub(crate) fn picture(part: &Value) -> Option<Picture> {
    let of = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let (data, address) = match part["type"].as_str()? {
        "image" if part["source"].is_object() => {
            let source = &part["source"];
            (of(&source["data"]), of(&source["url"]))
        }
        "image" => (of(&part["data"]), of(&part["uri"])),
        "inputImage" => match of(&part["imageUrl"]) {
            url if url.starts_with("data:") => (url, String::new()),
            url => (String::new(), url),
        },
        "resource" => {
            let file = &part["resource"];
            let kind = file["mimeType"].as_str().unwrap_or_default();
            if !file["blob"].is_string() || !kind.starts_with("image/") {
                return None;
            }
            (of(&file["blob"]), String::new())
        }
        _ => return None,
    };
    Some(if data.is_empty() && !address.is_empty() {
        Picture::Address
    } else {
        Picture::Data(data)
    })
}

/// All pictures in these parts, in order.
pub(crate) fn pictures<'a>(parts: impl IntoIterator<Item = &'a Value>) -> Vec<Picture> {
    parts.into_iter().filter_map(picture).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_picture_is_found_in_every_shape() {
        let data = |d: &str| Some(Picture::Data(d.into()));
        for (part, is) in [
            (
                json!({ "type": "image", "data": "AAAA", "mimeType": "image/png" }),
                data("AAAA"),
            ),
            (
                json!({ "type": "image", "data": "AAAA", "mimeType": "image/png", "uri": "https://x.test/a.png" }),
                data("AAAA"),
            ),
            (
                json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": "AAAA" } }),
                data("AAAA"),
            ),
            (
                json!({ "type": "inputImage", "imageUrl": "data:image/png;base64,AAAA" }),
                data("data:image/png;base64,AAAA"),
            ),
            (
                json!({ "type": "resource", "resource": { "uri": "file:///a.png", "mimeType": "image/png", "blob": "AAAA" } }),
                data("AAAA"),
            ),
            // Broken, and the engine says so.
            (json!({ "type": "image" }), data("")),
            (
                json!({ "type": "image", "source": null, "data": 7 }),
                data(""),
            ),
            // Never fetched.
            (
                json!({ "type": "image", "source": { "type": "url", "url": "https://x.test/a.png" } }),
                Some(Picture::Address),
            ),
            (
                json!({ "type": "image", "data": "", "uri": "https://x.test/a.png" }),
                Some(Picture::Address),
            ),
            (
                json!({ "type": "inputImage", "imageUrl": "https://x.test/a.png" }),
                Some(Picture::Address),
            ),
            (json!({ "type": "text", "text": "image" }), None),
            (
                json!({ "type": "resource", "resource": { "uri": "file:///a.pdf", "mimeType": "application/pdf", "blob": "AAAA" } }),
                None,
            ),
            (
                json!({ "type": "resource", "resource": { "uri": "file:///a.svg", "mimeType": "image/svg+xml", "text": "<svg/>" } }),
                None,
            ),
            (json!("image"), None),
        ] {
            assert_eq!(picture(&part), is, "{part}");
        }
    }
}
