//! Fork: `send_file`, the agent hands a file to the user. The chat shows it as
//! a card with a download / share button (and a picture preview), which is
//! how a phone gets files off the computer.
//!
//! A file inside the work folder is sent where it is. A file elsewhere (when
//! the folder lock allows reading it) is copied into `<work folder>/.sent/`
//! first, because the download route only serves the work folder.
//!
//! The result's first line is `SENT_FILE {json}` for the web UI's card.

use crate::args::Args;
use crate::{Tool, ToolContext, ToolError, ToolOutput, ToolResult};
use async_trait::async_trait;
use serde_json::{json, Value};

const MAX_BYTES: u64 = 200 * 1024 * 1024;

pub struct SendFileTool;

#[async_trait]
impl Tool for SendFileTool {
    fn name(&self) -> &str {
        "send_file"
    }

    fn definition(&self) -> Value {
        json!({"type": "function", "function": {
            "name": "send_file",
            "description": "Send a file to the user: it appears in the chat as a card they can open, download or share (on a phone too). Use it whenever the user asks for a file, or when you made a file (report, image, archive, build output) they will want. Paths are relative to the work folder or absolute. Max 200 MB; zip a folder first.",
            "parameters": {"type": "object", "properties": {
                "path": {"type": "string", "description": "The file to send."},
                "note": {"type": "string", "description": "Optional one-line caption."}
            }, "required": ["path"]}
        }})
    }

    async fn run(&self, ctx: &ToolContext, args: Value) -> ToolResult {
        let mut a = Args::new("send_file", &args);
        let path = a.req_str(&["path", "file", "file_path"]);
        let note = a.opt_str(&["note", "caption"]);
        a.finish()?;
        let src = ctx.denied.validate_read_path(&path)?;
        let meta = std::fs::metadata(&src).map_err(|_| ToolError::Execution(format!("No such file: {path}")))?;
        if !meta.is_file() {
            return Err(ToolError::Execution(format!("Not a file: {path} (zip a folder first)")));
        }
        if meta.len() > MAX_BYTES {
            return Err(ToolError::Execution(format!("{path} is {} MB; the limit is 200 MB", meta.len() / 1_048_576)));
        }
        let root = crate::denied::resolve(&ctx.workspace_root());
        let rel = match src.strip_prefix(&root) {
            Ok(r) => r.to_path_buf(),
            Err(_) => {
                let name = src.file_name().ok_or_else(|| ToolError::Execution(format!("Bad file name: {path}")))?;
                let dir = root.join(".sent");
                std::fs::create_dir_all(&dir).map_err(|e| ToolError::Execution(format!("Could not create {}: {e}", dir.display())))?;
                std::fs::copy(&src, dir.join(name)).map_err(|e| ToolError::Execution(format!("Could not copy {path}: {e}")))?;
                std::path::Path::new(".sent").join(name)
            }
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let name = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let card = json!({"path": rel, "name": name, "size": meta.len(), "note": note});
        Ok(ToolOutput::text(format!("SENT_FILE {card}\nSent {name} ({} KB) to the user as a download card.", meta.len().div_ceil(1024))))
    }
}
