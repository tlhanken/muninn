//! The `muninn` command, run as a program.

use std::path::{Path, PathBuf};
use std::{env, fs, process};

const GOOD: &str = "---\nid: p_1\nformat: 1\ntype: person\ntitle: Robin\n---\n\n## Facts\n\n- [f_1] drinks tea {learned:2026-10-18 by:p_1 via:stated conf:high trust:yes ev:ep_1}\n";
const BROKEN: &str = "---\nid: p_2\nformat: 1\ntype: robot\ntitle: Kim\n---\n\n## Facts\n\n- a loose line\n- [f_2] drinks tea {conf:sure}\n";
const V1: &str = "---\r\ntitle: Old\r\n---\r\n\r\n```{python}\r\n1 + 1\r\n```\r\nSee [[Robin]]";

/// A folder that is removed when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &[u8])]) -> Self {
        let root = env::temp_dir().join(format!("muninn-{}-{name}", process::id()));
        for (path, bytes) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().expect("a parent")).expect("a folder");
            fs::write(path, bytes).expect("a file");
        }
        Self(root)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn check(folder: &Path) -> (u8, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let folder = folder.to_str().expect("a UTF-8 path");
    let status = muninn::run(&["check", folder], &mut out, &mut err).expect("output");
    (status, String::from_utf8(out).expect("text"))
}

#[cfg_attr(any(), bloomery("MUNINN-CHECK-REPORT-001"))]
#[cfg_attr(any(), bloomery("MUNINN-CHECK-REPORT-002"))]
#[cfg_attr(any(), bloomery("MUNINN-CHECK-REPORT-003"))]
#[test]
fn every_problem_is_listed_with_its_place() {
    let folder = Folder::new(
        "broken",
        &[
            ("a/kim.md", BROKEN.as_bytes()),
            ("b/new.md", b"---\nformat: 9\n---\n"),
            ("c/photo.md", &[0xff, 0xfe]),
            ("d.md", b"---\nid: p_3\nformat: 1\ntitle: D\n---\n"),
            (".obsidian/hidden.md", &[0xff]),
            ("picture.png", &[0xff]),
        ],
    );
    let (status, output) = check(&folder.0);
    assert_eq!(status, 1);
    for expected in [
        "a/kim.md:4: error UnknownType",
        "a/kim.md:10: error NotAFact",
        "a/kim.md:11: error InvalidConfidence",
        "a/kim.md:11: error MissingLabel: the learned",
        "b/new.md:1: error UnsupportedFormat",
        "c/photo.md:1: error NotText",
        "d.md:1: error MissingField: the header has no type",
        "4 pages, ",
    ] {
        assert!(output.contains(expected), "{expected} is not in:\n{output}");
    }
}

#[cfg_attr(any(), bloomery("MUNINN-CHECK-REPORT-003"))]
#[test]
fn notes_do_not_fail_the_command() {
    let folder = Folder::new(
        "notes",
        &[("robin.md", GOOD.as_bytes()), ("old.qmd", b"[[Later]]")],
    );
    let (status, output) = check(&folder.0);
    assert_eq!(status, 0, "{output}");
    assert!(output.contains("old.qmd:1: note UnresolvedLink"));
    assert_eq!(check(&folder.0.join("absent")).0, 2);
}

#[cfg_attr(any(), bloomery("MUNINN-CHECK-REPORT-004"))]
#[test]
fn checking_never_edits() {
    let files: [(&str, &[u8]); 4] = [
        ("robin.md", GOOD.as_bytes()),
        ("kim.md", BROKEN.as_bytes()),
        ("old.qmd", V1.as_bytes()),
        ("bytes.md", &[0xff, b'\r', b'\n']),
    ];
    let folder = Folder::new("edits", &files);
    let modified = |path: &str| {
        let data = fs::metadata(folder.0.join(path)).expect("a file");
        data.modified().expect("a time")
    };
    let before = files.map(|(path, _)| modified(path));
    check(&folder.0);
    assert_eq!(files.map(|(path, _)| modified(path)), before);
    for (path, bytes) in files {
        assert_eq!(
            fs::read(folder.0.join(path)).expect("a file"),
            bytes,
            "{path}"
        );
    }
    assert_eq!(
        fs::read_dir(&folder.0).expect("a folder").count(),
        files.len()
    );
}
