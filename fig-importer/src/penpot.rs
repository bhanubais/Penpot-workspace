use std::time::Duration;

use axum::http::{HeaderMap, StatusCode, header};
use reqwest::{Client, multipart};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const DEFAULT_BACKEND_URL: &str = "http://penpot-backend:6060";
const MAX_PENPOT_NAME_CHARS: usize = 250;

/// Credentials forwarded from the browser session or explicit API token header.
#[derive(Clone, Debug)]
pub struct PenpotAuth {
    cookie: Option<String>,
    authorization: Option<String>,
    x_client: String,
}

impl PenpotAuth {
    /// Extracts Penpot session cookies or token headers from an incoming request.
    pub fn from_headers(headers: &HeaderMap) -> Result<Self, PenpotError> {
        let cookie = header_str(headers, header::COOKIE);
        let authorization = header_str(headers, header::AUTHORIZATION);

        if cookie.is_none() && authorization.is_none() {
            return Err(PenpotError::new(
                StatusCode::UNAUTHORIZED,
                "missing Penpot session cookie or Authorization header; sign in to Penpot first",
            ));
        }

        // Preserve x-client if supplied, defaulting cleanly if Penpot enforces client-header checks.
        let x_client = headers
            .get("x-client")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("penpot-frontend")
            .to_owned();

        Ok(Self {
            cookie,
            authorization,
            x_client,
        })
    }

    fn apply(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let mut req = req.header("x-client", &self.x_client);
        if let Some(cookie) = &self.cookie {
            req = req.header(reqwest::header::COOKIE, cookie);
        }
        if let Some(auth) = &self.authorization {
            req = req.header(reqwest::header::AUTHORIZATION, auth);
        }
        req
    }
}

/// Typed error preserving upstream Penpot HTTP status codes when meaningful.
#[derive(Debug)]
pub struct PenpotError {
    pub status: StatusCode,
    pub message: String,
}

impl PenpotError {
    pub fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
}

