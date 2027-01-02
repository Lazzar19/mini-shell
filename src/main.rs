use std::{
    env,
    io::{ErrorKind, Read, Write},
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::PathBuf,
    process::{Child, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex},
};

use rustyline::{
    Config, Editor, Helper,
    config::{BellStyle, CompletionType},
    error::ReadlineError,
    history::{History, SearchDirection},
};

mod completion;
mod completion_spec;
mod declare;
mod history;
mod jobs;
mod parser;
mod pipeline;
mod redirection;

use completion::ShellHelper;
use completion_spec::{CompleteLine, CompletionSpecs};
use declare::{DeclareLine, Variables};
use history::{HistoryLine, SessionHistory};
use jobs::{JobTable, split_and, split_background};
use parser::{parse_command, Token};
use pipeline::split_pipeline;
use redirection::{Redirections, split_redirections};

fn history_entries(history: &dyn History) -> Vec<String> {
    (0..history.len())
        .filter_map(|index| {
            history
                .get(index, SearchDirection::Forward)
                .ok()
                .flatten()
                .map(|result| result.entry.into_owned())
        })
        .collect()
}

fn record_history<H: Helper, I: History>(
    editor: &mut Editor<H, I>,
    line: &str,
    flushed: &mut usize,
) {
    let before = editor.history().len();
    match editor.add_history_entry(line) {
        Ok(added) => {
            let after = editor.history().len();
            *flushed = history::adjust_flushed(*flushed, before, added, after);
        }
        Err(error) => eprintln!("Error adding history entry: {}", error),
    }
}

