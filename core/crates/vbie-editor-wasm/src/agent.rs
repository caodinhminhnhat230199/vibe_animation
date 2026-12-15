//! Bounded JSON transport for the shared editor agent tools.

use vbie_editor_core::tools::{MAX_TOOL_ARG_BYTES, ToolResult, call_tool};
use vbie_editor_core::{EditError, Editor};

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3).saturating_mul(4));
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        out.push(BASE64[(a >> 2) as usize] as char);
        out.push(BASE64[(((a & 3) << 4) | (b >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            BASE64[(((b & 15) << 2) | (c >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64[(c & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub(super) fn call(
    editor: &mut Editor,
    name: &str,
    args: &str,
    selection: &[u32],
) -> Result<String, EditError> {
    if name.len() > 128 || args.len() > MAX_TOOL_ARG_BYTES {
        return Err(EditError::BadQuery("tool request is too large".into()));
    }
    let value = serde_json::from_str(args).map_err(|e| EditError::BadQuery(e.to_string()))?;
    let result = call_tool(editor, name, &value, selection)?;
    Ok(match result {
        ToolResult::Json(value) => serde_json::json!({"kind":"json","value":value}).to_string(),
        ToolResult::Png(bytes) => {
            serde_json::json!({"kind":"png","base64":base64(&bytes)}).to_string()
        }
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_covers_padding_and_full_chunks() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
    }
}
