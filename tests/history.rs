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
fn lists_previous_commands_with_numbers() {
    let stdout = run_shell("previous_command1\nprevious_command2\nhistory\nexit\n");
    assert!(
        stdout.contains("1   previous_command1\n2   previous_command2\n"),
        "expected numbered history, got {stdout:?}"
    );
}
