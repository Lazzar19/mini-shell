use std::{
    env,
    io::ErrorKind,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
};

use rustyline::{
    Config, Editor,
    config::{BellStyle, CompletionType},
    error::ReadlineError,
};

mod completion;
mod completion_spec;
mod jobs;
mod parser;
mod redirection;

use completion::ShellHelper;
use completion_spec::{CompleteLine, CompletionSpecs};
use jobs::{JobTable, split_and, split_background};
use parser::parse_command;
use redirection::{Redirections, split_redirections};

fn is_builtin(cmd: &str) -> bool {
    matches!(
        cmd,
        "echo" | "exit" | "type" | "pwd" | "cd" | "complete" | "jobs"
    )
}

fn execute_non_builtin_commands(
    tokens: &[String],
    redirections: &Redirections,
    job_table: &mut JobTable,
    background: bool,
) -> bool {
    let Some(command) = tokens.first() else {
        return true;
    };

    let Some(path) = locate_executable_files(command) else {
        let _ = redirections.write_stderr(&format!("{}: command not found\n", command));
        return false;
    };

    let mut process = Command::new(path);
    process.arg0(command).args(&tokens[1..]);

    match redirections.open_stdout() {
        Ok(Some(output_file)) => {
            process.stdout(output_file);
        }
        Ok(None) => {}
        Err(error) => {
            eprintln!("stdout redirect: {}", error);
            return false;
        }
    }

    match redirections.open_stderr() {
        Ok(Some(error_file)) => {
            process.stderr(error_file);
        }
        Ok(None) => {}
        Err(error) => {
            eprintln!("stderr redirect: {}", error);
            return false;
        }
    }

    if background {
        process.stdin(Stdio::null());
        match process.spawn() {
            Ok(child) => {
                let command_line = tokens.join(" ");
                let (id, pid) = job_table.add(child, command_line);
                let _ = redirections.write_stderr(&format!("[{id}] {pid}\n"));
            }
            Err(error) => {
                let _ = redirections
                    .write_stderr(&format!("failed to execute {}: {}\n", command, error));
                return false;
            }
        }
        return true;
    }

    match process.status() {
        Ok(status) => status.success(),
        Err(error) => {
            let _ =
                redirections.write_stderr(&format!("failed to execute {}: {}\n", command, error));
            false
        }
    }
}

fn locate_executable_files(command: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;

    for dir in env::split_paths(&path) {
        let candidate = dir.join(command);

        let Ok(metadata) = candidate.metadata() else {
            continue;
        };

        // checking whether it is a executable file
        // 0o100 => Owner,  0o010 => Group, 0o001 => Others
        // checking for just one execute bit
        if metadata.is_file() && metadata.permissions().mode() & 0o111 != 0 {
            return Some(candidate);
        }
    }

    None
}

fn change_directory(args: &[String], redirections: &Redirections) {
    let directory = if args.is_empty() || args[0] == "~" {
        let Some(home) = env::var_os("HOME") else {
            let _ = redirections.write_stderr("cd: HOME is not set\n");
            return;
        };

        PathBuf::from(home)
    } else {
        PathBuf::from(&args[0])
    };

    if let Err(error) = env::set_current_dir(&directory) {
        let message = match error.kind() {
            ErrorKind::NotFound => {
                format!("cd: {}: No such file or directory\n", directory.display())
            }
            ErrorKind::PermissionDenied => {
                format!("cd: {}: Permission denied\n", directory.display())
            }
            ErrorKind::NotADirectory => {
                format!("cd: {}: Not a directory\n", directory.display())
            }
            _ => format!("cd: {}: {}\n", directory.display(), error),
        };
        let _ = redirections.write_stderr(&message);
    }
}

fn func_type(command: &str, redirections: &Redirections) {
    if is_builtin(command) {
        let _ = redirections.write_stdout(&format!("{} is shell builtin\n", command));
        return;
    }

    match locate_executable_files(command) {
        Some(path) => {
            let _ = redirections.write_stdout(&format!("{} is {}\n", command, path.display()));
        }
        None => {
            let _ = redirections.write_stderr(&format!("{}: not found\n", command));
        }
    }
}

