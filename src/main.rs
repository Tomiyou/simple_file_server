use axum::{
    extract::Path,
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::get,
    Router,
};
use percent_encoding::{percent_decode_str, utf8_percent_encode, NON_ALPHANUMERIC};
use std::{env, fs, path::PathBuf};
use tokio::fs::File;
use tokio_util::io::ReaderStream;

#[tokio::main]
async fn main() {
    let port = 8080;
    let addr = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    println!("Serving {} on http://{addr}", env::current_dir().unwrap().display());

    let app = Router::new()
        .route("/", get(list_dir))
        .route("/{*path}", get(handle_path));

    axum::serve(listener, app).await.unwrap();
}

async fn list_dir() -> Response {
    render_listing(&PathBuf::new(), "/").await
}

async fn handle_path(Path(path): Path<String>) -> Response {
    let decoded = match percent_decode_str(&path).decode_utf8() {
        Ok(s) => s.into_owned(),
        Err(_) => return StatusCode::BAD_REQUEST.into_response(),
    };

    let base = env::current_dir().unwrap();
    let target = base.join(&decoded);

    // Prevent path traversal
    if !target.starts_with(&base) {
        return StatusCode::FORBIDDEN.into_response();
    }

    if target.is_dir() {
        render_listing(&PathBuf::from(&decoded), &format!("/{decoded}")).await
    } else if target.is_file() {
        serve_file(target).await
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

async fn render_listing(rel_dir: &PathBuf, url_path: &str) -> Response {
    let base = env::current_dir().unwrap();
    let abs_dir = base.join(rel_dir);

    let entries = match fs::read_dir(&abs_dir) {
        Ok(e) => e,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };

    let mut dirs: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_dir() {
            dirs.push(name);
        } else {
            files.push(name);
        }
    }

    dirs.sort();
    files.sort();

    let url_path = url_path.trim_end_matches('/');
    let parent_link = if !rel_dir.as_os_str().is_empty() {
        let parent = rel_dir.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let href = if parent.is_empty() { "/".to_string() } else { format!("/{}", encode(&parent)) };
        format!(r#"<li><a href="{href}">../</a></li>"#)
    } else {
        String::new()
    };

    let dir_items: String = dirs.iter().map(|name| {
        let href = format!("{}/{}", url_path, encode(name));
        format!(r#"<li><a href="{href}">{name}/</a></li>"#)
    }).collect();

    let file_items: String = files.iter().map(|name| {
        let href = format!("{}/{}", url_path, encode(name));
        format!(r#"<li><a href="{href}" download="{name}">{name}</a></li>"#)
    }).collect();

    let title = format!("Index of {}/", rel_dir.display());
    let html = format!(
        r#"<!DOCTYPE html>
<html>
<head>
  <meta charset="utf-8">
  <title>{title}</title>
  <style>
    body {{ font-family: monospace; padding: 2rem; max-width: 800px; margin: auto; }}
    h1 {{ border-bottom: 1px solid #ccc; padding-bottom: 0.5rem; }}
    ul {{ list-style: none; padding: 0; }}
    li {{ padding: 0.2rem 0; }}
    a {{ text-decoration: none; color: #0066cc; }}
    a:hover {{ text-decoration: underline; }}
  </style>
</head>
<body>
  <h1>{title}</h1>
  <ul>
    {parent_link}
    {dir_items}
    {file_items}
  </ul>
</body>
</html>"#
    );

    Html(html).into_response()
}

async fn serve_file(path: PathBuf) -> Response {
    let file = match File::open(&path).await {
        Ok(f) => f,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };

    let filename = path.file_name().unwrap().to_string_lossy().into_owned();
    let stream = ReaderStream::new(file);
    let body = axum::body::Body::from_stream(stream);

    Response::builder()
        .header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{filename}\""))
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(body)
        .unwrap()
}

fn encode(s: &str) -> String {
    utf8_percent_encode(s, NON_ALPHANUMERIC).to_string()
}
