use std::{
    io::Write,
    process::{Command, Stdio},
};

fn run_shell(script: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_mini-shell"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mini-shell");

    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(script.as_bytes())
        .unwrap();

    let output = child.wait_with_output().unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn lists_previous_commands_including_history_itself() {
    let stdout = run_shell("echo hello\necho world\ninvalid_command\nhistory\nexit\n");
    let expected = "    1  echo hello\n    2  echo world\n    3  invalid_command\n    4  history\n";
    assert!(
        stdout.contains(expected),
        "expected numbered history including history itself, got {stdout:?}"
    );
}
