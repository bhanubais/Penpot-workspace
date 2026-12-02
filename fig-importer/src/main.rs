mod penpot;

use std::time::Instant;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use conversion_core::ConvertOptions;
use conversion_report::{FileReport, ReportCollector, ValidationState};
use penpot::{FileSummary, PenpotAuth, PenpotClient, ProjectSummary};
use serde::{Deserialize, Serialize};

/// Allow real-world `.fig` uploads (Axum's default multipart limit is 2 MiB).
const MAX_UPLOAD_BYTES: usize = 512 * 1024 * 1024;

#[derive(Clone)]
struct AppState {
    penpot: PenpotClient,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthResponse {
    status: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProjectsResponse {
    ok: bool,
    projects: Vec<ProjectSummary>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FilesQuery {
    project_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FilesResponse {
    ok: bool,
    files: Vec<FileSummary>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConvertResponse {
    ok: bool,
    file_name: String,
    penpot_bytes: usize,
    report: FileReport,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportResponse {
    ok: bool,
    file_id: String,
    file_ids: Vec<String>,
    project_id: String,
    file_name: String,
    penpot_bytes: usize,
    report: FileReport,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorResponse {
    ok: bool,
    error: String,
}

struct FigUpload {
    file_name: String,
    file_bytes: Vec<u8>,
    keep_token_bindings: bool,
    project_id: Option<String>,
}

struct ConvertOutput {
    archive_bytes: Vec<u8>,
    report: FileReport,
}

fn error_response(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        Json(ErrorResponse {
            ok: false,
            error: message.into(),
        }),
    )
        .into_response()
}

#[tokio::main]
async fn main() {
    let penpot = PenpotClient::from_env().expect("failed to configure Penpot backend client");
    let state = AppState { penpot };

    let app = Router::new()
        .route("/fig-importer", get(serve_index))
        .route("/fig-importer/", get(serve_index))
        .route("/fig-importer/index.html", get(serve_index))
        .route("/fig-importer/styles.css", get(serve_styles))
        .route("/fig-importer/app.js", get(serve_app_js))
        .route("/fig-importer/manifest.json", get(serve_manifest))
        .route("/fig-importer/plugin.js", get(serve_plugin_js))
        .route("/fig-importer/icon.svg", get(serve_icon))
        .route("/fig-importer/health", get(health))
        .route("/fig-importer/api/projects", get(projects_handler))
        .route("/fig-importer/api/files", get(files_handler))
        .route("/fig-importer/api/convert", post(convert_handler))
        .route("/fig-importer/api/import", post(import_handler))
        .with_state(state)
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES));

    let addr = "0.0.0.0:3030";
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind fig-importer on 0.0.0.0:3030");
    println!("fig-importer listening on http://{addr}");
    axum::serve(listener, app)
        .await
        .expect("fig-importer HTTP server failed");
}

/// Liveness probe for Docker and Caddy.
async fn health() -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok" })
}

fn static_asset(content_type: &'static str, body: &'static str) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-cache"),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (header::ACCESS_CONTROL_ALLOW_METHODS, "GET, POST, OPTIONS"),
            (header::ACCESS_CONTROL_ALLOW_HEADERS, "Content-Type"),
        ],
        body,
    )
        .into_response()
}

async fn serve_index() -> Response {
    static_asset("text/html; charset=utf-8", include_str!("../static/index.html"))
}

async fn serve_styles() -> Response {
    static_asset("text/css; charset=utf-8", include_str!("../static/styles.css"))
}

async fn serve_app_js() -> Response {
    static_asset("application/javascript; charset=utf-8", include_str!("../static/app.js"))
}

async fn serve_manifest() -> Response {
    static_asset("application/json; charset=utf-8", include_str!("../static/manifest.json"))
}

async fn serve_plugin_js() -> Response {
    static_asset("application/javascript; charset=utf-8", include_str!("../static/plugin.js"))
}

async fn serve_icon() -> Response {
    static_asset("image/svg+xml", include_str!("../static/icon.svg"))
}

/// Lists active Penpot projects the signed-in user can import into.
async fn projects_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let auth = match PenpotAuth::from_headers(&headers) {
        Ok(auth) => auth,
        Err(err) => return error_response(err.status, err.message),
    };

    match state.penpot.list_projects(&auth).await {
        Ok(projects) => (StatusCode::OK, Json(ProjectsResponse { ok: true, projects })).into_response(),
        Err(err) => error_response(err.status, err.message),
    }
}

/// Lists existing Penpot files inside the requested project for quick reopening.
async fn files_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<FilesQuery>,
) -> Response {
    let project_id = query.project_id.trim();
    if project_id.is_empty() {
        return error_response(StatusCode::BAD_REQUEST, "missing query parameter 'projectId'");
    }
    let auth = match PenpotAuth::from_headers(&headers) {
        Ok(auth) => auth,
        Err(err) => return error_response(err.status, err.message),
    };

    match state.penpot.list_project_files(&auth, project_id).await {
        Ok(files) => (StatusCode::OK, Json(FilesResponse { ok: true, files })).into_response(),
        Err(err) => error_response(err.status, err.message),
    }
}

