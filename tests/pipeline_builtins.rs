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
fn pipes_echo_builtin_into_wc() {
    let stdout = run_shell("echo apple-orange | wc\nexit\n");
    let counts: Vec<_> = stdout
        .split_whitespace()
        .filter(|word| word.chars().all(|ch| ch.is_ascii_digit()))
        .collect();
    assert_eq!(counts, ["1", "1", "13"]);
}

#[test]
fn pipes_an_external_command_into_type() {
    let stdout = run_shell("ls | type exit\nexit\n");
    assert!(
        stdout.contains("exit is shell builtin"),
        "expected type builtin output, got {stdout:?}"
    );
}
