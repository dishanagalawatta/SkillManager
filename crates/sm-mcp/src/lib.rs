//! MCP server (`rmcp`, stdio) exposing a clean agent toolset on top of
//! [`sm_store::Store`] and `sm-core` services — headless, no GUI required
//! (sub-plan 05a, spec F10).
//!
//! Two layers:
//!
//! * [`McpService`] — plain async handler methods returning structured DTOs
//!   or a structured [`ToolError`]. This is the testable core and the API
//!   other Rust code should call.
//! * [`McpServer`] — the `rmcp` facade: a `#[tool_router]`-generated
//!   `ServerHandler` that exposes the service methods as MCP tools over
//!   stdio (`rmcp::transport::stdio()`).
//!
//! The integrator wires `--mcp` in `sm-app` (see [`McpServer::serve_stdio`]
//! and [`McpServer::run_stdio_blocking`]); this crate contains no binary.
//! Writes (`skills_copy`) are refused unless the service was built with
//! `allow_write == true` (the `--mcp-allow-write` flag at the CLI layer).
//!
//! Tools: `skills_search`, `skills_get`, `projects_list`, `commands_list`,
//! `tasks_list`, `packages_list`, `screenshot` (read), plus the
//! write-gated `skills_copy` and `tasks_add`. Only store ids cross the
//! wire — never raw paths from the caller — so a copy destination
//! derives from the stored skill/project rows (containment by
//! construction).

use std::sync::Arc;

use base64::Engine;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::schemars::JsonSchema;
use rmcp::{Json, ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sm_core::copier::{CopyError, CopyMode};
use sm_domain::{
    CommandRepo, DomainError, PackageRepo, ProjectId, ProjectRepo, ScreenshotPort, SkillId,
    SkillRepo, TaskRepo,
};
use sm_platform::PortalScreenshot;
use sm_store::Store;

/// Default result cap for `skills_search` when the caller passes no limit.
pub const DEFAULT_SEARCH_LIMIT: u32 = 20;

/// Exact message returned by `skills_copy` when writes are disabled.
pub const WRITES_DISABLED_MESSAGE: &str = "writes disabled: start with --mcp-allow-write";

/// Maximum characters of skill-file content returned by `skills_get`
/// (longer files are truncated with a trailing marker).
pub const SKILL_BODY_MAX_CHARS: usize = 8000;

/// Marker appended when `skills_get` truncates an over-long body.
pub const SKILL_BODY_TRUNCATION_MARKER: &str = "\n…[truncated]";

/// One ranked search hit: the lean identity of a skill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkillHit {
    /// Skill uuid (`SkillId`).
    pub id: String,
    pub name: String,
    pub description: String,
    /// Path of the skill's `SKILL.md` file.
    pub canonical_path: String,
}

/// Full lean inventory row for one skill (`skills_get`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkillDetail {
    /// Skill uuid (`SkillId`).
    pub id: String,
    pub name: String,
    pub description: String,
    /// Path of the skill's `SKILL.md` file.
    pub canonical_path: String,
    /// Owning project uuid (`ProjectId`), when the skill was discovered
    /// under a registered project.
    pub project_id: Option<String>,
    /// File contents at `canonical_path`, capped at
    /// [`SKILL_BODY_MAX_CHARS`] characters (plus
    /// [`SKILL_BODY_TRUNCATION_MARKER`] when truncated). `None` when
    /// the file cannot be read (missing, unreadable, non-UTF-8).
    #[serde(default)]
    pub body: Option<String>,
}

/// One registered project (`projects_list`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectInfo {
    /// Project uuid (`ProjectId`).
    pub id: String,
    pub name: String,
    pub path: String,
    pub alias: Option<String>,
}

/// One command bundle with its ordered skill links (`commands_list`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandInfo {
    /// Command uuid (`CommandId`).
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    /// Linked skill uuids, in stored order.
    pub skill_ids: Vec<String>,
}

/// One project task (`tasks_list`), in stored order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskInfo {
    /// Task uuid (`TaskId`).
    pub id: String,
    /// Project uuid (`ProjectId`).
    pub project_id: String,
    pub title: String,
    pub body: String,
    pub done: bool,
}

/// One installed skill package (`packages_list`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageInfo {
    /// Package uuid (`PackageId`).
    pub id: String,
    pub name: String,
    /// Installed version (short git HEAD at install time), when known.
    pub version: Option<String>,
    pub source_url: String,
    /// Number of skills linked to the package.
    pub skill_count: usize,
}

/// Result of a successful `tasks_add`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreatedTask {
    /// Task uuid (`TaskId`).
    pub id: String,
    pub title: String,
    pub done: bool,
    /// Appended sort position (the project's task count before insert).
    pub sort: i32,
}

/// Result of a successful `skills_copy` deploy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CopyResult {
    pub skill_id: String,
    pub project_id: String,
    /// Destination path that was created:
    /// `<project>/.agents/skills/<skill folder>`.
    pub dest_path: String,
    /// `"copy"` or `"symlink"`, echoed back.
    pub mode: String,
}

/// Structured tool failure: a stable machine-readable `code` plus a concise
/// human-readable `message`. Rendered to MCP clients as a tool error whose
/// structured content is `{"code": ..., "message": ...}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolError {
    pub code: String,
    pub message: String,
}

impl ToolError {
    /// Build an error with an explicit code and message.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    fn invalid_input(message: String) -> Self {
        Self::new("invalid_input", message)
    }

    fn storage_error(message: String) -> Self {
        Self::new("storage_error", message)
    }

    fn writes_disabled() -> Self {
        Self::new("writes_disabled", WRITES_DISABLED_MESSAGE)
    }
}

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ToolError {}