/// Project entry returned to the importer UI for selecting the import destination.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub team_id: String,
    pub team_name: String,
    pub is_default: bool,
    pub is_pinned: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawTeam {
    id: String,
    name: String,
    #[serde(default)]
    permissions: Option<RawPermissions>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPermissions {
    #[serde(default)]
    can_edit: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawProject {
    id: String,
    name: String,
    #[serde(default)]
    is_default: bool,
    #[serde(default)]
    is_pinned: bool,
    #[serde(default)]
    deleted_at: Option<Value>,
}

/// File entry inside a Penpot project so the plugin can list previously imported designs.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSummary {
    pub id: String,
    pub name: String,
    pub project_id: String,
    #[serde(default)]
    pub modified_at: String,
    #[serde(default)]
    pub is_shared: bool,
}

/// Client for Penpot's internal HTTP RPC endpoints (`http://penpot-backend:6060`).
#[derive(Clone)]
pub struct PenpotClient {
    http: Client,
    base_url: String,
}

impl PenpotClient {
    /// Initializes the client using `PENPOT_BACKEND_URL` or the Docker Compose service DNS name.
    pub fn from_env() -> Result<Self, String> {
        let raw_url = std::env::var("PENPOT_BACKEND_URL")
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_BACKEND_URL.to_owned());

        let base_url = raw_url.trim_end_matches('/').to_owned();
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(300))
            .build()
            .map_err(|e| format!("failed to build HTTP client: {e}"))?;

        Ok(Self { http, base_url })
    }

    /// Lists all active projects across teams where the authenticated user can edit files.
    pub async fn list_projects(
        &self,
        auth: &PenpotAuth,
    ) -> Result<Vec<ProjectSummary>, PenpotError> {
        let teams: Vec<RawTeam> = self.post_json(auth, "get-teams", json!({})).await?;
        let mut projects_out = Vec::new();

        for team in teams {
            let can_edit = team.permissions.as_ref().is_none_or(|p| p.can_edit);
            if !can_edit {
                continue;
            }

            let team_projects: Vec<RawProject> = self
                .post_json(auth, "get-projects", json!({ "teamId": team.id }))
                .await?;

            for project in team_projects {
                if project.deleted_at.is_some() {
                    continue;
                }
                projects_out.push(ProjectSummary {
                    id: project.id,
                    name: project.name,
                    team_id: team.id.clone(),
                    team_name: team.name.clone(),
                    is_default: project.is_default,
                    is_pinned: project.is_pinned,
                });
            }
        }

        Ok(projects_out)
    }

    /// Lists files inside a specific Penpot project, sorted newest-modified first.
    pub async fn list_project_files(
        &self,
        auth: &PenpotAuth,
        project_id: &str,
    ) -> Result<Vec<FileSummary>, PenpotError> {
        let mut files: Vec<FileSummary> = self
            .post_json(auth, "get-project-files", json!({ "projectId": project_id }))
            .await?;
        files.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
        Ok(files)
    }

    /// Uploads a validated `.penpot` v3 archive to `import-binfile` and extracts imported file IDs.
    pub async fn import_binfile(
        &self,
        auth: &PenpotAuth,
        project_id: &str,
        raw_file_name: &str,
        archive_bytes: Vec<u8>,
    ) -> Result<Vec<String>, PenpotError> {
        let display_name = sanitize_penpot_name(raw_file_name);
        let upload_name = format!("{display_name}.penpot");

        let file_part = multipart::Part::bytes(archive_bytes)
            .file_name(upload_name)
            .mime_str("application/zip")
            .map_err(|e| {
                PenpotError::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("failed to prepare .penpot upload part: {e}"),
                )
            })?;

        // Penpot's multipart form parser turns field names into Clojure keywords verbatim, so
        // `import-binfile` requires kebab-case `project-id`. Omit `version` so Penpot detects v3
        // from the ZIP rather than rejecting a multipart text string against `[:enum 1 3]`.
        let form = multipart::Form::new()
            .text("name", display_name)
            .text("project-id", project_id.to_owned())
            .part("file", file_part);

        let url = format!("{}/api/main/methods/import-binfile", self.base_url);
        let response = auth
            .apply(
                self.http
                    .post(&url)
                    .header(reqwest::header::ACCEPT, "text/event-stream, application/json")
                    .multipart(form),
            )
            .send()
            .await
            .map_err(|e| {
                PenpotError::new(
                    StatusCode::BAD_GATEWAY,
                    format!("failed to reach Penpot backend during import: {e}"),
                )
            })?;

        let status = response.status();
        let body = response.text().await.map_err(|e| {
            PenpotError::new(
                StatusCode::BAD_GATEWAY,
                format!("failed reading Penpot import response: {e}"),
            )
        })?;

        if !status.is_success() {
            return Err(map_upstream_error(status, &body));
        }

        parse_import_sse(&body)
    }

    async fn post_json<T: for<'de> Deserialize<'de>>(
        &self,
        auth: &PenpotAuth,
        method: &str,
        payload: Value,
    ) -> Result<T, PenpotError> {
        let url = format!("{}/api/main/methods/{method}", self.base_url);
        let response = auth
            .apply(
                self.http
                    .post(&url)
                    .header(reqwest::header::ACCEPT, "application/json")
                    .json(&payload),
            )
            .send()
            .await
            .map_err(|e| {
                PenpotError::new(
                    StatusCode::BAD_GATEWAY,
                    format!("failed to reach Penpot backend ({method}): {e}"),
                )
            })?;

        let status = response.status();
        let body = response.text().await.map_err(|e| {
            PenpotError::new(
                StatusCode::BAD_GATEWAY,
                format!("failed reading Penpot response ({method}): {e}"),
            )
        })?;

        if !status.is_success() {
            return Err(map_upstream_error(status, &body));
        }

        serde_json::from_str(&body).map_err(|e| {
            PenpotError::new(
                StatusCode::BAD_GATEWAY,
                format!("unexpected JSON from Penpot ({method}): {e}"),
            )
        })
    }
}

fn header_str(headers: &HeaderMap, name: header::HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Strips `.fig` / `.penpot` suffixes and enforces Penpot's 250-char `import-binfile` limit.
pub fn sanitize_penpot_name(raw_name: &str) -> String {
    let base = raw_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw_name)
        .trim();

    let stripped = strip_suffix_ignore_ascii_case(base, ".fig")
        .or_else(|| strip_suffix_ignore_ascii_case(base, ".penpot"))
        .unwrap_or(base)
        .trim();

    let fallback = if stripped.is_empty() {
        "Untitled"
    } else {
        stripped
    };

    fallback.chars().take(MAX_PENPOT_NAME_CHARS).collect()
}

fn strip_suffix_ignore_ascii_case<'a>(value: &'a str, suffix: &str) -> Option<&'a str> {
    if value.len() >= suffix.len() {
        let split_at = value.len() - suffix.len();
        if value.is_char_boundary(split_at) && value[split_at..].eq_ignore_ascii_case(suffix) {
            return Some(&value[..split_at]);
        }
    }
    None
}

fn map_upstream_error(upstream: reqwest::StatusCode, body: &str) -> PenpotError {
    let status = StatusCode::from_u16(upstream.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let mapped_status = match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND => status,
        _ => StatusCode::BAD_GATEWAY,
    };

    let detail = extract_error_detail(body);
    PenpotError::new(
        mapped_status,
        format!("Penpot rejected request ({}): {detail}", upstream.as_u16()),
    )
}

