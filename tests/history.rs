use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

fn run_shell(script: &str) -> String {
    run_shell_with_env(script, &[])
}

fn run_shell_with_env(script: &str, vars: &[(&str, &str)]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mini-shell"));
    command.env_remove("HISTFILE");
    for (key, value) in vars {
        command.env(key, value);
    }

    let mut child = command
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

#[test]
fn lists_only_the_last_n_commands_with_original_numbers() {
    let stdout = run_shell("echo one\necho two\necho three\necho four\necho test\necho hello\nhistory 2\nexit\n");
    assert!(
        stdout.contains("    6  echo hello\n    7  history 2\n"),
        "expected last two entries with original numbers, got {stdout:?}"
    );
    assert!(
        !stdout.contains("    5  echo test\n    6  echo hello\n    7"),
        "history 2 should not print earlier commands, got {stdout:?}"
    );
}

#[test]
fn reads_commands_from_a_history_file() {
    let path = std::env::temp_dir().join(format!(
        "mini-shell-history-r-e2e-{}",
        std::process::id()
    ));
    fs::write(&path, "echo hello\necho world\n").unwrap();

    let stdout = run_shell(&format!(
        "history -r {}\nhistory\nexit\n",
        path.display()
    ));
    let expected = format!(
        "    1  history -r {}\n    2  echo hello\n    3  echo world\n    4  history\n",
        path.display()
    );
    assert!(
        stdout.contains(&expected),
        "expected file contents after history -r, got {stdout:?}"
    );

    let _ = fs::remove_file(path);
}

#[test]
fn writes_history_including_the_write_command() {
    let path = std::env::temp_dir().join(format!(
        "mini-shell-history-w-e2e-{}",
        std::process::id()
    ));
    let _ = fs::remove_file(&path);

    let _ = run_shell(&format!(
        "echo hello\necho world\nhistory -w {}\nexit\n",
        path.display()
    ));

    let written = fs::read_to_string(&path).unwrap();
    assert_eq!(
        written,
        format!(
            "echo hello\necho world\nhistory -w {}\n",
            path.display()
        )
    );

    let _ = fs::remove_file(path);
}

#[test]
fn appends_new_session_commands_to_an_existing_file() {
    let path = std::env::temp_dir().join(format!(
        "mini-shell-history-a-e2e-{}",
        std::process::id()
    ));
    fs::write(&path, "echo initial_command_1\necho initial_command_2\n").unwrap();

    let _ = run_shell(&format!(
        "echo new_command\nhistory -a {}\nexit\n",
        path.display()
    ));

    let written = fs::read_to_string(&path).unwrap();
    assert_eq!(
        written,
        format!(
            "echo initial_command_1\necho initial_command_2\necho new_command\nhistory -a {}\n",
            path.display()
        )
    );

    let _ = fs::remove_file(path);
}

#[test]
fn histfile_loads_commands_on_startup() {
    let path = std::env::temp_dir().join(format!(
        "mini-shell-histfile-load-{}",
        std::process::id()
    ));
    fs::write(&path, "echo hello\necho world\n").unwrap();

    let stdout = run_shell_with_env(
        "history\nexit\n",
        &[("HISTFILE", path.to_str().unwrap())],
    );
    let expected = "    1  echo hello\n    2  echo world\n    3  history\n";
    assert!(
        stdout.contains(expected),
        "expected HISTFILE contents in history, got {stdout:?}"
    );

    let _ = fs::remove_file(path);
}

#[test]
fn histfile_saves_in_memory_history_on_exit() {
    let path = std::env::temp_dir().join(format!(
        "mini-shell-histfile-save-{}",
        std::process::id()
    ));
    fs::write(&path, "echo hello\necho world\n").unwrap();

    let _ = run_shell_with_env(
        "echo extra\n",
        &[("HISTFILE", path.to_str().unwrap())],
    );

    let written = fs::read_to_string(&path).unwrap();
    assert_eq!(written, "echo hello\necho world\necho extra\n");

    let _ = fs::remove_file(path);
}

#[test]
fn histfile_writes_session_history_including_exit() {
    let path = std::env::temp_dir().join(format!(
        "mini-shell-histfile-exit-{}",
        std::process::id()
    ));
    fs::write(&path, "").unwrap();

    let _ = run_shell_with_env(
        "echo hello\necho world\nexit\n",
        &[("HISTFILE", path.to_str().unwrap())],
    );

    let written = fs::read_to_string(&path).unwrap();
    assert_eq!(written, "echo hello\necho world\nexit\n");

    let _ = fs::remove_file(path);
}

#[test]
fn histfile_appends_new_session_commands_to_an_existing_file() {
    let path = std::env::temp_dir().join(format!(
        "mini-shell-histfile-append-exit-{}",
        std::process::id()
    ));
    fs::write(&path, "echo initial_command_1\necho initial_command_2\n").unwrap();

    let _ = run_shell_with_env(
        "echo new_command\nexit\n",
        &[("HISTFILE", path.to_str().unwrap())],
    );

    let written = fs::read_to_string(&path).unwrap();
    assert_eq!(
        written,
        "echo initial_command_1\necho initial_command_2\necho new_command\nexit\n"
    );

    let _ = fs::remove_file(path);
}