fn is_builtin(cmd: &str) -> bool {
    matches!(
        cmd,
        "echo" | "exit" | "type" | "pwd" | "cd" | "complete" | "jobs" | "history" | "declare"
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

fn change_directory(args: &[String], redirections: &Redirections) -> bool {
    let directory = if args.is_empty() || args[0] == "~" {
        let Some(home) = env::var_os("HOME") else {
            let _ = redirections.write_stderr("cd: HOME is not set\n");
            return false;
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
        false
    } else {
        true
    }
}

fn func_type(command: &str, redirections: &Redirections) -> bool {
    if is_builtin(command) {
        let _ = redirections.write_stdout(&format!("{} is shell builtin\n", command));
        return true;
    }

    match locate_executable_files(command) {
        Some(path) => {
            let _ = redirections.write_stdout(&format!("{} is {}\n", command, path.display()));
            true
        }
        None => {
            let _ = redirections.write_stderr(&format!("{}: not found\n", command));
            false
        }
    }
}

fn print_pwd(redirections: &Redirections) -> bool {
    match env::current_dir() {
        Ok(path) => {
            if let Err(error) = redirections.write_stdout(&format!("{}\n", path.display())) {
                eprintln!("stdout redirect: {error}");
                false
            } else {
                true
            }
        }
        Err(error) => {
            let message = match error.kind() {
                ErrorKind::NotFound => "pwd: No such file or directory\n".to_string(),
                _ => format!("pwd: {error}\n"),
            };
            let _ = redirections.write_stderr(&message);
            false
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
    let variables = Arc::new(Mutex::new(Variables::new()));
    let helper = ShellHelper::with_specs(Arc::clone(&specs));
    let mut job_table = JobTable::new();
    let mut editor = Editor::with_config(config).expect("Failed to create editor");
    editor.set_helper(Some(helper));
    let loaded = history::load_from_histfile();
    for line in &loaded {
        if let Err(error) = editor.add_history_entry(line) {
            eprintln!("Error adding history entry: {}", error);
        }
    }
    let mut flushed = editor.history().len();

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
                persist_history(editor.history(), flushed);
                break;
            }
            Err(err) => {
                eprintln!("Error reading line: {}", err);
                persist_history(editor.history(), flushed);
                break;
            }
        };

        let command = command.trim();
        if command.is_empty() {
            continue;
        }

        record_history(&mut editor, command, &mut flushed);

        let tokens = match parse_command(command) {
            Ok(tokens) => tokens,
            Err(error) => {
                eprintln!("parse error: {}", error);
                continue;
            }
        };

        let tokens = declare::expand_parameters(tokens, &variables.lock().unwrap());

        let (tokens, background) = match split_background(&tokens) {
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

        let mut history = SessionHistory::new(history_entries(editor.history()), flushed);
        let recorded = history.entries.len();

        if background {
            start_background(
                &tokens,
                &segments,
                &mut job_table,
                &specs,
                &variables,
                &mut history,
            );
            flushed = history.flushed;
            continue;
        }

        let mut should_exit = false;
        for segment in &segments {
            match run_and_segment(segment, &mut job_table, &specs, &variables, &mut history) {
                Step::Next(true) => {}
                Step::Next(false) => break,
                Step::Exit => {
                    should_exit = true;
                    break;
                }
            }
        }
        flushed = history.flushed;
        for line in history.entries.iter().skip(recorded) {
            record_history(&mut editor, line, &mut flushed);
        }

        if should_exit {
            persist_history(editor.history(), flushed);
            break;
        }
    }
}

fn persist_history(history: &dyn History, flushed: usize) {
    history::save_to_histfile(&history_entries(history), flushed);
}

enum Step {
    Next(bool),
    Exit,
}

enum Incoming {
    Inherit,
    Bytes(Vec<u8>),
    Pipe(ChildStdout),
}

fn apply_history(args: &[String], history: &mut SessionHistory) -> HistoryLine {
    match history::run(args, &history.entries, history.flushed) {
        HistoryLine::Append(lines) => {
            history.entries.extend(lines);
            HistoryLine::Append(Vec::new())
        }
        HistoryLine::Synced { mark_flushed } => {
            if mark_flushed {
                history.flushed = history.entries.len();
            }
            HistoryLine::Synced { mark_flushed: false }
        }
        other => other,
    }
}

fn run_and_segment(
    tokens: &[Token],
    job_table: &mut JobTable,
    specs: &Arc<Mutex<CompletionSpecs>>,
    variables: &Arc<Mutex<Variables>>,
    history: &mut SessionHistory,
) -> Step {
    let stages = match split_pipeline(tokens) {
        Ok(stages) => stages,
        Err(error) => {
            eprintln!("{error}");
            return Step::Next(false);
        }
    };

    if stages.len() == 1 {
        let (tokens, redirections) = match split_redirections(&stages[0]) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("{error}");
                return Step::Next(false);
            }
        };
        run_segment(&tokens, &redirections, job_table, specs, variables, history)
    } else {
        Step::Next(execute_pipeline(
            &stages,
            job_table,
            specs,
            variables,
            history,
        ))
    }
}

fn execute_pipeline(
    stages: &[Vec<Token>],
    job_table: &mut JobTable,
    specs: &Arc<Mutex<CompletionSpecs>>,
    variables: &Arc<Mutex<Variables>>,
    history: &mut SessionHistory,
) -> bool {
    let mut incoming = Incoming::Inherit;
    let mut children: Vec<Child> = Vec::new();
    let last_index = stages.len() - 1;

    for (index, stage) in stages.iter().enumerate() {
        let last = index == last_index;
        let (tokens, redirections) = match split_redirections(stage) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("{error}");
                wait_children(&mut children);
                return false;
            }
        };

        let Some(command) = tokens.first() else {
            eprintln!("syntax error: empty pipeline stage");
            wait_children(&mut children);
            return false;
        };

        if is_builtin(command) {
            if last {
                drain_incoming(incoming);
                let ok = match run_segment(&tokens, &redirections, job_table, specs, variables, history)
                {
                    Step::Next(ok) => ok,
                    Step::Exit => false,
                };
                wait_children(&mut children);
                return ok;
            }

            let bytes = match builtin_stdout_bytes(&tokens, job_table, specs, variables, history) {
                Ok(bytes) => bytes,
                Err(_) => {
                    wait_children(&mut children);
                    return false;
                }
            };
            drain_incoming(incoming);
            incoming = Incoming::Bytes(bytes);
            continue;
        }

        let Some(path) = locate_executable_files(command) else {
            let _ = redirections.write_stderr(&format!("{command}: command not found\n"));
            wait_children(&mut children);
            return false;
        };

        let mut process = Command::new(path);
        process.arg0(command).args(&tokens[1..]);

        let stdin_bytes = match apply_incoming_stdin(&mut process, incoming) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("{error}");
                wait_children(&mut children);
                return false;
            }
        };

        if last {
            match redirections.open_stdout() {
                Ok(Some(output_file)) => {
                    process.stdout(output_file);
                }
                Ok(None) => {}
                Err(error) => {
                    eprintln!("stdout redirect: {error}");
                    wait_children(&mut children);
                    return false;
                }
            }
        } else {
            process.stdout(Stdio::piped());
        }

        match redirections.open_stderr() {
            Ok(Some(error_file)) => {
                process.stderr(error_file);
            }
            Ok(None) => {}
            Err(error) => {
                eprintln!("stderr redirect: {error}");
                wait_children(&mut children);
                return false;
            }
        }

        let mut child = match process.spawn() {
            Ok(child) => child,
            Err(error) => {
                let _ = redirections
                    .write_stderr(&format!("failed to execute {command}: {error}\n"));
                wait_children(&mut children);
                return false;
            }
        };

        if let Some(bytes) = stdin_bytes
            && let Some(mut stdin) = child.stdin.take()
        {
            let _ = stdin.write_all(&bytes);
        }

        if last {
            let ok = child.wait().map(|status| status.success()).unwrap_or(false);
            wait_children(&mut children);
            return ok;
        }

        incoming = match child.stdout.take() {
            Some(stdout) => Incoming::Pipe(stdout),
            None => Incoming::Inherit,
        };
        children.push(child);
    }

    wait_children(&mut children);
    true
}

