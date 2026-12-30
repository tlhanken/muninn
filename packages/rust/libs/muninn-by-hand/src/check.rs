//! `muninn check`: reads a folder and reports what is wrong.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{fs, io};

use muninn_format::{Finding, Folder, Page, Severity, check};
use muninn_store::{Error, Result};
use serde_json::json;

use crate::told::Told;

/// Checks a folder. Files are only ever opened for reading.
pub fn check_folder(root: &Path) -> Result<Told> {
    let mut files = Vec::new();
    find_pages(root, &mut files).map_err(Error::io(root))?;
    files.sort();

    let mut findings = Vec::new();
    let mut pages = Vec::new();
    for file in &files {
        let name = relative(root, file);
        match read(file) {
            Ok(page) => pages.push((name, page)),
            Err((code, message)) => findings.push(Finding {
                path: name,
                line: 1,
                severity: Severity::Error,
                code,
                message,
            }),
        }
    }
    findings.extend(check(&Folder::new(pages)));

    let mut text = String::new();
    for finding in &findings {
        let _ = writeln!(text, "{}", describe(finding));
    }
    let count = |severity| findings.iter().filter(|f| f.severity == severity).count();
    let errors = count(Severity::Error);
    let (warnings, notes) = (count(Severity::Warning), count(Severity::Note));
    let pages = files.len();
    let _ = writeln!(
        text,
        "{pages} pages, {errors} errors, {warnings} warnings, {notes} notes"
    );
    let found = findings.iter().map(|finding| {
        json!({
            "file": finding.path, "line": finding.line, "severity": name(finding.severity),
            "code": finding.code, "message": finding.message,
        })
    });
    let json = json!({"pages": pages, "errors": errors, "findings": found.collect::<Vec<_>>()});
    Ok(Told::new(text, json).unless(errors > 0))
}

const fn name(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    }
}

fn describe(finding: &Finding) -> String {
    let severity = name(finding.severity);
    format!(
        "{}:{}: {severity} {}: {}",
        finding.path, finding.line, finding.code, finding.message
    )
}

/// Reads one page and proves that writing it back would change nothing.
fn read(file: &Path) -> std::result::Result<Page, (&'static str, String)> {
    let bytes = fs::read(file).map_err(|error| ("Unreadable", error.to_string()))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| ("NotText", "the file is not UTF-8 text".to_owned()))?;
    let page = Page::parse(&text).map_err(|error| (error.code(), error.to_string()))?;
    if page.to_string() == text {
        Ok(page)
    } else {
        let message = "writing this page back would change it; please report this";
        Err(("RoundTrip", message.to_owned()))
    }
}

/// Finds `.md` and `.qmd` files. Hidden folders and symbolic links are skipped.
fn find_pages(folder: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        let hidden = entry.file_name().to_string_lossy().starts_with('.');
        let is_page = path.extension().is_some_and(|e| e == "md" || e == "qmd");
        if kind.is_dir() && !hidden {
            find_pages(&path, found)?;
        } else if kind.is_file() && is_page {
            found.push(path);
        }
    }
    Ok(())
}

fn relative(root: &Path, file: &Path) -> String {
    let path = file.strip_prefix(root).unwrap_or(file);
    let parts: Vec<_> = path.iter().map(|part| part.to_string_lossy()).collect();
    parts.join("/")
}
