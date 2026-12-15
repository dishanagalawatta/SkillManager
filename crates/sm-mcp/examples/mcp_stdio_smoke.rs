//! Manual stdio smoke harness for the MCP server (no binary in this crate;
//! `sm-app` wires `--mcp` in production — see `McpServer::run_stdio_blocking`).
//!
//! Runs the real stdio server over an in-memory store seeded with one
//! project + one skill row. Pass `--mcp-allow-write` to enable write tools
//! (mirrors the `sm-app` flag); by default writes are refused.
//!
//! Smoke command (from the workspace root):
//!
//! ```sh
//! printf '%s\n%s\n%s\n%s\n' \
//!   '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"smoke","version":"0.1"}}}' \
//!   '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
//!   '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}' \
//!   '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"skills_search","arguments":{"query":"alpha"}}}' \
//!   | cargo run -q -p sm-mcp --example mcp_stdio_smoke
//! ```

use sm_domain::{Project, ProjectId, ProjectRepo, SkillRepo, SkillUpsert};
use sm_mcp::McpServer;
use sm_store::Store;
use std::path::PathBuf;
use std::sync::Arc;

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let allow_write = std::env::args().any(|a| a == "--mcp-allow-write");
    let store = Arc::new(Store::open_in_memory()?);
    store.insert_project(&Project {
        id: ProjectId::new(),
        name: "smoke-project".to_string(),
        path: PathBuf::from("/tmp/smoke-project"),
        alias: None,
    })?;
    store.upsert_skill(&SkillUpsert {
        canonical_path: PathBuf::from("/tmp/smoke-library/alpha-skill/SKILL.md"),
        name: "alpha-skill".to_string(),
        description: "Alpha skill (stdio smoke seed).".to_string(),
        project_id: None,
        version: None,
        tags: Vec::new(),
        category: String::new(),
        body_text: "# Alpha\n".to_string(),
    })?;
    McpServer::run_stdio_blocking(store, allow_write)
}