fn apply_incoming_stdin(
    process: &mut Command,
    incoming: Incoming,
) -> Result<Option<Vec<u8>>, String> {
    match incoming {
        Incoming::Inherit => Ok(None),
        Incoming::Bytes(bytes) => {
            process.stdin(Stdio::piped());
            Ok(Some(bytes))
        }
        Incoming::Pipe(stdout) => {
            process.stdin(Stdio::from(stdout));
            Ok(None)
        }
    }
}

fn drain_incoming(incoming: Incoming) {
    match incoming {
        Incoming::Inherit | Incoming::Bytes(_) => {}
        Incoming::Pipe(mut stdout) => {
            let mut discarded = Vec::new();
            let _ = stdout.read_to_end(&mut discarded);
        }
    }
}

fn wait_children(children: &mut Vec<Child>) {
    for mut child in children.drain(..) {
        let _ = child.wait();
    }
}

fn builtin_stdout_bytes(
    tokens: &[String],
    job_table: &mut JobTable,
    specs: &Arc<Mutex<CompletionSpecs>>,
    variables: &Arc<Mutex<Variables>>,
    history: &mut SessionHistory,
) -> Result<Vec<u8>, ()> {
    let command = tokens[0].as_str();
    match command {
        "echo" => Ok(format!("{}\n", tokens[1..].join(" ")).into_bytes()),
        "pwd" => match env::current_dir() {
            Ok(path) => Ok(format!("{}\n", path.display()).into_bytes()),
            Err(error) => {
                let message = match error.kind() {
                    ErrorKind::NotFound => "pwd: No such file or directory\n".to_string(),
                    _ => format!("pwd: {error}\n"),
                };
                let _ = std::io::stderr().write_all(message.as_bytes());
                Ok(Vec::new())
            }
        },
        "type" => {
            let mut output = Vec::new();
            for arg in &tokens[1..] {
                if is_builtin(arg) {
                    output.extend(format!("{arg} is shell builtin\n").into_bytes());
                } else if let Some(path) = locate_executable_files(arg) {
                    output.extend(format!("{arg} is {}\n", path.display()).into_bytes());
                } else {
                    let _ = std::io::stderr().write_all(format!("{arg}: not found\n").as_bytes());
                }
            }
            Ok(output)
        }
        "cd" => {
            change_directory(&tokens[1..], &Redirections::none());
            Ok(Vec::new())
        }
        "jobs" => Ok(job_table.list().into_bytes()),
        "history" => match apply_history(&tokens[1..], history) {
            HistoryLine::Stdout(listing) => Ok(listing.into_bytes()),
            HistoryLine::Append(_) | HistoryLine::Synced { .. } => Ok(Vec::new()),
            HistoryLine::Stderr(error) => {
                let _ = std::io::stderr().write_all(error.as_bytes());
                Err(())
            }
        },
        "declare" => collect_declare(&tokens[1..], variables),
        "complete" => {
            let mut output = Vec::new();
            for line in completion_spec::run(&tokens[1..], &mut specs.lock().unwrap()) {
                match line {
                    CompleteLine::Stdout(text) => output.extend(text.into_bytes()),
                    CompleteLine::Stderr(text) => {
                        let _ = std::io::stderr().write_all(text.as_bytes());
                    }
                }
            }
            Ok(output)
        }
        "exit" => Ok(Vec::new()),
        _ => Err(()),
    }
}

fn collect_declare(
    args: &[String],
    variables: &Arc<Mutex<Variables>>,
) -> Result<Vec<u8>, ()> {
    let mut output = Vec::new();
    let (lines, ok) = declare::run(args, &mut variables.lock().unwrap());
    for line in lines {
        match line {
            DeclareLine::Stdout(text) => output.extend(text.into_bytes()),
            DeclareLine::Stderr(text) => {
                let _ = std::io::stderr().write_all(text.as_bytes());
            }
        }
    }
    if ok {
        Ok(output)
    } else {
        Err(())
    }
}

