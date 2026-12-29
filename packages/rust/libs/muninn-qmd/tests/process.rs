//! The process that QMD runs in, with a shell script instead of Node.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use muninn_qmd::{Qmd, Question, Searcher, Settings};
use tempfile::TempDir;

/// Answers as the bridge does. `$@` is what Node would be started with.
const NODE: &str = r#"#!/bin/sh
echo start >>starts
echo "llama.cpp says hello"
echo 'muninn {"ready":true}'
while read -r line; do
	echo "$line" >>requests
	case $line in
	*stop*) exit 1 ;;
	*wrong*) echo 'muninn {"error":"out of order"}' ;;
	*refresh*) echo 'muninn {"left":2}' ;;
	*) echo 'muninn {"meaning":["a"],"words":["b"]}' ;;
	esac
done
"#;

fn settings(folder: &Path, node: &str) -> Settings {
    let path = folder.join("node");
    fs::write(&path, node).expect("a script");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).expect("a program");
    fs::write(folder.join("model"), "").expect("a model");
    Settings {
        folder: folder.to_owned(),
        model: folder.join("model"),
        node: path,
        enough: 0.4,
    }
}

fn ask(qmd: &Qmd, text: &str, collections: &[String]) -> Result<Vec<String>, String> {
    let question = Question {
        text,
        words: "",
        collections,
        limit: 5,
    };
    let found = qmd.search(&question).map_err(|error| error.to_string())?;
    Ok([found.meaning, found.words].concat())
}

fn lines(folder: &Path, name: &str) -> usize {
    let text = fs::read_to_string(folder.join(name)).unwrap_or_default();
    text.lines().count()
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-QMD-005"))]
#[test]
fn one_process_answers_until_it_has_to_be_replaced() {
    let folder = TempDir::new().expect("a folder");
    let (install, index) = (folder.path(), folder.path().join("index.qmd"));
    let qmd = Qmd::open(settings(install, NODE), index.clone()).expect("QMD");
    let groups = ["one".to_owned()];
    assert_eq!(
        ask(&qmd, "kites", &groups),
        Ok(vec!["a".into(), "b".into()])
    );
    assert_eq!(qmd.refresh(Some(Duration::ZERO)).ok(), Some(2));
    assert_eq!(lines(install, "starts"), 1);
    // Without a folder to search there is nothing to ask.
    assert_eq!(ask(&qmd, "kites", &[]), Ok(Vec::new()));
    assert_eq!(lines(install, "requests"), 2);
    // An answer that says what went wrong is passed on.
    let error = ask(&qmd, "wrong", &groups).expect_err("an error");
    assert!(error.contains("QMD: out of order"), "{error}");
    // One that stops is started again for the next question.
    ask(&qmd, "stop", &groups).expect_err("an error");
    assert!(ask(&qmd, "kites", &groups).is_ok());
    // So is one whose index was deleted.
    let before = lines(install, "starts");
    fs::write(index.join("index.sqlite"), "new").expect("an index");
    assert!(ask(&qmd, "kites", &groups).is_ok());
    assert_eq!(lines(install, "starts"), before + 1);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-QMD-006"))]
#[test]
fn a_qmd_that_cannot_run_is_named() {
    let folder = TempDir::new().expect("a folder");
    let index = folder.path().join("index.qmd");
    let open = |settings| {
        let error = Qmd::open(settings, index.clone()).expect_err("an error");
        error.to_string()
    };
    let no_model = Settings {
        model: "/nowhere/model.gguf".into(),
        ..settings(folder.path(), NODE)
    };
    assert!(open(no_model).contains("/nowhere/model.gguf"));
    let no_node = Settings {
        node: "/nowhere/node".into(),
        ..settings(folder.path(), NODE)
    };
    assert!(open(no_node).contains("/nowhere/node"));
    let not_installed = "#!/bin/sh\necho 'cannot find it' >&2\nexit 1\n";
    let error = open(settings(folder.path(), not_installed));
    assert!(error.contains("QMD: it stopped"), "{error}");
}