impl From<DomainError> for ToolError {
    fn from(err: DomainError) -> Self {
        let code = match &err {
            DomainError::NotFound { .. } => "not_found",
            DomainError::InvalidInput(_) => "invalid_input",
            DomainError::Conflict(_) => "conflict",
            DomainError::Storage(_) | DomainError::PlatformUnavailable(_) => "storage_error",
        };
        Self::new(code, err.to_string())
    }
}

impl From<CopyError> for ToolError {
    fn from(err: CopyError) -> Self {
        let code = match &err {
            CopyError::DestinationExists(_) => "already_exists",
            CopyError::SourceMissing(_)
            | CopyError::SourceNotDirectory(_)
            | CopyError::SourceHasNoFolderName(_)
            | CopyError::InvalidProject(_) => "invalid_input",
            CopyError::DestinationMissing(_) | CopyError::UnsafeRemovalPath(_) => "copy_failed",
            CopyError::Storage(_) | CopyError::Io(_) => "storage_error",
        };
        Self::new(code, err.to_string())
    }
}

/// Render a [`ToolError`] as an MCP tool-error result carrying
/// `{"code", "message"}` structured content (never a protocol error, so
/// clients always see the message).
impl rmcp::handler::server::tool::IntoCallToolResult for ToolError {
    fn into_call_tool_result(self) -> Result<rmcp::model::CallToolResponse, rmcp::ErrorData> {
        let value = serde_json::to_value(&self).map_err(|e| {
            rmcp::ErrorData::internal_error(format!("serialize tool error: {e}"), None)
        })?;
        Ok(rmcp::model::CallToolResult::structured_error(value).into())
    }
}

/// Parse a caller-supplied uuid string into a domain id newtype. The id
/// types are transparent `Uuid` newtypes, so deserializing the JSON string
/// form yields the id without a direct `uuid` dependency in this crate.
fn parse_id<T: DeserializeOwned>(raw: &str, field: &str) -> Result<T, ToolError> {
    serde_json::from_value(serde_json::Value::String(raw.to_owned()))
        .map_err(|_| ToolError::invalid_input(format!("invalid {field}: {raw}")))
}

/// Read a skill file's contents for `skills_get`: whole file when it
/// fits, else the first [`SKILL_BODY_MAX_CHARS`] characters plus
/// [`SKILL_BODY_TRUNCATION_MARKER`]. Unreadable/non-UTF-8 → `None`.
fn skill_body_excerpt(path: &std::path::Path) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    if content.chars().count() <= SKILL_BODY_MAX_CHARS {
        Some(content)
    } else {
        let mut excerpt: String = content.chars().take(SKILL_BODY_MAX_CHARS).collect();
        excerpt.push_str(SKILL_BODY_TRUNCATION_MARKER);
        Some(excerpt)
    }
}

/// Agent-facing MCP service: the plain handler layer behind the rmcp facade.
#[derive(Clone)]
pub struct McpService {
    pub store: Arc<Store>,
    pub allow_write: bool,
    /// Capture backend for the `screenshot` tool. Defaults to the
    /// portal-backed [`PortalScreenshot`] (see [`McpService::new`]);
    /// tests inject a fake via [`McpService::with_screenshot_port`].
    pub screenshot: Arc<dyn ScreenshotPort>,
}

impl McpService {
    /// Build a service over `store`; `allow_write` gates every write
    /// tool. The `screenshot` tool uses the production portal capture
    /// ([`PortalScreenshot::new`]) — constructing it connects to
    /// nothing; the portal is only engaged per capture call.
    pub fn new(store: Arc<Store>, allow_write: bool) -> Self {
        Self::with_screenshot_port(store, allow_write, Arc::new(PortalScreenshot::new()))
    }

    /// Build a service with an explicit screenshot port (tests, or a
    /// caller that manages its own capture backend).
    pub fn with_screenshot_port(
        store: Arc<Store>,
        allow_write: bool,
        screenshot: Arc<dyn ScreenshotPort>,
    ) -> Self {
        Self {
            store,
            allow_write,
            screenshot,
        }
    }

    /// Ranked skill search over the whole inventory
    /// (`list_skills(None)`; bodies are not loaded at this layer). An
    /// empty/whitespace query lists skills by name. `limit: None` uses
    /// [`DEFAULT_SEARCH_LIMIT`]; `Some(0)` returns no hits.
    pub async fn skills_search(
        &self,
        query: String,
        limit: Option<u32>,
    ) -> Result<Vec<SkillHit>, ToolError> {
        let skills = self.store.list_skills(None)?;
        let hits = sm_core::search_skills(&skills, &query);
        let limit = limit.unwrap_or(DEFAULT_SEARCH_LIMIT) as usize;
        Ok(hits
            .into_iter()
            .take(limit)
            .map(|hit| SkillHit::from(&hit.skill))
            .collect())
    }

    /// Fetch one skill by uuid, including a capped excerpt of the
    /// skill file's contents (`body`: `None` when unreadable — see
    /// [`SkillDetail::body`]).
    pub async fn skills_get(&self, skill_id: String) -> Result<SkillDetail, ToolError> {
        let id: SkillId = parse_id(&skill_id, "skill_id")?;
        let skill = self.store.skill(id)?;
        let body = skill_body_excerpt(&skill.canonical_path);
        Ok(SkillDetail {
            id: skill.id.to_string(),
            name: skill.name,
            description: skill.description,
            canonical_path: skill.canonical_path.display().to_string(),
            project_id: skill.project_id.map(|p| p.to_string()),
            body,
        })
    }

    /// List every registered project.
    pub async fn projects_list(&self) -> Result<Vec<ProjectInfo>, ToolError> {
        let projects = self.store.list_projects()?;
        Ok(projects
            .into_iter()
            .map(|p| ProjectInfo {
                id: p.id.to_string(),
                name: p.name,
                path: p.path.display().to_string(),
                alias: p.alias,
            })
            .collect())
    }

