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

#[test]
fn expands_braced_variables_joined_with_text() {
    let (stdout, _) = run_shell(
        "declare Var1=foo\ndeclare Var2=bar\necho ${Var1}end\necho ${Var1}and${Var2}\nexit\n",
    );
    assert!(
        stdout.contains("fooend"),
        "expected braced Var1 plus end to expand, got {stdout:?}"
    );
    assert!(
        stdout.contains("fooandbar"),
        "expected two braced variables joined by and, got {stdout:?}"
    );
}

#[test]
fn missing_braced_variables_expand_to_empty() {
    let (stdout, _) = run_shell(
        "declare greeting=hello\necho ${greeting}world\necho ${missing}world\nexit\n",
    );
    assert!(
        stdout.contains("helloworld"),
        "expected braced greeting plus world, got {stdout:?}"
    );
    assert!(
        stdout.matches("world").count() >= 2,
        "expected a second line that is just world from a missing name, got {stdout:?}"
    );
}

#[test]
fn single_quotes_keep_dollar_and_operators_literal() {
    let (stdout, _) = run_shell(
        "declare NAME=value\necho '$NAME'\necho 'hello | wc'\nexit\n",
    );
    assert!(
        stdout.contains("$NAME"),
        "expected single quotes to protect $, got {stdout:?}"
    );
    assert!(
        stdout.contains("hello | wc"),
        "expected single quotes to protect |, got {stdout:?}"
    );
}
