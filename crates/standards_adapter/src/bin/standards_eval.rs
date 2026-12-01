//! `standards-eval`: evaluate the Massachusetts catalogs against a scenario.
//!
//! Reads a P10 scenario document (a file path, or stdin) and writes the JSON
//! wire report from `standards_adapter` to stdout. Failures still write a JSON
//! object `{"error":{"code","message"}}` so the bridge can report the reason.
//!
//! Usage: standards-eval --scenario <scenario.json> | standards-eval < file

use std::io::Read;
use std::process::ExitCode;

use serde_json::json;

fn main() -> ExitCode {
    match run() {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("standards-eval: {error}");
            println!(
                "{}",
                json!({"error": {"code": error.code, "message": error.message}})
            );
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<String, standards_adapter::ReportError> {
    let mut args = std::env::args().skip(1);
    let mut path: Option<String> = None;
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--scenario" => {
                path = Some(args.next().ok_or_else(|| standards_adapter::ReportError {
                    code: "bad_arguments",
                    message: "--scenario needs a path".to_owned(),
                })?);
            }
            "-h" | "--help" => {
                println!("usage: standards-eval [--scenario <scenario.json>]");
                return Ok(String::new());
            }
            other => {
                path = Some(other.to_owned());
            }
        }
    }

    let document = match path.as_deref() {
        Some("-") | None => {
            let mut document = String::new();
            std::io::stdin()
                .read_to_string(&mut document)
                .map_err(|error| standards_adapter::ReportError {
                    code: "unreadable_scenario",
                    message: error.to_string(),
                })?;
            document
        }
        Some(path) => std::fs::read_to_string(path).map_err(|error| {
            standards_adapter::ReportError {
                code: "unreadable_scenario",
                message: format!("{path}: {error}"),
            }
        })?,
    };

    standards_adapter::evaluate_scenario_json(&document)
}
