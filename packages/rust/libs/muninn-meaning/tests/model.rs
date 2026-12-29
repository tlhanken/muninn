//! A model that is missing or broken is an error, not silence.

use std::fs;

use muninn_meaning::MiniLm;
use tempfile::TempDir;

#[cfg_attr(any(), bloomery("MUNINN-RECALL-MEANING-005"))]
#[test]
fn a_missing_or_broken_model_is_named() {
    let folder = TempDir::new().expect("a folder");
    let missing = MiniLm::open(folder.path()).expect_err("no file");
    assert!(missing.to_string().contains("model.onnx"), "{missing}");
    fs::write(folder.path().join("model.onnx"), "not a model").expect("a file");
    fs::write(folder.path().join("vocab.txt"), "[CLS]\n[SEP]\n[UNK]").expect("a file");
    let broken = MiniLm::open(folder.path()).expect_err("not a model");
    assert_eq!(broken.code(), "MeaningModel");
}
