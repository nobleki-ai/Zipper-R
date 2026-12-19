//! Starts the real program and makes it panic: a report must be written and the process must stop.

use std::process::Command;

#[test]
fn a_panic_writes_a_report_and_stops_the_program() {
    let home = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_zipper-r"))
        .arg("--crash-test")
        .env("APPDATA", home.path())
        .env("HOME", home.path())
        .env("ZIPPER_R_NO_DIALOG", "1")
        .output()
        .unwrap();
    assert!(
        !out.status.success(),
        "the program must not carry on after a panic"
    );
    let dir = home.path().join("zipper").join("crash");
    let reports: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("no crash folder at {}: {e}", dir.display()))
        .flatten()
        .collect();
    assert_eq!(reports.len(), 1);
    let text = std::fs::read_to_string(reports[0].path()).unwrap();
    assert!(
        text.contains("Zipper-R crash report") && text.contains(env!("CARGO_PKG_VERSION")),
        "{text}"
    );
    assert!(
        text.contains("crash test") && text.contains("main.rs"),
        "message and location: {text}"
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("report saved to"));
}