    /// List every command bundle with its ordered skill ids.
    pub async fn commands_list(&self) -> Result<Vec<CommandInfo>, ToolError> {
        let commands = self.store.list_commands()?;
        let mut out = Vec::with_capacity(commands.len());
        for command in commands {
            let skill_ids = self
                .store
                .command_skills(command.id)?
                .into_iter()
                .map(|id| id.to_string())
                .collect();
            out.push(CommandInfo {
                id: command.id.to_string(),
                name: command.name,
                icon: command.icon,
                skill_ids,
            });
        }
        Ok(out)
    }

    /// Tasks for one project, in stored order. Unknown project ids are a
    /// `not_found` error (not an empty list) so callers can tell "no such
    /// project" from "project with no tasks".
    pub async fn tasks_list(&self, project_id: String) -> Result<Vec<TaskInfo>, ToolError> {
        let id: ProjectId = parse_id(&project_id, "project_id")?;
        self.store.project(id)?;
        let tasks = self.store.tasks_for_project(id)?;
        Ok(tasks
            .into_iter()
            .map(|t| TaskInfo {
                id: t.id.to_string(),
                project_id: t.project_id.to_string(),
                title: t.title,
                body: t.body,
                done: t.done,
            })
            .collect())
    }

    /// List every installed skill package with its linked-skill count.
    pub async fn packages_list(&self) -> Result<Vec<PackageInfo>, ToolError> {
        let packages = self.store.list_packages()?;
        let mut out = Vec::with_capacity(packages.len());
        for package in packages {
            let skill_count = self.store.package_skills(package.id)?.len();
            out.push(PackageInfo {
                id: package.id.to_string(),
                name: package.name,
                version: package.version,
                source_url: package.source_url,
                skill_count,
            });
        }
        Ok(out)
    }

    /// Append a task to a project.
    ///
    /// WRITE-GATED like `skills_copy`: with `allow_write == false`
    /// this fails with `writes_disabled` before touching anything.
    /// The title is trimmed via `sm_core::tasks::new_task` rules
    /// (empty → `invalid_input`); the new task's `sort` is the
    /// project's current task count, i.e. it appends at the end.
    /// Unknown projects are `not_found` (checked before the title).
    pub async fn tasks_add(
        &self,
        project_id: String,
        title: String,
    ) -> Result<CreatedTask, ToolError> {
        if !self.allow_write {
            return Err(ToolError::writes_disabled());
        }
        let project_id_parsed: ProjectId = parse_id(&project_id, "project_id")?;
        self.store.project(project_id_parsed)?;
        let mut task = sm_core::tasks::new_task(project_id_parsed, &title)
            .map_err(|e| ToolError::invalid_input(e.to_string()))?;
        let existing = self.store.tasks_for_project(project_id_parsed)?;
        task.sort = i32::try_from(existing.len()).unwrap_or(i32::MAX);
        self.store.insert_task(&task)?;
        Ok(CreatedTask {
            id: task.id.to_string(),
            title: task.title,
            done: task.done,
            sort: task.sort,
        })
    }

    /// Capture the full screen as PNG bytes via the screenshot port.
    ///
    /// Read-only in MCP terms and deliberately **not** write-gated:
    /// the portal itself obtains user consent per capture (or via a
    /// prior PermissionStore grant), so gating here would only block
    /// agents from asking. The blocking capture runs on
    /// `spawn_blocking`, off the async executor workers.
    pub async fn screenshot(&self) -> Result<Vec<u8>, ToolError> {
        let port = self.screenshot.clone();
        Ok(tokio::task::spawn_blocking(move || port.capture_full_png())
            .await
            .map_err(|e| ToolError::storage_error(format!("screenshot task failed: {e}")))??)
    }

    /// Deploy a skill into a project (`<project>/.agents/skills/<folder>`).
    ///
    /// WRITE-GATED: with `allow_write == false` this fails with code
    /// `writes_disabled` and message [`WRITES_DISABLED_MESSAGE`] before
    /// touching anything. `mode` is `"copy"` or `"symlink"`. Only ids are
    /// accepted; the source directory is the stored skill's parent folder
    /// and the destination comes from the stored project path.
    pub async fn skills_copy(
        &self,
        skill_id: String,
        project_id: String,
        mode: String,
    ) -> Result<CopyResult, ToolError> {
        if !self.allow_write {
            return Err(ToolError::writes_disabled());
        }
        let skill_id_parsed: SkillId = parse_id(&skill_id, "skill_id")?;
        let project_id_parsed: ProjectId = parse_id(&project_id, "project_id")?;
        let (copy_mode, mode_name) = match mode.as_str() {
            "copy" => (CopyMode::Copy, "copy"),
            "symlink" => (CopyMode::Symlink, "symlink"),
            other => {
                return Err(ToolError::invalid_input(format!(
                    "invalid mode '{other}': expected \"copy\" or \"symlink\""
                )));
            }
        };
        let skill = self.store.skill(skill_id_parsed)?;
        let project = self.store.project(project_id_parsed)?;
        let source_dir = skill
            .canonical_path
            .parent()
            .ok_or_else(|| {
                ToolError::invalid_input(format!(
                    "skill has no source directory: {}",
                    skill.canonical_path.display()
                ))
            })?
            .to_path_buf();
        let dest_project = project.path.clone();

        // The copier is synchronous filesystem work; keep it off the
        // async executor workers.
        let dest = tokio::task::spawn_blocking(move || {
            sm_core::copier::deploy_skill(&source_dir, &dest_project, copy_mode)
        })
        .await
        .map_err(|e| ToolError::storage_error(format!("deploy task failed: {e}")))??;

        Ok(CopyResult {
            skill_id: skill_id_parsed.to_string(),
            project_id: project_id_parsed.to_string(),
            dest_path: dest.display().to_string(),
            mode: mode_name.to_string(),
        })
    }
}

