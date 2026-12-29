//! `muninn check`: reads a folder and reports what is wrong.

use std::path::{Path, PathBuf};
use std::{
    fs,
    io::{self, Write},
};

use muninn_format::{Finding, Folder, Page, Severity, check};

/// Checks a folder. Files are only ever opened for reading.
pub fn run(root: &Path, out: &mut dyn Write, err: &mut dyn Write) -> io::Result<u8> {
    let mut files = Vec::new();
    if let Err(error) = find_pages(root, &mut files) {
        writeln!(err, "cannot read {}: {error}", root.display())?;
        return Ok(2);
    }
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

    for finding in &findings {
        writeln!(out, "{}", describe(finding))?;
    }
    let count = |severity| findings.iter().filter(|f| f.severity == severity).count();
    let errors = count(Severity::Error);
    writeln!(
        out,
        "{} pages, {errors} errors, {} warnings, {} notes",
        files.len(),
        count(Severity::Warning),
        count(Severity::Note),
    )?;
    Ok(u8::from(errors > 0))
}

fn describe(finding: &Finding) -> String {
    let severity = match finding.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    };
    format!(
        "{}:{}: {severity} {}: {}",
        finding.path, finding.line, finding.code, finding.message
    )
}

/// Reads one page and proves that writing it back would change nothing.
fn read(file: &Path) -> Result<Page, (&'static str, String)> {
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
