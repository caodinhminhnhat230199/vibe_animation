//! The local MCP stdio host. Tool definitions and all document edits come from the editor core.

mod files;

use std::io::{self, BufRead, Read, Write};

use serde_json::{Value, json};
use vbie_editor_core::{
    Editor,
    tools::{ToolResult, call_tool, is_reference_tool, tool_definitions},
};

use crate::Failure;
use files::{FileError, Files, bound_document};

const LINE_BYTES: usize = 1024 * 1024;
const RESULT_BYTES: usize = 8 * 1024 * 1024;
const BATCH_ITEMS: usize = 8;
const VERSION: &str = "2025-03-26";

#[derive(PartialEq)]
enum State {
    New,
    Initializing,
    Ready,
}

struct Session<'a> {
    editor: Editor,
    files: Files<'a>,
    state: State,
    definitions: Vec<Value>,
}

fn rpc_error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn tool_text(text: String, failed: bool) -> Value {
    json!({"content":[{"type":"text","text":text}],"isError":failed})
}

fn render_fits(name: &str, args: &Value) -> bool {
    let count = if name == "render_strip" {
        args["count"].as_u64().unwrap_or(0)
    } else {
        1
    };
    let width = args["width"].as_u64().unwrap_or(0);
    let height = args["height"].as_u64().unwrap_or(0);
    if !(1..=16).contains(&count) || !(1..=8192).contains(&width) || !(1..=8192).contains(&height) {
        return false;
    }
    let total = width * count + count - 1;
    total <= 8192 && total * height <= 1024 * 1024
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for bytes in bytes.chunks(3) {
        let a = bytes[0];
        let b = bytes.get(1).copied().unwrap_or(0);
        let c = bytes.get(2).copied().unwrap_or(0);
        out.push(TABLE[(a >> 2) as usize] as char);
        out.push(TABLE[((a & 3) << 4 | b >> 4) as usize] as char);
        out.push(if bytes.len() > 1 {
            TABLE[((b & 15) << 2 | c >> 6) as usize] as char
        } else {
            '='
        });
        out.push(if bytes.len() > 2 {
            TABLE[(c & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[derive(Default)]
struct ResultBuffer(Vec<u8>);

impl Write for ResultBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > RESULT_BYTES - self.0.len() {
            return Err(io::Error::other("tool result exceeds 8 MiB"));
        }
        self.0.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn tool_json(value: &Value) -> Value {
    let mut out = ResultBuffer::default();
    if let Err(error) = serde_json::to_writer(&mut out, value) {
        return tool_text(error.to_string(), true);
    }
    match String::from_utf8(out.0) {
        Ok(text) => tool_text(text, false),
        Err(error) => tool_text(error.to_string(), true),
    }
}

// Unlike inline commands, Duplicate can copy much more data than the request supplies.
// One copy can at most double the already bounded document before the commit check.
fn bounded_copies(commands: &Value, copied: &mut bool) -> bool {
    commands.as_array().is_none_or(|commands| {
        commands.iter().all(|command| match command["op"].as_str() {
            Some("duplicate") => !std::mem::replace(copied, true),
            Some("keyed") => bounded_copies(&command["commands"], copied),
            _ => true,
        })
    })
}

impl Session<'_> {
    fn invoke(&mut self, name: &str, args: &Value) -> Result<ToolResult, FileError> {
        if matches!(
            name,
            "get_document_summary"
                | "get_selection"
                | "query_nodes"
                | "get_animation"
                | "get_state_machines"
                | "get_rig"
                | "validate"
                | "perf_report"
                | "render_frame"
                | "render_strip"
                | "verify_motion"
        ) {
            return Ok(call_tool(&mut self.editor, name, args, &[])?);
        }
        self.editor.begin()?;
        match call_tool(&mut self.editor, name, args, &[])
            .map_err(FileError::from)
            .and_then(|value| {
                bound_document(&self.editor)?;
                Ok(value)
            }) {
            Ok(value) => {
                self.editor.commit()?;
                self.editor.clear_history()?;
                Ok(value)
            }
            Err(error) => {
                self.editor.rollback()?;
                Err(error)
            }
        }
    }

    fn call(&mut self, id: &Value, params: &Value) -> Result<Value, Value> {
        let Some(name) = params["name"].as_str().filter(|s| s.len() <= 128) else {
            return Err(rpc_error(id, -32602, "Invalid tool name"));
        };
        let empty = json!({});
        let args = params.get("arguments").unwrap_or(&empty);
        let Some(arguments) = args.as_object() else {
            return Err(rpc_error(id, -32602, "Expected an arguments object"));
        };
        if self.files.has_tool(name) {
            if !arguments.is_empty() {
                return Err(rpc_error(id, -32602, "File tools take no arguments"));
            }
            return Ok(match self.files.call(name, &mut self.editor) {
                Ok(result) => tool_json(&result),
                Err(error) => tool_text(error.to_string(), true),
            });
        }
        if !self.definitions.iter().any(|tool| tool["name"] == name) {
            return Err(rpc_error(id, -32602, "Unknown tool"));
        }
        if matches!(name, "render_frame" | "render_strip") && !render_fits(name, args) {
            return Ok(tool_text(
                "Render exceeds the 1,048,576 pixel budget or has invalid dimensions".into(),
                true,
            ));
        }
        if name == "apply_commands" && !bounded_copies(&args["commands"], &mut false) {
            return Ok(tool_text(
                "Each MCP tool call may contain at most one duplicate command".into(),
                true,
            ));
        }
        Ok(match self.invoke(name, args) {
            Ok(ToolResult::Json(data)) => tool_json(&data),
            Ok(ToolResult::Png(bytes)) => {
                json!({"content":[{"type":"image","mimeType":"image/png","data":base64(&bytes)}]})
            }
            Err(error) => tool_text(error.to_string(), true),
        })
    }

    fn request(&mut self, msg: &Value, batched: bool) -> Option<Value> {
        let bad = || Some(rpc_error(&Value::Null, -32600, "Invalid request"));
        let Some(method) = msg["method"].as_str() else {
            return bad();
        };
        if msg["jsonrpc"] != "2.0" {
            return bad();
        }
        let valid_params = msg.get("params").is_none_or(Value::is_object);
        let Some(id) = msg.get("id") else {
            if valid_params
                && method == "notifications/initialized"
                && self.state == State::Initializing
            {
                self.state = State::Ready;
            }
            return None;
        };
        if !(id.is_string() || id.is_i64() || id.is_u64()) {
            return bad();
        }
        let params = &msg["params"];
        if !valid_params {
            return Some(rpc_error(id, -32602, "Expected a params object"));
        }
        let result = match method {
            "ping" => json!({}),
            "initialize" if !batched && self.state == State::New => {
                let Some(version) = params["protocolVersion"].as_str() else {
                    return Some(rpc_error(id, -32602, "Expected protocolVersion"));
                };
                self.state = State::Initializing;
                json!({"protocolVersion":if version == "2024-11-05" { version } else { VERSION },
                    "capabilities":{"tools":{}}, "serverInfo":{"name":"vbie","version":env!("CARGO_PKG_VERSION")},
                    "instructions":"Use one request per line. Renders allow up to 1,048,576 pixels including strip dividers."})
            }
            "initialize" => return Some(rpc_error(id, -32600, "Unexpected initialize request")),
            _ if self.state != State::Ready => {
                return Some(rpc_error(id, -32002, "Server not initialized"));
            }
            "tools/list" => json!({"tools": self.definitions}),
            "tools/call" => match self.call(id, params) {
                Ok(value) => value,
                Err(error) => return Some(error),
            },
            _ => return Some(rpc_error(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }

    fn dispatch(&mut self, input: &[u8]) -> Option<Value> {
        match serde_json::from_slice::<Value>(input) {
            Err(_) => Some(rpc_error(&Value::Null, -32700, "Parse error")),
            Ok(Value::Array(batch)) if batch.is_empty() || batch.len() > BATCH_ITEMS => Some(
                rpc_error(&Value::Null, -32600, "Expected a batch of 1 to 8 messages"),
            ),
            Ok(Value::Array(batch)) => {
                let results: Vec<_> = batch
                    .iter()
                    .filter_map(|item| self.request(item, true))
                    .collect();
                (!results.is_empty()).then_some(Value::Array(results))
            }
            Ok(message) => self.request(&message, false),
        }
    }
}

fn serve(
    mut session: Session<'_>,
    mut input: impl BufRead,
    mut output: impl Write,
) -> io::Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        if (&mut input)
            .take(LINE_BYTES as u64 + 2)
            .read_until(b'\n', &mut line)?
            == 0
        {
            return Ok(());
        }
        let complete = line.ends_with(b"\n");
        let len = line.strip_suffix(b"\n").unwrap_or(&line);
        let oversized = len.strip_suffix(b"\r").unwrap_or(len).len() > LINE_BYTES;
        let response = if oversized {
            Some(rpc_error(&Value::Null, -32600, "Request exceeds 1 MiB"))
        } else if complete {
            session.dispatch(&line)
        } else {
            return Ok(());
        };
        if let Some(response) = response {
            serde_json::to_writer(&mut output, &response)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
        // Close instead of waiting for the remainder of an unbounded line.
        if oversized {
            return Ok(());
        }
    }
}

pub(super) fn run(args: &[&str]) -> Result<(), Failure> {
    let files = Files::parse(args)?;
    let editor = files.open()?.unwrap_or_default();
    let Value::Array(mut definitions) = tool_definitions() else {
        return Err(Failure::Error(
            "expected an array of shared tool definitions".into(),
        ));
    };
    definitions.retain(|tool| !tool["name"].as_str().is_some_and(is_reference_tool));
    definitions.extend(files.tools());
    match serve(
        Session {
            editor,
            files,
            state: State::New,
            definitions,
        },
        io::stdin().lock(),
        io::stdout().lock(),
    ) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => Ok(result?),
    }
}
