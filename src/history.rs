use std::{fs, io::ErrorKind};

#[derive(Debug)]
pub enum HistoryLine {
    Stdout(String),
    Stderr(String),
    Append(Vec<String>),
}

pub fn run(args: &[String], entries: &[String]) -> HistoryLine {
    match args {
        [] => HistoryLine::Stdout(format_range(entries, 0)),
        [flag] if flag == "-r" || flag == "-w" => {
            HistoryLine::Stderr(format!("history: {flag}: option requires an argument\n"))
        }
        [flag, path] if flag == "-r" => match read_history_file(path) {
            Ok(lines) => HistoryLine::Append(lines),
            Err(error) => HistoryLine::Stderr(error),
        },
        [flag, path] if flag == "-w" => match write_history_file(path, entries) {
            Ok(()) => HistoryLine::Stdout(String::new()),
            Err(error) => HistoryLine::Stderr(error),
        },
        [flag, _, ..] if flag == "-r" || flag == "-w" => {
            HistoryLine::Stderr("history: too many arguments\n".to_string())
        }
        [count] => match count.parse::<usize>() {
            Ok(count) => HistoryLine::Stdout(format_last(entries, count)),
            Err(_) => HistoryLine::Stderr(format!("history: {count}: numeric argument required\n")),
        },
        _ => HistoryLine::Stderr("history: too many arguments\n".to_string()),
    }
}

fn read_history_file(path: &str) -> Result<Vec<String>, String> {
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

fn write_history_file(path: &str, entries: &[String]) -> Result<(), String> {
    let mut contents = entries.join("\n");
    if !entries.is_empty() {
        contents.push('\n');
    }

    fs::write(path, contents).map_err(|error| match error.kind() {
        ErrorKind::NotFound => format!("history: {path}: No such file or directory\n"),
        ErrorKind::PermissionDenied => format!("history: {path}: Permission denied\n"),
        _ => format!("history: {path}: {error}\n"),
    })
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
    use super::{run, HistoryLine};
    use std::fs;

    fn stdout(args: &[&str], entries: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|value| (*value).to_string()).collect();
        let entries: Vec<String> = entries.iter().map(|value| (*value).to_string()).collect();
        match run(&args, &entries) {
            HistoryLine::Stdout(listing) => listing,
            HistoryLine::Stderr(error) => panic!("unexpected stderr: {error}"),
            HistoryLine::Append(lines) => panic!("unexpected append: {lines:?}"),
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
        match run(&["two".to_string()], &[]) {
            HistoryLine::Stderr(error) => {
                assert_eq!(error, "history: two: numeric argument required\n");
            }
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn read_requires_a_filename() {
        match run(&["-r".to_string()], &[]) {
            HistoryLine::Stderr(error) => {
                assert_eq!(error, "history: -r: option requires an argument\n");
            }
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn read_appends_non_empty_lines_from_the_file() {
        let path = temp_history_file("append", "echo hello\n\necho world\n");
        match run(&["-r".to_string(), path.display().to_string()], &[]) {
            HistoryLine::Append(lines) => {
                assert_eq!(lines, vec!["echo hello".to_string(), "echo world".to_string()]);
            }
            other => panic!("unexpected result: {other:?}"),
        }
        let _ = fs::remove_file(path);
    }

    #[test]
    fn write_requires_a_filename() {
        match run(&["-w".to_string()], &[]) {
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

        match run(&["-w".to_string(), path.display().to_string()], &entries) {
            HistoryLine::Stdout(listing) => assert!(listing.is_empty()),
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
    fn read_reports_a_missing_file() {
        match run(
            &["-r".to_string(), "/no/such/history/file".to_string()],
            &[],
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
}