impl From<&sm_domain::SkillMeta> for SkillHit {
    fn from(skill: &sm_domain::SkillMeta) -> Self {
        Self {
            id: skill.id.to_string(),
            name: skill.name.clone(),
            description: skill.description.clone(),
            canonical_path: skill.canonical_path.display().to_string(),
        }
    }
}

/// `skills_search` tool arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkillsSearchRequest {
    /// Search text; empty lists skills by name. Defaults to empty when
    /// omitted.
    #[serde(default)]
    pub query: String,
    /// Maximum hits to return. Defaults to [`DEFAULT_SEARCH_LIMIT`].
    #[serde(default)]
    pub limit: Option<u32>,
}

/// `skills_get` tool arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkillsGetRequest {
    /// Skill uuid from `skills_search` / `skills_get`.
    pub skill_id: String,
}

/// `tasks_list` tool arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TasksListRequest {
    /// Project uuid from `projects_list`.
    pub project_id: String,
}

/// `tasks_add` tool arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TasksAddRequest {
    /// Project uuid from `projects_list`.
    pub project_id: String,
    /// Task title; trimmed, must be non-empty (`sm_core::tasks` rules).
    pub title: String,
}

fn default_copy_mode() -> String {
    "copy".to_string()
}

/// `skills_copy` tool arguments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SkillsCopyRequest {
    /// Skill uuid from `skills_search` / `skills_get`.
    pub skill_id: String,
    /// Project uuid from `projects_list`.
    pub project_id: String,
    /// `"copy"` (clone the skill folder) or `"symlink"`. Defaults to
    /// `"copy"` when omitted.
    #[serde(default = "default_copy_mode")]
    pub mode: String,
}

/// Empty argument object for the parameterless tools. Using a typed empty
/// request (instead of no arguments) keeps `additionalProperties: false`
/// in the derived schema.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoParams {}

/// The rmcp server facade: exposes [`McpService`] as MCP tools over stdio.
#[derive(Clone)]
pub struct McpServer {
    service: McpService,
    tool_router: ToolRouter<Self>,
}

impl McpServer {
    /// Build a server over `store`; `allow_write` gates write tools.
    /// The `screenshot` tool uses the production portal capture
    /// ([`PortalScreenshot::new`], see [`McpService::new`]).
    pub fn new(store: Arc<Store>, allow_write: bool) -> Self {
        Self::from_service(McpService::new(store, allow_write))
    }

    /// Build a server with an explicit screenshot port (tests, or a
    /// caller wiring its own capture backend). Same write gating as
    /// [`McpServer::new`].
    pub fn with_screenshot_port(
        store: Arc<Store>,
        allow_write: bool,
        screenshot: Arc<dyn ScreenshotPort>,
    ) -> Self {
        Self::from_service(McpService::with_screenshot_port(
            store,
            allow_write,
            screenshot,
        ))
    }

    /// Build a server wrapping an existing [`McpService`].
    pub fn from_service(service: McpService) -> Self {
        Self {
            service,
            tool_router: Self::tool_router(),
        }
    }

    /// The wrapped service (direct handler access without MCP transport).
    pub fn service(&self) -> &McpService {
        &self.service
    }

    /// Serve MCP over stdio until the client disconnects. The caller owns
    /// the async runtime; see [`McpServer::run_stdio_blocking`] for a
    /// runtime-managed convenience wrapper.
    pub async fn serve_stdio(self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let running = self.serve(rmcp::transport::stdio()).await?;
        let _quit = running.waiting().await?;
        Ok(())
    }

    /// Blocking convenience for the `sm-app` `--mcp` dispatch: builds a
    /// multi-thread tokio runtime and serves stdio on it until disconnect.
    pub fn run_stdio_blocking(
        store: Arc<Store>,
        allow_write: bool,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        runtime.block_on(Self::new(store, allow_write).serve_stdio())
    }
}

#[tool_router(router = tool_router)]
impl McpServer {
    /// Search skills by name, description, or path. Empty query lists
    /// skills by name. Returns ranked hits with `id`, `name`,
    /// `description`, and `canonical_path` (the SKILL.md file path).
    #[tool(
        name = "skills_search",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    pub async fn skills_search(
        &self,
        params: Parameters<SkillsSearchRequest>,
    ) -> Result<Json<Vec<SkillHit>>, ToolError> {
        let req = params.0;
        self.service
            .skills_search(req.query, req.limit)
            .await
            .map(Json)
    }

    /// Get one skill by uuid (`id` from `skills_search`), including a
    /// capped excerpt of its file contents (`body`, `null` when the
    /// file is unreadable). Unknown ids are a structured `not_found`
    /// tool error.
    #[tool(
        name = "skills_get",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    pub async fn skills_get(
        &self,
        params: Parameters<SkillsGetRequest>,
    ) -> Result<Json<SkillDetail>, ToolError> {
        self.service.skills_get(params.0.skill_id).await.map(Json)
    }

    /// List registered projects (`id`, `name`, `path`, `alias`).
    #[tool(
        name = "projects_list",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    pub async fn projects_list(
        &self,
        _params: Parameters<NoParams>,
    ) -> Result<Json<Vec<ProjectInfo>>, ToolError> {
        self.service.projects_list().await.map(Json)
    }

    /// List command bundles with their ordered `skill_ids`.
    #[tool(
        name = "commands_list",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    pub async fn commands_list(
        &self,
        _params: Parameters<NoParams>,
    ) -> Result<Json<Vec<CommandInfo>>, ToolError> {
        self.service.commands_list().await.map(Json)
    }