fn run_segment(
    tokens: &[String],
    redirections: &Redirections,
    job_table: &mut JobTable,
    specs: &Arc<Mutex<CompletionSpecs>>,
    variables: &Arc<Mutex<Variables>>,
    history: &mut SessionHistory,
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
            let mut ok = true;
            for arg in &tokens[1..] {
                if !func_type(arg, redirections) {
                    ok = false;
                }
            }
            Step::Next(ok)
        }
        "pwd" => Step::Next(print_pwd(redirections)),
        "cd" => Step::Next(change_directory(&tokens[1..], redirections)),
        "jobs" => {
            let listing = job_table.list();
            if !listing.is_empty()
                && let Err(error) = redirections.write_stdout(&listing)
            {
                eprintln!("stdout redirect: {}", error);
            }
            Step::Next(true)
        }
        "history" => match apply_history(&tokens[1..], history) {
            HistoryLine::Stdout(listing) => {
                if !listing.is_empty()
                    && let Err(error) = redirections.write_stdout(&listing)
                {
                    eprintln!("stdout redirect: {}", error);
                    return Step::Next(false);
                }
                Step::Next(true)
            }
            HistoryLine::Append(_) | HistoryLine::Synced { .. } => Step::Next(true),
            HistoryLine::Stderr(error) => {
                if let Err(write_error) = redirections.write_stderr(&error) {
                    eprintln!("history: {write_error}");
                }
                Step::Next(false)
            }
        },
        "declare" => {
            let (lines, ok) = declare::run(&tokens[1..], &mut variables.lock().unwrap());
            for line in lines {
                let result = match &line {
                    DeclareLine::Stdout(text) => redirections.write_stdout(text),
                    DeclareLine::Stderr(text) => redirections.write_stderr(text),
                };
                if let Err(error) = result {
                    eprintln!("declare: {error}");
                    return Step::Next(false);
                }
            }
            Step::Next(ok)
        },
        "complete" => {
            let mut ok = true;
            for line in completion_spec::run(&tokens[1..], &mut specs.lock().unwrap()) {
                let result = match &line {
                    CompleteLine::Stdout(text) => redirections.write_stdout(text),
                    CompleteLine::Stderr(text) => {
                        ok = false;
                        redirections.write_stderr(text)
                    }
                };
                if let Err(error) = result {
                    eprintln!("complete: {error}");
                    return Step::Next(false);
                }
            }
            Step::Next(ok)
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
    tokens: &[Token],
    segments: &[Vec<Token>],
    job_table: &mut JobTable,
    specs: &Arc<Mutex<CompletionSpecs>>,
    variables: &Arc<Mutex<Variables>>,
    history: &mut SessionHistory,
) {
    if segments.len() == 1
        && let Ok(stages) = split_pipeline(&segments[0])
        && stages.len() == 1
        && let Ok((command_tokens, redirections)) = split_redirections(&stages[0])
        && command_tokens
            .first()
            .is_some_and(|command| !is_builtin(command))
    {
        execute_non_builtin_commands(&command_tokens, &redirections, job_table, true);
        return;
    }

    let command_line = tokens
        .iter()
        .map(Token::display_text)
        .collect::<Vec<_>>()
        .join(" ");
    match unsafe { libc::fork() } {
        -1 => {
            eprintln!("failed to fork background job");
        }
        0 => {
            let mut child_jobs = JobTable::new();
            let mut child_history = history.clone();
            let mut ok = true;
            for segment in segments {
                match run_and_segment(
                    segment,
                    &mut child_jobs,
                    specs,
                    variables,
                    &mut child_history,
                ) {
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
            eprintln!("[{id}] {pid}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        builtin_stdout_bytes, is_builtin, CompletionSpecs, JobTable, SessionHistory, Variables,
    };
    use std::sync::{Arc, Mutex};

    #[test]
    fn complete_is_a_shell_builtin() {
        assert!(is_builtin("complete"));
    }

    #[test]
    fn jobs_is_a_shell_builtin() {
        assert!(is_builtin("jobs"));
    }

    #[test]
    fn history_is_a_shell_builtin() {
        assert!(is_builtin("history"));
    }

    #[test]
    fn declare_is_a_shell_builtin() {
        assert!(is_builtin("declare"));
    }

    #[test]
    fn echo_in_a_pipeline_writes_a_trailing_newline() {
        let mut job_table = JobTable::new();
        let specs = Arc::new(Mutex::new(CompletionSpecs::new()));
        let output = builtin_stdout_bytes(
            &["echo".to_string(), "apple-orange".to_string()],
            &mut job_table,
            &specs,
            &Arc::new(Mutex::new(Variables::new())),
            &mut SessionHistory::new(Vec::new(), 0),
        )
        .unwrap();
        assert_eq!(output, b"apple-orange\n");
    }

    #[test]
    fn type_in_a_pipeline_still_reports_builtins() {
        let mut job_table = JobTable::new();
        let specs = Arc::new(Mutex::new(CompletionSpecs::new()));
        let output = builtin_stdout_bytes(
            &["type".to_string(), "exit".to_string()],
            &mut job_table,
            &specs,
            &Arc::new(Mutex::new(Variables::new())),
            &mut SessionHistory::new(Vec::new(), 0),
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(output).unwrap(),
            "exit is shell builtin\n"
        );
    }
}
