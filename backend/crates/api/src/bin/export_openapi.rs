use api::openapi::ApiDoc;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use utoipa::OpenApi;

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let output_path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("usage: export-openapi <output-path>")?;

    let mut json = serde_json::to_string_pretty(&ApiDoc::openapi())?;
    json.push('\n');

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(&output_path, json)?;
    Ok(())
}

fn main() -> ExitCode {
    if let Err(err) = run() {
        eprintln!("export-openapi failed: {err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
