use std::{
    fs,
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

#[test]
fn pipes_three_external_commands() {
    let dir = std::env::temp_dir().join("mini-shell-multi-pipe");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("file");
    fs::write(&file, "abcde\nf\ng\nextra\nline\n").unwrap();

    let stdout = run_shell(&format!(
        "cat {} | head -n 3 | wc\nexit\n",
        file.display()
    ));
    let counts: Vec<_> = stdout
        .split_whitespace()
        .filter(|word| word.chars().all(|ch| ch.is_ascii_digit()))
        .collect();
    assert_eq!(counts, ["3", "3", "10"]);
}

#[test]
fn pipes_four_external_commands() {
    let dir = std::env::temp_dir().join("mini-shell-multi-pipe-ls");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("file"), "hello").unwrap();
    for name in ["aaa", "zzz1", "zzz2", "zzz3"] {
        fs::write(dir.join(name), "").unwrap();
    }

    let stdout = run_shell(&format!(
        "ls -la {} | tail -n 5 | head -n 3 | grep file\nexit\n",
        dir.display()
    ));
    assert!(
        stdout.contains("file"),
        "expected a listing line for file, got {stdout:?}"
    );
}
