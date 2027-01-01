use std::{
    io::Write,
    process::{Command, Stdio},
};

fn run_shell(script: &str) -> (String, String) {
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
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn declare_is_a_shell_builtin_and_prints_variables() {
    let (stdout, _) = run_shell("type declare\ndeclare variable=value\ndeclare -p variable\nexit\n");
    assert!(
        stdout.contains("declare is shell builtin"),
        "expected declare to be a builtin, got {stdout:?}"
    );
    assert!(
        stdout.contains("declare -- variable=\"value\""),
        "expected declare -p output, got {stdout:?}"
    );
}

#[test]
fn declare_rejects_a_name_starting_with_a_digit() {
    let (_, stderr) = run_shell("declare 67=x\nexit\n");
    assert!(
        stderr.contains("declare: `67=x': not a valid identifier"),
        "expected invalid identifier error, got {stderr:?}"
    );
}

#[test]
fn expands_dollar_variables_before_echo() {
    let (stdout, _) = run_shell(
        "declare Variable_1=value\ndeclare Variable_2=value2\necho $Variable_1 $Variable_2\nexit\n",
    );
    assert!(
        stdout.contains("value value2"),
        "expected expanded variables, got {stdout:?}"
    );
}