    /// List tasks for a project (`project_id` from `projects_list`), in
    /// stored order. Unknown projects are a structured `not_found` error.
    #[tool(
        name = "tasks_list",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    pub async fn tasks_list(
        &self,
        params: Parameters<TasksListRequest>,
    ) -> Result<Json<Vec<TaskInfo>>, ToolError> {
        self.service.tasks_list(params.0.project_id).await.map(Json)
    }

    /// List installed skill packages (`id`, `name`, `version`,
    /// `source_url`) with each one's linked `skill_count`.
    #[tool(
        name = "packages_list",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    pub async fn packages_list(
        &self,
        _params: Parameters<NoParams>,
    ) -> Result<Json<Vec<PackageInfo>>, ToolError> {
        self.service.packages_list().await.map(Json)
    }

    /// Append a task to a project (`project_id` from `projects_list`).
    /// The title is trimmed and must be non-empty. Returns the created
    /// task (`id`, `title`, `done`, appended `sort`). WRITE-GATED:
    /// refuses with a structured error when writes are disabled
    /// (server not started with `--mcp-allow-write`).
    #[tool(
        name = "tasks_add",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    pub async fn tasks_add(
        &self,
        params: Parameters<TasksAddRequest>,
    ) -> Result<Json<CreatedTask>, ToolError> {
        let req = params.0;
        self.service
            .tasks_add(req.project_id, req.title)
            .await
            .map(Json)
    }

    /// Capture the full screen as a PNG image content block. Read-only
    /// and not write-gated: the screenshot portal itself prompts the
    /// user for consent per capture.
    #[tool(
        name = "screenshot",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    pub async fn screenshot(
        &self,
        _params: Parameters<NoParams>,
    ) -> Result<CallToolResult, ToolError> {
        let png = self.service.screenshot().await?;
        let data = base64::engine::general_purpose::STANDARD.encode(png);
        Ok(CallToolResult::success(vec![ContentBlock::image(
            data,
            "image/png",
        )]))
    }

