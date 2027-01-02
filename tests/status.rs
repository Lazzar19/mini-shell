use std::{
    fs,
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
fn failed_cd_stops_an_and_list() {
    let (stdout, stderr) = run_shell("cd /no/such/mini-shell-dir && echo should_not_print\nexit\n");
    assert!(
        stderr.contains("No such file or directory"),
        "expected cd error, got {stderr:?}"
    );
    assert!(
        !stdout.contains("should_not_print"),
        "cd failure should stop &&, got {stdout:?}"
    );
}

#[test]
fn failed_type_stops_an_and_list() {
    let (stdout, stderr) = run_shell("type no_such_mini_shell_cmd && echo should_not_print\nexit\n");
    assert!(
        stderr.contains("not found"),
        "expected type error, got {stderr:?}"
    );
    assert!(
        !stdout.contains("should_not_print"),
        "type failure should stop &&, got {stdout:?}"
    );
}

#[test]
fn failed_complete_stops_an_and_list() {
    let (stdout, stderr) =
        run_shell("complete -p no_such_mini_shell_cmd && echo should_not_print\nexit\n");
    assert!(
        stderr.contains("no completion specification"),
        "expected complete error, got {stderr:?}"
    );
    assert!(
        !stdout.contains("should_not_print"),
        "complete failure should stop &&, got {stdout:?}"
    );
}

#[test]
fn pwd_in_a_deleted_directory_prints_an_error_and_keeps_running() {
    let directory = std::env::temp_dir().join(format!(
        "mini-shell-pwd-gone-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();

    let (stdout, stderr) = run_shell(&format!(
        "cd {}\nrmdir {}\npwd\necho survived\nexit\n",
        directory.display(),
        directory.display()
    ));

    assert!(
        stderr.contains("pwd: No such file or directory"),
        "expected pwd error, got {stderr:?}"
    );
    assert!(
        stdout.contains("survived"),
        "pwd must not abort the shell, got {stdout:?}"
    );
}

#[test]
fn type_redirect_keeps_every_line() {
    let path = std::env::temp_dir().join(format!(
        "mini-shell-type-redirect-{}",
        std::process::id()
    ));
    let _ = fs::remove_file(&path);

    let _ = run_shell(&format!("type echo pwd > {}\nexit\n", path.display()));

    let written = fs::read_to_string(&path).unwrap();
    assert!(
        written.contains("echo is shell builtin"),
        "expected echo line, got {written:?}"
    );
    assert!(
        written.contains("pwd is shell builtin"),
        "expected pwd line, got {written:?}"
    );

    let _ = fs::remove_file(path);
}