fn extract_error_detail(body: &str) -> String {
    if let Ok(val) = serde_json::from_str::<Value>(body) {
        if let Some(hint) = val.get("hint").and_then(Value::as_str) {
            return hint.to_owned();
        }
        if let Some(msg) = val.get("message").and_then(Value::as_str) {
            return msg.to_owned();
        }
        if let Some(code) = val.get("code").and_then(Value::as_str) {
            if let Some(explain) = val.get("explain").and_then(Value::as_str) {
                return format!("{code}: {explain}");
            }
            return code.to_owned();
        }
        // Penpot Transit JSON-verbose maps encode keyword keys as `"~:hint"`, `"~:code"`, etc.
        if let Some(hint) = val.get("~:hint").and_then(Value::as_str) {
            return hint.to_owned();
        }
        if let Some(code) = val.get("~:code").and_then(Value::as_str) {
            if let Some(explain) = val.get("~:explain").and_then(Value::as_str) {
                return format!("{code}: {explain}");
            }
            return code.to_owned();
        }
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        "empty response body".to_owned()
    } else {
        trimmed.chars().take(400).collect()
    }
}

/// Parses Penpot's SSE stream from `import-binfile` (`event: end` or `event: error`).
///
/// Penpot encodes SSE event payloads as Transit `:json-verbose`, where UUID values appear
/// as `"~u<uuid>"` strings and errors appear under `event: error`.
pub fn parse_import_sse(body: &str) -> Result<Vec<String>, PenpotError> {
    let mut current_event = String::new();
    let mut data_lines: Vec<&str> = Vec::new();
    let mut file_ids: Option<Vec<String>> = None;

    for raw_line in body.lines().chain(std::iter::once("")) {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            if !data_lines.is_empty() {
                let payload = data_lines.join("\n");
                match current_event.as_str() {
                    "error" => {
                        return Err(PenpotError::new(
                            StatusCode::UNPROCESSABLE_ENTITY,
                            format!("Penpot import failed: {}", extract_error_detail(&payload)),
                        ));
                    }
                    "end" => {
                        let parsed: Value = serde_json::from_str(&payload).map_err(|e| {
                            PenpotError::new(
                                StatusCode::BAD_GATEWAY,
                                format!("invalid Penpot import end payload: {e}"),
                            )
                        })?;
                        let mut ids = Vec::new();
                        collect_uuids(&parsed, &mut ids);
                        file_ids = Some(ids);
                    }
                    _ => {}
                }
                current_event.clear();
                data_lines.clear();
            }
            continue;
        }

        if let Some(ev) = line.strip_prefix("event:") {
            current_event = ev.trim().to_owned();
        } else if let Some(data) = line.strip_prefix("data:") {
            data_lines.push(data.trim_start());
        }
    }

    match file_ids {
        Some(ids) if !ids.is_empty() => Ok(ids),
        Some(_) => Err(PenpotError::new(
            StatusCode::BAD_GATEWAY,
            "Penpot import finished without returning an imported file ID",
        )),
        None => Err(PenpotError::new(
            StatusCode::BAD_GATEWAY,
            format!(
                "Penpot import stream ended unexpectedly: {}",
                extract_error_detail(body)
            ),
        )),
    }
}

fn collect_uuids(val: &Value, out: &mut Vec<String>) {
    match val {
        Value::String(s) => {
            let candidate = s.strip_prefix("~u").unwrap_or(s);
            if looks_like_uuid(candidate) {
                out.push(candidate.to_owned());
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_uuids(item, out);
            }
        }
        Value::Object(map) => {
            for item in map.values() {
                collect_uuids(item, out);
            }
        }
        _ => {}
    }
}

fn looks_like_uuid(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    bytes.iter().enumerate().all(|(idx, b)| match idx {
        8 | 13 | 18 | 23 => *b == b'-',
        _ => b.is_ascii_hexdigit(),
    })
}

#[cfg(test)]
mod tests {
    use super::{parse_import_sse, sanitize_penpot_name};

    #[test]
    fn sanitizes_fig_extension_and_paths() {
        assert_eq!(sanitize_penpot_name("C:\\designs\\Landing Page.FIG"), "Landing Page");
        assert_eq!(sanitize_penpot_name("empty.fig"), "empty");
        assert_eq!(sanitize_penpot_name(".fig"), "Untitled");
    }

    #[test]
    fn parses_transit_verbose_end_event() {
        let sse = "event: progress\ndata: {\"~:section\":\"~:media\"}\n\nevent: end\ndata: [\"~u11111111-2222-3333-4444-555555555555\"]\n\n";
        let ids = parse_import_sse(sse).expect("expected UUIDs");
        assert_eq!(ids, vec!["11111111-2222-3333-4444-555555555555"]);
    }

    #[test]
    fn parses_error_event() {
        let sse = "event: error\ndata: {\"~:hint\":\"permission denied\"}\n\n";
        let err = parse_import_sse(sse).expect_err("expected error");
        assert!(err.message.contains("permission denied"));
    }
}