/// Parses a multipart `.fig` upload, converts it to `.penpot` v3, and returns the report.
async fn convert_handler(multipart: Multipart) -> Response {
    let upload = match parse_fig_upload(multipart, false).await {
        Ok(upload) => upload,
        Err(resp) => return resp,
    };

    let file_name = upload.file_name.clone();
    let converted = match run_conversion(upload).await {
        Ok(out) => out,
        Err(resp) => return resp,
    };

    (
        StatusCode::OK,
        Json(ConvertResponse {
            ok: true,
            file_name,
            penpot_bytes: converted.archive_bytes.len(),
            report: converted.report,
        }),
    )
        .into_response()
}

/// Converts a `.fig` upload to `.penpot` v3 and imports it directly into a Penpot project.
async fn import_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    multipart: Multipart,
) -> Response {
    // Reject unauthenticated callers before spending CPU decoding `.fig` geometry.
    let auth = match PenpotAuth::from_headers(&headers) {
        Ok(auth) => auth,
        Err(err) => return error_response(err.status, err.message),
    };

    let upload = match parse_fig_upload(multipart, true).await {
        Ok(upload) => upload,
        Err(resp) => return resp,
    };

    let project_id = upload.project_id.clone().unwrap_or_default();
    let file_name = upload.file_name.clone();
    let converted = match run_conversion(upload).await {
        Ok(out) => out,
        Err(resp) => return resp,
    };
    let penpot_bytes = converted.archive_bytes.len();

    match state
        .penpot
        .import_binfile(&auth, &project_id, &file_name, converted.archive_bytes)
        .await
    {
        Ok(file_ids) => {
            let file_id = file_ids[0].clone();
            (
                StatusCode::OK,
                Json(ImportResponse {
                    ok: true,
                    file_id,
                    file_ids,
                    project_id,
                    file_name,
                    penpot_bytes,
                    report: converted.report,
                }),
            )
                .into_response()
        }
        Err(err) => error_response(err.status, err.message),
    }
}

async fn parse_fig_upload(
    mut multipart: Multipart,
    require_project_id: bool,
) -> Result<FigUpload, Response> {
    let mut uploaded_name: Option<String> = None;
    let mut override_name: Option<String> = None;
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut keep_token_bindings = true;
    let mut project_id: Option<String> = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        match field.name() {
            Some("file") => {
                if let Some(name) = field.file_name().filter(|n| !n.trim().is_empty()) {
                    uploaded_name = Some(name.to_owned());
                }
                match field.bytes().await {
                    Ok(bytes) => file_bytes = Some(bytes.to_vec()),
                    Err(err) => {
                        return Err(error_response(
                            StatusCode::BAD_REQUEST,
                            format!("failed reading uploaded file: {err}"),
                        ));
                    }
                }
            }
            Some("fileName") => {
                if let Ok(val) = field.text().await {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        override_name = Some(trimmed.to_owned());
                    }
                }
            }
            Some("projectId") => {
                if let Ok(val) = field.text().await {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        project_id = Some(trimmed.to_owned());
                    }
                }
            }
            Some("keepTokenBindings") => {
                if let Ok(val) = field.text().await {
                    keep_token_bindings = val != "false";
                }
            }
            _ => {}
        }
    }

    let Some(file_bytes) = file_bytes else {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "missing multipart field 'file'",
        ));
    };

    if require_project_id && project_id.is_none() {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "missing multipart field 'projectId'",
        ));
    }

    let file_name = override_name
        .or(uploaded_name)
        .unwrap_or_else(|| String::from("design.fig"));

    Ok(FigUpload {
        file_name,
        file_bytes,
        keep_token_bindings,
        project_id,
    })
}

async fn run_conversion(upload: FigUpload) -> Result<ConvertOutput, Response> {
    // Offload synchronous Kiwi decoding, conversion, and ZIP compression off Tokio worker threads.
    let result = tokio::task::spawn_blocking(move || {
        convert_bytes(
            &upload.file_name,
            &upload.file_bytes,
            upload.keep_token_bindings,
        )
    })
    .await;

    match result {
        Ok(Ok(out)) => Ok(out),
        Ok(Err(err)) => Err(error_response(StatusCode::UNPROCESSABLE_ENTITY, err)),
        Err(err) => Err(error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("conversion worker panicked: {err}"),
        )),
    }
}

/// Runs the Figma2Penpot pipeline in memory and validates the resulting `.penpot` archive.
fn convert_bytes(
    file_name: &str,
    bytes: &[u8],
    keep_token_bindings: bool,
) -> Result<ConvertOutput, String> {
    let started = Instant::now();
    let limits = fig_reader::Limits::default();
    let document = fig_reader::read_fig_bytes(file_name, bytes, &limits)
        .map_err(|e| format!("reading .fig failed: {e}"))?;

    let mut collector = ReportCollector::new();
    let options = ConvertOptions {
        keep_token_bindings,
        ..ConvertOptions::default()
    };
    let penpot = conversion_core::convert(&document, &options, &mut collector)
        .map_err(|e| format!("converting document failed: {e}"))?;

    let archive_bytes = penpot_writer::build_archive(&penpot)
        .map_err(|e| format!("building .penpot archive failed: {e}"))?;
    penpot_writer::validate_archive(&archive_bytes)
        .map_err(|e| format!("validating .penpot archive failed: {e}"))?;

    let report = collector.finish(
        file_name.to_owned(),
        None,
        started.elapsed(),
        ValidationState::Passed,
        env!("CARGO_PKG_VERSION"),
        penpot_writer::TARGET_PENPOT,
    );

    Ok(ConvertOutput {
        archive_bytes,
        report,
    })
}
