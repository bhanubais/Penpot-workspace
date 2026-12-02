use std::time::Instant;

use axum::{
    extract::{DefaultBodyLimit, Multipart},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use conversion_core::ConvertOptions;
use conversion_report::{FileReport, ReportCollector, ValidationState};
use serde::Serialize;

/// Allow real-world .fig uploads (Axum's default multipart limit is 2 MiB).
const MAX_UPLOAD_BYTES: usize = 512 * 1024 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthResponse {
    status: &'static str,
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
struct ErrorResponse {
    ok: bool,
    error: String,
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
    let app = Router::new()
        .route("/fig-importer/health", get(health))
        .route("/fig-importer/api/convert", post(convert_handler))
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

/// Parses a multipart `.fig` upload, converts it to `.penpot` v3, and returns the report.
async fn convert_handler(mut multipart: Multipart) -> Response {
    let mut file_name = String::from("design.fig");
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut keep_token_bindings = true;

    while let Ok(Some(field)) = multipart.next_field().await {
        match field.name() {
            Some("file") => {
                if let Some(name) = field.file_name().filter(|n| !n.is_empty()) {
                    file_name = name.to_owned();
                }
                match field.bytes().await {
                    Ok(bytes) => file_bytes = Some(bytes.to_vec()),
                    Err(err) => {
                        return error_response(
                            StatusCode::BAD_REQUEST,
                            format!("failed reading uploaded file: {err}"),
                        );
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

    let Some(bytes) = file_bytes else {
        return error_response(StatusCode::BAD_REQUEST, "missing multipart field 'file'");
    };

    // Offload synchronous Kiwi decoding, conversion, and ZIP compression off Tokio worker threads.
    let result =
        tokio::task::spawn_blocking(move || convert_bytes(&file_name, &bytes, keep_token_bindings))
            .await;

    match result {
        Ok(Ok(resp)) => (StatusCode::OK, Json(resp)).into_response(),
        Ok(Err(err)) => error_response(StatusCode::UNPROCESSABLE_ENTITY, err),
        Err(err) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("conversion worker panicked: {err}"),
        ),
    }
}

/// Runs the Figma2Penpot pipeline in memory and validates the resulting `.penpot` archive.
fn convert_bytes(
    file_name: &str,
    bytes: &[u8],
    keep_token_bindings: bool,
) -> Result<ConvertResponse, String> {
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

    Ok(ConvertResponse {
        ok: true,
        file_name: file_name.to_owned(),
        penpot_bytes: archive_bytes.len(),
        report,
    })
}
