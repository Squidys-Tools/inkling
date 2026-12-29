//! The built `inkling-command`, run as a person or a script would.

use inkling_db::LibraryDb;
use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};

fn inkling(library: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_inkling-command"))
        .arg("--library")
        .arg(library)
        .args(args)
        .current_dir(library)
        .output()
        .expect("run inkling-command")
}

fn ok(library: &Path, args: &[&str]) -> String {
    let output = inkling(library, args);
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("utf-8")
}

fn json(library: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&ok(library, args)).expect("json")
}

fn refusal(library: &Path, args: &[&str]) -> String {
    let output = inkling(library, args);
    assert!(!output.status.success(), "{args:?} should fail");
    String::from_utf8_lossy(&output.stderr).into_owned()
}

async fn open(library: &Path) -> LibraryDb {
    LibraryDb::open(library.join("library.sqlite"))
        .await
        .expect("open library")
}

#[tokio::test]
async fn reading_and_saving_are_off_until_turned_on() {
    let dir = tempfile::tempdir().expect("tempdir");
    let library = dir.path();

    for args in [
        &["list"][..],
        &["search", "x"],
        &["spaces"],
        &["get", "x"],
        &["file", "x"],
    ] {
        assert!(refusal(library, args).contains("\"Allow AI agents to read library\""));
    }
    assert!(
        refusal(library, &["add", "--note", "hi"]).contains("\"Allow AI agents to save items\"")
    );

    let db = open(library).await;
    db.set_setting("agent_access_read", "true")
        .await
        .expect("read on");
    assert_eq!(json(library, &["list"])["items"], Value::Array(Vec::new()));
    assert!(refusal(library, &["add", "--note", "hi"]).contains("save access is turned off"));
}

#[tokio::test]
async fn saves_then_lists_reads_and_copies_out_what_it_saved() {
    let dir = tempfile::tempdir().expect("tempdir");
    let library = dir.path();
    let db = open(library).await;
    db.set_setting("agent_access_read", "true")
        .await
        .expect("read on");
    db.set_setting("agent_access_save", "true")
        .await
        .expect("save on");

    let note = json(library, &["add", "--note", "remember the ferry times"]);
    let note_id = note["id"].as_str().expect("note id");
    let quote = json(
        library,
        &[
            "add",
            "--quote",
            "Less, but better",
            "--attribution",
            "Rams",
        ],
    );
    assert!(quote["id"].is_string());
    std::fs::write(library.join("plan.txt"), b"buy rope").expect("write");
    let file = json(library, &["add", "plan.txt"]);
    let file_id = file["id"].as_str().expect("file id");

    let listed = json(library, &["list", "--limit", "10"]);
    assert_eq!(listed["items"].as_array().expect("items").len(), 3);
    let got = json(library, &["get", note_id]);
    assert!(got["text"].as_str().expect("text").contains("ferry"));

    std::fs::create_dir(library.join("out")).expect("dir");
    ok(library, &["file", file_id, "--out", "out"]);
    let copies: Vec<_> = std::fs::read_dir(library.join("out"))
        .expect("read out")
        .map(|entry| entry.expect("entry").path())
        .collect();
    assert_eq!(copies.len(), 1);
    assert_eq!(std::fs::read(&copies[0]).expect("copy"), b"buy rope");
    // A file already there is left alone.
    assert!(refusal(library, &["file", file_id, "--out", "out"]).contains("cannot write"));

    db.set_archived_many(&[note_id.to_owned()], true)
        .await
        .expect("trash");
    assert!(refusal(library, &["get", note_id]).contains("item not found"));
    assert!(refusal(library, &["add"]).contains("nothing to add"));
    assert!(refusal(library, &["add", "no-such-file"]).contains("cannot read"));
}
