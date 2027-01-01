use std::{
    env,
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::Path,
};

#[derive(Debug)]
pub enum HistoryLine {
    Stdout(String),
    Stderr(String),
    Append(Vec<String>),
    Synced { mark_flushed: bool },
}

#[derive(Clone)]
pub struct SessionHistory {
    pub entries: Vec<String>,
    pub flushed: usize,
}

impl SessionHistory {
    pub fn new(entries: Vec<String>, flushed: usize) -> Self {
        Self { entries, flushed }
    }
}

pub fn histfile_path() -> Option<String> {
    env::var("HISTFILE").ok().filter(|path| !path.is_empty())
}

pub fn load_from_histfile() -> Vec<String> {
    let Some(path) = histfile_path() else {
        return Vec::new();
    };
    read_history_file(&path).unwrap_or_default()
}

pub fn save_to_histfile(entries: &[String], flushed: usize) {
    let Some(path) = histfile_path() else {
        return;
    };
    let start = flushed.min(entries.len());
    let _ = append_history_file(&path, &entries[start..]);
}

pub fn adjust_flushed(flushed: usize, before: usize, added: bool, after: usize) -> usize {
    if !added {
        return flushed;
    }
    let dropped = before.saturating_add(1).saturating_sub(after);
    flushed.saturating_sub(dropped)
}

fn is_histfile(path: &str) -> bool {
    histfile_path().is_some_and(|histfile| Path::new(&histfile) == Path::new(path))
}

fn is_file_flag(flag: &str) -> bool {
    matches!(flag, "-r" | "-w" | "-a")
}

pub fn run(args: &[String], entries: &[String], flushed: usize) -> HistoryLine {
    match args {
        [] => HistoryLine::Stdout(format_range(entries, 0)),
        [flag] if is_file_flag(flag) => {
            HistoryLine::Stderr(format!("history: {flag}: option requires an argument\n"))
        }
        [flag, path] if flag == "-r" => match read_history_file(path) {
            Ok(lines) => HistoryLine::Append(lines),
            Err(error) => HistoryLine::Stderr(error),
        },
        [flag, path] if flag == "-w" => match write_history_file(path, entries) {
            Ok(()) => HistoryLine::Synced {
                mark_flushed: is_histfile(path),
            },
            Err(error) => HistoryLine::Stderr(error),
        },
        [flag, path] if flag == "-a" => {
            let start = flushed.min(entries.len());
            match append_history_file(path, &entries[start..]) {
                Ok(()) => HistoryLine::Synced {
                    mark_flushed: is_histfile(path),
                },
                Err(error) => HistoryLine::Stderr(error),
            }
        }
        [flag, _, ..] if is_file_flag(flag) => {
            HistoryLine::Stderr("history: too many arguments\n".to_string())
        }
        [count] => match count.parse::<usize>() {
            Ok(count) => HistoryLine::Stdout(format_last(entries, count)),
            Err(_) => HistoryLine::Stderr(format!("history: {count}: numeric argument required\n")),
        },
        _ => HistoryLine::Stderr("history: too many arguments\n".to_string()),
    }
}

pub(crate) fn read_history_file(path: &str) -> Result<Vec<String>, String> {
    let contents = fs::read_to_string(path).map_err(|error| match error.kind() {
        ErrorKind::NotFound => format!("history: {path}: No such file or directory\n"),
        ErrorKind::PermissionDenied => format!("history: {path}: Permission denied\n"),
        _ => format!("history: {path}: {error}\n"),
    })?;

    Ok(contents
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect())
}

pub(crate) fn write_history_file(path: &str, entries: &[String]) -> Result<(), String> {
    let mut contents = entries.join("\n");
    if !entries.is_empty() {
        contents.push('\n');
    }

    fs::write(path, contents).map_err(|error| file_error(path, error))
}

fn append_history_file(path: &str, entries: &[String]) -> Result<(), String> {
    if entries.is_empty() {
        if !Path::new(path).exists() {
            fs::write(path, "").map_err(|error| file_error(path, error))?;
        }
        return Ok(());
    }

    let needs_leading_newline = match fs::read(path) {
        Ok(bytes) => !bytes.is_empty() && !bytes.ends_with(b"\n"),
        Err(error) if error.kind() == ErrorKind::NotFound => false,
        Err(error) => return Err(file_error(path, error)),
    };

    let mut chunk = String::new();
    if needs_leading_newline {
        chunk.push('\n');
    }
    chunk.push_str(&entries.join("\n"));
    chunk.push('\n');

    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(chunk.as_bytes()))
        .map_err(|error| file_error(path, error))
}

fn file_error(path: &str, error: std::io::Error) -> String {
    match error.kind() {
        ErrorKind::NotFound => format!("history: {path}: No such file or directory\n"),
        ErrorKind::PermissionDenied => format!("history: {path}: Permission denied\n"),
        _ => format!("history: {path}: {error}\n"),
    }
}

fn format_last(entries: &[String], count: usize) -> String {
    let start = entries.len().saturating_sub(count);
    format_range(entries, start)
}