    /// Deploy a skill into a project under
    /// `<project>/.agents/skills/<skill folder>`. `mode` is `"copy"` or
    /// `"symlink"`. Refuses with a structured error when writes are
    /// disabled (server not started with `--mcp-allow-write`) or when the
    /// destination already exists.
    #[tool(
        name = "skills_copy",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    pub async fn skills_copy(
        &self,
        params: Parameters<SkillsCopyRequest>,
    ) -> Result<Json<CopyResult>, ToolError> {
        let req = params.0;
        self.service
            .skills_copy(req.skill_id, req.project_id, req.mode)
            .await
            .map(Json)
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for McpServer {}

#[cfg(test)]
mod tests {
    use super::*;
    use sm_domain::{
        Command, CommandId, DomainResult, Package, PackageId, Project, SkillUpsert, Task, TaskId,
    };
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// Unique temp subtree per test, removed on drop.
    struct TempTree(PathBuf);

    impl TempTree {
        fn new(label: &str) -> Self {
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let dir = std::env::temp_dir().join(format!(
                "sm-mcp-{label}-{}-{nanos}-{seq}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            TempTree(dir)
        }

        fn root(&self) -> &Path {
            &self.0
        }

        fn write(&self, rel: &str, content: &str) -> PathBuf {
            let path = self.0.join(rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).unwrap();
            }
            std::fs::write(&path, content).unwrap();
            path
        }
    }

    impl Drop for TempTree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct Fixture {
        _tree: TempTree,
        service: McpService,
        skill_id: SkillId,
        project_id: ProjectId,
        project_path: PathBuf,
    }

    fn make_fixture(allow_write: bool) -> Fixture {
        let tree = TempTree::new("fixture");
        let skill_file = tree.write("library/alpha-skill/SKILL.md", "# Alpha\n\nAlpha body.\n");
        let project_path = tree.root().join("project");
        std::fs::create_dir_all(&project_path).unwrap();

        let store = Arc::new(Store::open_in_memory().unwrap());
        let project_id = ProjectId::new();
        store
            .insert_project(&Project {
                id: project_id,
                name: "demo".to_string(),
                path: project_path.clone(),
                alias: Some("demo-alias".to_string()),
            })
            .unwrap();
        let skill_id = store
            .upsert_skill(&SkillUpsert {
                canonical_path: skill_file,
                name: "alpha-skill".to_string(),
                description: "Alpha skill for testing.".to_string(),
                project_id: None,
                version: None,
                tags: Vec::new(),
                category: String::new(),
                body_text: "# Alpha\n".to_string(),
            })
            .unwrap();

        Fixture {
            _tree: tree,
            service: McpService::new(store, allow_write),
            skill_id,
            project_id,
            project_path,
        }
    }

    #[tokio::test]
    async fn search_get_and_projects_happy_path() {
        let fx = make_fixture(true);
        let svc = &fx.service;

        let hits = svc.skills_search("alpha".to_string(), None).await.unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, fx.skill_id.to_string());
        assert_eq!(hits[0].name, "alpha-skill");
        assert_eq!(hits[0].description, "Alpha skill for testing.");
        assert!(
            hits[0]
                .canonical_path
                .ends_with("library/alpha-skill/SKILL.md")
        );

        // Empty query lists by name, capped by limit.
        let first = svc.skills_search(String::new(), Some(1)).await.unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].name, "alpha-skill");
        let none = svc.skills_search(String::new(), Some(0)).await.unwrap();
        assert!(none.is_empty());

        let detail = svc.skills_get(fx.skill_id.to_string()).await.unwrap();
        assert_eq!(detail.id, fx.skill_id.to_string());
        assert_eq!(detail.name, "alpha-skill");
        assert_eq!(detail.project_id, None);
        // Body excerpt: the fixture SKILL.md contents verbatim.
        assert_eq!(detail.body.as_deref(), Some("# Alpha\n\nAlpha body.\n"));

        let projects = svc.projects_list().await.unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].id, fx.project_id.to_string());
        assert_eq!(projects[0].name, "demo");
        assert_eq!(projects[0].path, fx.project_path.display().to_string());
        assert_eq!(projects[0].alias.as_deref(), Some("demo-alias"));
    }

    #[tokio::test]
    async fn commands_and_tasks_list() {
        let fx = make_fixture(true);
        let svc = &fx.service;

        let command = Command {
            id: CommandId::new(),
            name: "daily".to_string(),
            icon: Some("bolt".to_string()),
        };
        svc.store.insert_command(&command).unwrap();
        svc.store
            .set_command_skills(command.id, &[fx.skill_id])
            .unwrap();
        let commands = svc.commands_list().await.unwrap();
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].id, command.id.to_string());
        assert_eq!(commands[0].name, "daily");
        assert_eq!(commands[0].icon.as_deref(), Some("bolt"));
        assert_eq!(commands[0].skill_ids, [fx.skill_id.to_string()]);

        for (index, title) in ["first", "second"].into_iter().enumerate() {
            svc.store
                .insert_task(&Task {
                    id: TaskId::new(),
                    project_id: fx.project_id,
                    title: title.to_string(),
                    body: format!("body of {title}"),
                    done: title == "second",
                    sort: index as i32,
                })
                .unwrap();
        }
        let tasks = svc.tasks_list(fx.project_id.to_string()).await.unwrap();
        let titles: Vec<&str> = tasks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["first", "second"]);
        assert!(!tasks[0].done && tasks[1].done);
        assert_eq!(tasks[0].project_id, fx.project_id.to_string());
    }

    #[tokio::test]
    async fn write_gate_blocks_copy_and_creates_nothing() {
        let fx = make_fixture(false);
        let err = fx
            .service
            .skills_copy(
                fx.skill_id.to_string(),
                fx.project_id.to_string(),
                "copy".to_string(),
            )
            .await
            .unwrap_err();
        assert_eq!(err.code, "writes_disabled");
        assert_eq!(err.message, WRITES_DISABLED_MESSAGE);
        assert_eq!(err.message, "writes disabled: start with --mcp-allow-write");
        assert!(
            fx.project_path.join(".agents").symlink_metadata().is_err(),
            "gated copy must not create anything on disk"
        );
    }

    #[tokio::test]
    async fn copy_deploys_then_second_copy_errors() {
        let fx = make_fixture(true);
        let svc = &fx.service;

        let result = svc
            .skills_copy(
                fx.skill_id.to_string(),
                fx.project_id.to_string(),
                "copy".to_string(),
            )
            .await
            .unwrap();
        let expected_dest = fx.project_path.join(".agents/skills/alpha-skill");
        assert_eq!(result.dest_path, expected_dest.display().to_string());
        assert_eq!(result.mode, "copy");
        assert_eq!(result.skill_id, fx.skill_id.to_string());
        assert_eq!(
            std::fs::read_to_string(expected_dest.join("SKILL.md")).unwrap(),
            "# Alpha\n\nAlpha body.\n"
        );

        // Second copy (either mode) is a structured refusal, not a merge.
        for mode in ["copy", "symlink"] {
            let err = svc
                .skills_copy(
                    fx.skill_id.to_string(),
                    fx.project_id.to_string(),
                    mode.to_string(),
                )
                .await
                .unwrap_err();
            assert_eq!(err.code, "already_exists", "mode {mode}: {err}");
            assert!(err.message.contains("destination already exists"), "{err}");
        }
    }

    #[tokio::test]
    async fn symlink_copy_creates_link() {
        let fx = make_fixture(true);
        let result = fx
            .service
            .skills_copy(
                fx.skill_id.to_string(),
                fx.project_id.to_string(),
                "symlink".to_string(),
            )
            .await
            .unwrap();
        assert_eq!(result.mode, "symlink");
        let dest = PathBuf::from(&result.dest_path);
        assert!(dest.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(
            std::fs::read_to_string(dest.join("SKILL.md")).unwrap(),
            "# Alpha\n\nAlpha body.\n"
        );
    }

    #[tokio::test]
    async fn unknown_and_malformed_ids_error_not_panic() {
        let fx = make_fixture(true);
        let svc = &fx.service;
        let ghost_skill = SkillId::new().to_string();
        let ghost_project = ProjectId::new().to_string();

        let err = svc.skills_get(ghost_skill.clone()).await.unwrap_err();
        assert_eq!(err.code, "not_found", "{err}");

        let err = svc.skills_get("not-a-uuid".to_string()).await.unwrap_err();
        assert_eq!(err.code, "invalid_input", "{err}");
        assert!(err.message.contains("invalid skill_id"), "{err}");

        let err = svc
            .skills_copy(
                ghost_skill.clone(),
                fx.project_id.to_string(),
                "copy".to_string(),
            )
            .await
            .unwrap_err();
        assert_eq!(err.code, "not_found", "{err}");

        let err = svc
            .skills_copy(
                fx.skill_id.to_string(),
                ghost_project.clone(),
                "copy".to_string(),
            )
            .await
            .unwrap_err();
        assert_eq!(err.code, "not_found", "{err}");

        let err = svc
            .skills_copy(
                fx.skill_id.to_string(),
                fx.project_id.to_string(),
                "move".to_string(),
            )
            .await
            .unwrap_err();
        assert_eq!(err.code, "invalid_input", "{err}");

        let err = svc.tasks_list(ghost_project).await.unwrap_err();
        assert_eq!(err.code, "not_found", "{err}");

        let err = svc.tasks_list("nope".to_string()).await.unwrap_err();
        assert_eq!(err.code, "invalid_input", "{err}");

        // Nothing was deployed by any of the failing copies.
        assert!(
            fx.project_path.join(".agents").symlink_metadata().is_err(),
            "failed copies must not create anything on disk"
        );
    }

    #[test]
    fn tool_schemas_are_tight() {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let _server = McpServer::new(store, false);

        for (tool_name, schema) in [
            (
                "skills_search",
                &McpServer::skills_search_tool_attr().input_schema,
            ),
            (
                "skills_get",
                &McpServer::skills_get_tool_attr().input_schema,
            ),
            (
                "projects_list",
                &McpServer::projects_list_tool_attr().input_schema,
            ),
            (
                "skills_copy",
                &McpServer::skills_copy_tool_attr().input_schema,
            ),
            (
                "packages_list",
                &McpServer::packages_list_tool_attr().input_schema,
            ),
            ("tasks_add", &McpServer::tasks_add_tool_attr().input_schema),
            (
                "screenshot",
                &McpServer::screenshot_tool_attr().input_schema,
            ),
        ] {
            assert_eq!(
                schema.get("additionalProperties"),
                Some(&serde_json::json!(false)),
                "{tool_name} schema must forbid additional properties: {schema:?}"
            );
        }

        let search = McpServer::skills_search_tool_attr();
        assert_eq!(search.name.as_ref(), "skills_search");
        let props = search.input_schema.get("properties").unwrap();
        assert!(props.get("query").is_some(), "query in schema: {props}");
        assert!(props.get("limit").is_some(), "limit in schema: {props}");
    }

    fn args(value: serde_json::Value) -> rmcp::model::JsonObject {
        value.as_object().expect("arguments object").clone()
    }

    /// Scripted screenshot port: returns fixed PNG bytes or fails.
    struct FakeScreenshotPort {
        result: Result<Vec<u8>, String>,
    }

    impl ScreenshotPort for FakeScreenshotPort {
        fn capture_full_png(&self) -> DomainResult<Vec<u8>> {
            match &self.result {
                Ok(bytes) => Ok(bytes.clone()),
                Err(message) => Err(DomainError::PlatformUnavailable(message.clone())),
            }
        }
    }

    #[tokio::test]
    async fn packages_list_empty_then_seeded() {
        let fx = make_fixture(true);
        let svc = &fx.service;

        // No packages installed yet.
        assert!(svc.packages_list().await.unwrap().is_empty());

        let package = Package {
            id: PackageId::new(),
            name: "kit".to_string(),
            source_url: "https://example.invalid/kit.git".to_string(),
            version: Some("abc1234".to_string()),
        };
        svc.store.insert_package(&package).unwrap();

        let listed = svc.packages_list().await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, package.id.to_string());
        assert_eq!(listed[0].name, "kit");
        assert_eq!(listed[0].version.as_deref(), Some("abc1234"));
        assert_eq!(listed[0].source_url, "https://example.invalid/kit.git");
        assert_eq!(listed[0].skill_count, 0);

        svc.store
            .set_package_skills(package.id, &[fx.skill_id])
            .unwrap();
        let listed = svc.packages_list().await.unwrap();
        assert_eq!(listed[0].skill_count, 1);
    }

    #[tokio::test]
    async fn tasks_add_gate_append_and_persistence() {
        // Gate off: refused, nothing created.
        let fx_off = make_fixture(false);
        let err = fx_off
            .service
            .tasks_add(fx_off.project_id.to_string(), "Nope".to_string())
            .await
            .unwrap_err();
        assert_eq!(err.code, "writes_disabled");
        assert_eq!(err.message, WRITES_DISABLED_MESSAGE);
        assert!(
            fx_off
                .service
                .store
                .tasks_for_project(fx_off.project_id)
                .unwrap()
                .is_empty(),
            "gated tasks_add must not create anything"
        );

        // Gate on: appends with sort = current count, title trimmed.
        let fx = make_fixture(true);
        let svc = &fx.service;
        let first = svc
            .tasks_add(fx.project_id.to_string(), "  First task  ".to_string())
            .await
            .unwrap();
        assert_eq!(first.title, "First task");
        assert!(!first.done);
        assert_eq!(first.sort, 0);

        let second = svc
            .tasks_add(fx.project_id.to_string(), "Second task".to_string())
            .await
            .unwrap();
        assert_eq!(second.sort, 1);

        // Persisted, read back through the repo in stored order.
        let persisted = svc.store.tasks_for_project(fx.project_id).unwrap();
        assert_eq!(persisted.len(), 2);
        assert_eq!(persisted[0].id.to_string(), first.id);
        assert_eq!(persisted[0].title, "First task");
        assert_eq!(persisted[1].id.to_string(), second.id);
        assert_eq!(persisted[1].sort, 1);
        let listed = svc.tasks_list(fx.project_id.to_string()).await.unwrap();
        assert_eq!(listed.len(), 2);

        // Unknown project and empty title are structured errors.
        let err = svc
            .tasks_add(ProjectId::new().to_string(), "Ghost".to_string())
            .await
            .unwrap_err();
        assert_eq!(err.code, "not_found", "{err}");

        let err = svc
            .tasks_add(fx.project_id.to_string(), "   ".to_string())
            .await
            .unwrap_err();
        assert_eq!(err.code, "invalid_input", "{err}");

        // Neither failure created a task.
        assert_eq!(svc.store.tasks_for_project(fx.project_id).unwrap().len(), 2);
    }

    #[tokio::test]
    async fn screenshot_service_and_facade_use_fake_port() {
        let fx = make_fixture(true);
        let png = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];

        let svc = McpService::with_screenshot_port(
            fx.service.store.clone(),
            true,
            Arc::new(FakeScreenshotPort {
                result: Ok(png.clone()),
            }),
        );
        assert_eq!(svc.screenshot().await.unwrap(), png);

        // Facade encodes the bytes as a base64 PNG image content block.
        let server = McpServer::with_screenshot_port(
            fx.service.store.clone(),
            true,
            Arc::new(FakeScreenshotPort {
                result: Ok(png.clone()),
            }),
        );
        let result = server.screenshot(Parameters(NoParams {})).await.unwrap();
        assert_eq!(result.is_error, Some(false));
        let image = result.content[0].as_image().expect("image content block");
        assert_eq!(image.mime_type, "image/png");
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(&image.data)
            .unwrap();
        assert_eq!(decoded, png);
    }

    #[tokio::test]
    async fn screenshot_port_failure_is_tool_error() {
        let fx = make_fixture(true);
        let svc = McpService::with_screenshot_port(
            fx.service.store.clone(),
            true,
            Arc::new(FakeScreenshotPort {
                result: Err("fake portal unavailable".to_string()),
            }),
        );

        let err = svc.screenshot().await.unwrap_err();

        assert_eq!(err.code, "storage_error", "{err}");
        assert!(err.message.contains("fake portal unavailable"), "{err}");
    }

    #[tokio::test]
    async fn skills_get_body_truncates_and_unreadable_is_none() {
        let fx = make_fixture(true);
        let svc = &fx.service;

        // Over-long file: capped at SKILL_BODY_MAX_CHARS + marker.
        let long_body = "x".repeat(SKILL_BODY_MAX_CHARS + 500);
        let long_file = fx._tree.write("library/long-skill/SKILL.md", &long_body);
        let long_id = svc
            .store
            .upsert_skill(&SkillUpsert {
                canonical_path: long_file,
                name: "long-skill".to_string(),
                description: "Long body skill.".to_string(),
                project_id: None,
                version: None,
                tags: Vec::new(),
                category: String::new(),
                body_text: String::new(),
            })
            .unwrap();
        let detail = svc.skills_get(long_id.to_string()).await.unwrap();
        let body = detail.body.expect("long file is readable");
        assert!(body.ends_with(SKILL_BODY_TRUNCATION_MARKER), "{body:.40}…");
        assert_eq!(
            body.chars().count(),
            SKILL_BODY_MAX_CHARS + SKILL_BODY_TRUNCATION_MARKER.chars().count()
        );
        assert!(body.starts_with(&"x".repeat(64)));

        // Skill row whose file is gone: body is None, row still served.
        let ghost_id = svc
            .store
            .upsert_skill(&SkillUpsert {
                canonical_path: fx._tree.root().join("library/ghost/SKILL.md"),
                name: "ghost-skill".to_string(),
                description: "File deleted.".to_string(),
                project_id: None,
                version: None,
                tags: Vec::new(),
                category: String::new(),
                body_text: String::new(),
            })
            .unwrap();
        let detail = svc.skills_get(ghost_id.to_string()).await.unwrap();
        assert_eq!(detail.body, None);
    }

    #[tokio::test]
    async fn duplex_roundtrip_lists_and_calls_tools() {
        use rmcp::model::CallToolRequestParams;

        let fx = make_fixture(true);
        let skill_id = fx.skill_id.to_string();
        let project_id = fx.project_id.to_string();
        let store = fx.service.store.clone();

        let (server_transport, client_transport) = tokio::io::duplex(4096);
        let server_handle = tokio::spawn(async move {
            let server = McpServer::new(store, false)
                .serve(server_transport)
                .await
                .expect("server serve");
            server.waiting().await.expect("server waiting");
        });

        let timeout = std::time::Duration::from_secs(10);
        let client = ().serve(client_transport).await.expect("client serve");

        let tools = tokio::time::timeout(timeout, client.peer().list_all_tools())
            .await
            .expect("list_all_tools timed out")
            .expect("list tools");
        let mut names: Vec<String> = tools.iter().map(|t| t.name.to_string()).collect();
        names.sort();
        assert_eq!(
            names,
            [
                "commands_list",
                "packages_list",
                "projects_list",
                "screenshot",
                "skills_copy",
                "skills_get",
                "skills_search",
                "tasks_add",
                "tasks_list",
            ]
        );

        let result = tokio::time::timeout(
            timeout,
            client.call_tool(
                CallToolRequestParams::new("skills_search")
                    .with_arguments(args(serde_json::json!({ "query": "alpha" }))),
            ),
        )
        .await
        .expect("skills_search timed out")
        .expect("call skills_search");
        assert_ne!(result.is_error, Some(true));
        let structured = result.structured_content.expect("structured content");
        assert_eq!(structured[0]["name"], "alpha-skill");
        assert_eq!(structured[0]["id"], skill_id);

        let result = tokio::time::timeout(
            timeout,
            client.call_tool(
                CallToolRequestParams::new("skills_get").with_arguments(args(serde_json::json!({
                    "skill_id": SkillId::new().to_string()
                }))),
            ),
        )
        .await
        .expect("skills_get timed out")
        .expect("call skills_get");
        assert_eq!(result.is_error, Some(true));
        let structured = result.structured_content.expect("error structured content");
        assert_eq!(structured["code"], "not_found");

        // Write gate holds over the wire too (server built allow_write=false).
        let result = tokio::time::timeout(
            timeout,
            client.call_tool(
                CallToolRequestParams::new("skills_copy").with_arguments(args(serde_json::json!({
                    "skill_id": skill_id,
                    "project_id": project_id,
                    "mode": "copy"
                }))),
            ),
        )
        .await
        .expect("skills_copy timed out")
        .expect("call skills_copy");
        assert_eq!(result.is_error, Some(true));
        let structured = result.structured_content.expect("error structured content");
        assert_eq!(structured["code"], "writes_disabled");
        assert_eq!(
            structured["message"],
            "writes disabled: start with --mcp-allow-write"
        );
        assert!(
            fx.project_path.join(".agents").symlink_metadata().is_err(),
            "gated wire copy must not create anything on disk"
        );

        client.cancel().await.expect("client cancel");
        server_handle.await.expect("server task");
    }
}
