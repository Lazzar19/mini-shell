use std::{
    io::Write,
    process::{Command, Stdio},
};

fn run_shell(script: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_mini-shell"))
        .env_remove("HISTFILE")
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
fn declare_is_a_shell_builtin_and_prints_variables() {
    let stdout = run_shell("type declare\ndeclare variable=value\ndeclare -p variable\nexit\n");
    assert!(
        stdout.contains("declare is shell builtin"),
        "expected declare to be a builtin, got {stdout:?}"
    );
    assert!(
        stdout.contains("declare -- variable=\"value\""),
        "expected declare -p output, got {stdout:?}"
    );
}