fn format_range(entries: &[String], start: usize) -> String {
    entries
        .get(start..)
        .unwrap_or(&[])
        .iter()
        .enumerate()
        .map(|(offset, command)| format!("{:>5}  {}\n", start + offset + 1, command))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{adjust_flushed, run, HistoryLine};
    use std::fs;

    fn stdout(args: &[&str], entries: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|value| (*value).to_string()).collect();
        let entries: Vec<String> = entries.iter().map(|value| (*value).to_string()).collect();
        match run(&args, &entries, 0) {
            HistoryLine::Stdout(listing) => listing,
            HistoryLine::Stderr(error) => panic!("unexpected stderr: {error}"),
            HistoryLine::Append(lines) => panic!("unexpected append: {lines:?}"),
            HistoryLine::Synced { .. } => panic!("unexpected sync"),
        }
    }

    fn temp_history_file(label: &str, contents: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "mini-shell-history-r-{}-{}",
            label,
            std::process::id()
        ));
        fs::write(&path, contents).unwrap();
        path
    }

    #[test]
    fn numbers_each_previous_command() {
        assert_eq!(
            stdout(
                &[],
                &["echo hello", "echo world", "invalid_command", "history"]
            ),
            "    1  echo hello\n    2  echo world\n    3  invalid_command\n    4  history\n"
        );
    }

    #[test]
    fn last_n_keeps_original_numbers() {
        assert_eq!(
            stdout(
                &["2"],
                &[
                    "echo one",
                    "echo two",
                    "echo three",
                    "echo four",
                    "echo test",
                    "echo hello",
                ]
            ),
            "    5  echo test\n    6  echo hello\n"
        );
    }

    #[test]
    fn last_n_larger_than_history_prints_all() {
        assert_eq!(
            stdout(&["10"], &["echo test", "echo hello"]),
            "    1  echo test\n    2  echo hello\n"
        );
    }

    #[test]
    fn empty_history_prints_nothing() {
        assert_eq!(stdout(&[], &[]), "");
    }

    #[test]
    fn rejects_a_non_numeric_count() {
        match run(&["two".to_string()], &[], 0) {
            HistoryLine::Stderr(error) => {
                assert_eq!(error, "history: two: numeric argument required\n");
            }
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn read_requires_a_filename() {
        match run(&["-r".to_string()], &[], 0) {
            HistoryLine::Stderr(error) => {
                assert_eq!(error, "history: -r: option requires an argument\n");
            }
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn read_appends_non_empty_lines_from_the_file() {
        let path = temp_history_file("append", "echo hello\n\necho world\n");
        match run(&["-r".to_string(), path.display().to_string()], &[], 0) {
            HistoryLine::Append(lines) => {
                assert_eq!(lines, vec!["echo hello".to_string(), "echo world".to_string()]);
            }
            other => panic!("unexpected result: {other:?}"),
        }
        let _ = fs::remove_file(path);
    }

    #[test]
    fn write_requires_a_filename() {
        match run(&["-w".to_string()], &[], 0) {
            HistoryLine::Stderr(error) => {
                assert_eq!(error, "history: -w: option requires an argument\n");
            }
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn write_creates_a_file_with_a_trailing_newline() {
        let path = std::env::temp_dir().join(format!(
            "mini-shell-history-w-{}-{}",
            "create",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);
        let entries = [
            "echo hello".to_string(),
            "echo world".to_string(),
            format!("history -w {}", path.display()),
        ];

        match run(&["-w".to_string(), path.display().to_string()], &entries, 0) {
            HistoryLine::Synced { mark_flushed } => assert!(!mark_flushed),
            other => panic!("unexpected result: {other:?}"),
        }

        let written = fs::read_to_string(&path).unwrap();
        assert_eq!(
            written,
            format!(
                "echo hello\necho world\nhistory -w {}\n",
                path.display()
            )
        );
        assert!(written.ends_with('\n'));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn append_requires_a_filename() {
        match run(&["-a".to_string()], &[], 0) {
            HistoryLine::Stderr(error) => {
                assert_eq!(error, "history: -a: option requires an argument\n");
            }
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn append_adds_unflushed_commands_and_keeps_a_trailing_newline() {
        let path = temp_history_file(
            "append-new",
            "echo initial_command_1\necho initial_command_2\n",
        );
        let write_command = format!("history -a {}", path.display());
        let entries = [
            "echo new_command".to_string(),
            write_command.clone(),
        ];

        match run(&["-a".to_string(), path.display().to_string()], &entries, 0) {
            HistoryLine::Synced { mark_flushed } => assert!(!mark_flushed),
            other => panic!("unexpected result: {other:?}"),
        }

        let written = fs::read_to_string(&path).unwrap();
        assert_eq!(
            written,
            format!("echo initial_command_1\necho initial_command_2\necho new_command\n{write_command}\n")
        );
        assert!(written.ends_with('\n'));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn append_skips_commands_already_flushed() {
        let path = temp_history_file("append-skip", "echo old\n");
        let first = format!("history -a {}", path.display());
        let entries = vec![
            "echo old".to_string(),
            first.clone(),
            "echo newer".to_string(),
            first.clone(),
        ];

        match run(&["-a".to_string(), path.display().to_string()], &entries, 2) {
            HistoryLine::Synced { mark_flushed } => assert!(!mark_flushed),
            other => panic!("unexpected result: {other:?}"),
        }

        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!("echo old\necho newer\n{first}\n")
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn read_reports_a_missing_file() {
        match run(
            &["-r".to_string(), "/no/such/history/file".to_string()],
            &[],
            0,
        ) {
            HistoryLine::Stderr(error) => {
                assert_eq!(
                    error,
                    "history: /no/such/history/file: No such file or directory\n"
                );
            }
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn flushed_index_follows_eviction_from_the_front() {
        assert_eq!(adjust_flushed(100, 100, true, 100), 99);
        assert_eq!(adjust_flushed(90, 100, true, 100), 89);
        assert_eq!(adjust_flushed(5, 5, true, 6), 5);
        assert_eq!(adjust_flushed(10, 10, false, 10), 10);
    }
}