fn main() {
    // List mode inserts one candidate and stops. An empty candidate list rings the bell.
    // The command completer never returns more than one candidate; it prints multiple matches itself.
    let config = Config::builder()
        .bell_style(BellStyle::Audible)
        .completion_type(CompletionType::List)
        .build();
    let specs = Arc::new(Mutex::new(CompletionSpecs::new()));
    let helper = ShellHelper::with_specs(Arc::clone(&specs));
    let mut job_table = JobTable::new();
    let mut editor = Editor::with_config(config).expect("Failed to create editor");
    editor.set_helper(Some(helper));

    loop {
        let finished = job_table.reap();
        if !finished.is_empty() {
            eprint!("{finished}");
        }

        let command = match editor.readline("$ ") {
            Ok(line) => line,
            Err(ReadlineError::Interrupted) => {
                println!("^C");
                continue;
            }
            Err(ReadlineError::Eof) => {
                println!("exit");
                break;
            }
            Err(err) => {
                eprintln!("Error reading line: {}", err);
                break;
            }
        };

        let command = command.trim();
        if command.is_empty() {
            continue;
        }

        if let Err(error) = editor.add_history_entry(command) {
            eprintln!("Error adding history entry: {}", error);
        }

        let tokens = match parse_command(command) {
            Ok(tokens) => tokens,
            Err(error) => {
                eprintln!("parse error: {}", error);
                continue;
            }
        };

        let (tokens, background) = match split_background(&tokens) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("{}", error);
                continue;
            }
        };

        let (tokens, redirections) = match split_redirections(&tokens) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("{}", error);
                continue;
            }
        };

        let segments = match split_and(&tokens) {
            Ok(segments) => segments,
            Err(error) => {
                eprintln!("{}", error);
                continue;
            }
        };

        if background {
            start_background(&tokens, &segments, &redirections, &mut job_table);
            continue;
        }

        let mut should_exit = false;
        for segment in &segments {
            match run_segment(segment, &redirections, &mut job_table, &specs) {
                Step::Next(true) => {}
                Step::Next(false) => break,
                Step::Exit => {
                    should_exit = true;
                    break;
                }
            }
        }
        if should_exit {
            break;
        }
    }
}

enum Step {
    Next(bool),
    Exit,
}

fn run_segment(
    tokens: &[String],
    redirections: &Redirections,
    job_table: &mut JobTable,
    specs: &Arc<Mutex<CompletionSpecs>>,
) -> Step {
    let Some(cmd) = tokens.first().map(String::as_str) else {
        return Step::Next(true);
    };

    match cmd {
        "exit" => Step::Exit,
        "echo" => {
            let output = tokens[1..].join(" ");
            if let Err(error) = redirections.write_stdout(&format!("{output}\n")) {
                eprintln!("stdout redirect: {}", error);
                Step::Next(false)
            } else {
                Step::Next(true)
            }
        }
        "type" => {
            for arg in &tokens[1..] {
                func_type(arg, redirections);
            }
            Step::Next(true)
        }
        "pwd" => {
            let _ =
                redirections.write_stdout(&format!("{}\n", env::current_dir().unwrap().display()));
            Step::Next(true)
        }
        "cd" => {
            change_directory(&tokens[1..], redirections);
            Step::Next(true)
        }
        "jobs" => {
            let listing = job_table.list();
            if !listing.is_empty()
                && let Err(error) = redirections.write_stdout(&listing)
            {
                eprintln!("stdout redirect: {}", error);
            }
            Step::Next(true)
        }
        "complete" => {
            for line in completion_spec::run(&tokens[1..], &mut specs.lock().unwrap()) {
                let result = match &line {
                    CompleteLine::Stdout(text) => redirections.write_stdout(text),
                    CompleteLine::Stderr(text) => redirections.write_stderr(text),
                };
                if let Err(error) = result {
                    eprintln!("complete: {error}");
                }
            }
            Step::Next(true)
        }
        _ => Step::Next(execute_non_builtin_commands(
            tokens,
            redirections,
            job_table,
            false,
        )),
    }
}

fn start_background(
    tokens: &[String],
    segments: &[Vec<String>],
    redirections: &Redirections,
    job_table: &mut JobTable,
) {
    if segments.len() == 1 && !is_builtin(&segments[0][0]) {
        execute_non_builtin_commands(&segments[0], redirections, job_table, true);
        return;
    }

    let command_line = tokens.join(" ");
    match unsafe { libc::fork() } {
        -1 => {
            let _ = redirections.write_stderr("failed to fork background job\n");
        }
        0 => {
            let mut child_jobs = JobTable::new();
            let child_specs = Arc::new(Mutex::new(CompletionSpecs::new()));
            let mut ok = true;
            for segment in segments {
                match run_segment(segment, redirections, &mut child_jobs, &child_specs) {
                    Step::Next(true) => {}
                    Step::Next(false) | Step::Exit => {
                        ok = false;
                        break;
                    }
                }
            }
            unsafe { libc::_exit(if ok { 0 } else { 1 }) };
        }
        pid => {
            let pid = pid as u32;
            let (id, pid) = job_table.add_pid(pid, command_line);
            let _ = redirections.write_stderr(&format!("[{id}] {pid}\n"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_builtin;

    #[test]
    fn complete_is_a_shell_builtin() {
        assert!(is_builtin("complete"));
    }

    #[test]
    fn jobs_is_a_shell_builtin() {
        assert!(is_builtin("jobs"));
    }
}
