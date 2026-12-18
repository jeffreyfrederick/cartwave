//! A file named on the command line opens at start: how the desktop opens a
//! double-clicked project (`Exec=cartwave %f`, MimeType `application/x-cartwave`,
//! packaging/linux) and how `cartwave song.cartwave` works. The app reads its
//! own arguments (`AppState::apply_test_project`), so each test runs the whole
//! app in a child process whose command line carries the file, with a
//! temporary data folder. The test harness's own arguments (`--exact`, the
//! test's name) are not files and are left alone, as any non-file argument is.

use vizia::backend::BackendContext;
use vizia::prelude::*;

use crate::AppState;

const CHILD: &str = "CARTWAVE_TEST_CLI_OPEN_CHILD";

/// Runs `test` in a child process with `file` (if any) on its command line.
fn in_child(test: &str, file: Option<&std::path::Path>) {
    let dir = std::env::temp_dir().join(format!("cartwave-{}-{}", test.replace("::", "-"), std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", test, "--nocapture"]);
    if let Some(f) = file {
        cmd.arg(f);
    }
    let out = cmd.env("CARTWAVE_DATA_DIR", &dir).env(CHILD, "1").env_remove("CARTWAVE_PROJECT").output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
}

fn is_child() -> bool {
    std::env::var_os(CHILD).is_some()
}

/// A copy of a tracked project under `name`, in a temporary folder.
fn project_copy(name: &str) -> std::path::PathBuf {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/songs/v10/demo_band.cartwave");
    // A folder per test (they run side by side, and each removes its own).
    let stem = name.replace(['.', ' '], "-");
    let dir = std::env::temp_dir().join(format!("cartwave-cli-open-{stem}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let to = dir.join(name);
    std::fs::copy(&src, &to).unwrap();
    to
}

/// The project the app has open: its path, as the window title and Save use it.
fn open_path() -> String {
    let mut cx = BackendContext::new(crate::headless::app());
    let path = cx.context().data::<AppState>().s.file_path.get_untracked();
    path
}

#[test]
fn a_project_named_on_the_command_line_opens_at_start() {
    let file = project_copy("Opened From The Command Line.cartwave");
    in_child("cli_open_tests::project_in_its_own_process", Some(&file));
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

#[test]
fn project_in_its_own_process() {
    if !is_child() {
        return;
    }
    let arg = std::env::args_os().skip(1).map(std::path::PathBuf::from).find(|p| p.is_file()).expect("setup: a file on the command line");
    let opened = open_path();
    assert_eq!(std::path::Path::new(&opened).file_name(), arg.file_name(), "the file on the command line is open: {opened}");
}

#[test]
fn a_project_from_before_the_rename_opens_too() {
    let file = project_copy("Older Name.chipdaw");
    in_child("cli_open_tests::legacy_in_its_own_process", Some(&file));
    let _ = std::fs::remove_dir_all(file.parent().unwrap());
}

#[test]
fn legacy_in_its_own_process() {
    if !is_child() {
        return;
    }
    let opened = open_path();
    assert!(opened.ends_with("Older Name.chipdaw"), "the .chipdaw file is open: {opened}");
}

#[test]
fn with_no_file_on_the_command_line_nothing_opens() {
    in_child("cli_open_tests::nothing_in_its_own_process", None);
}

#[test]
fn nothing_in_its_own_process() {
    if !is_child() {
        return;
    }
    assert_eq!(open_path(), "", "no file named: an untitled song");
}
