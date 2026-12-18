pub enum HistoryLine {
    Stdout(String),
    Stderr(String),
}

pub fn run(args: &[String], entries: &[String]) -> HistoryLine {
    match args {
        [] => HistoryLine::Stdout(format_range(entries, 0)),
        [count] => match count.parse::<usize>() {
            Ok(count) => HistoryLine::Stdout(format_last(entries, count)),
            Err(_) => HistoryLine::Stderr(format!("history: {count}: numeric argument required\n")),
        },
        _ => HistoryLine::Stderr("history: too many arguments\n".to_string()),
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
    use super::{run, HistoryLine};

    fn stdout(args: &[&str], entries: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|value| (*value).to_string()).collect();
        let entries: Vec<String> = entries.iter().map(|value| (*value).to_string()).collect();
        match run(&args, &entries) {
            HistoryLine::Stdout(listing) => listing,
            HistoryLine::Stderr(error) => panic!("unexpected stderr: {error}"),
        }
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
            HistoryLine::Stdout(listing) => panic!("unexpected stdout: {listing}"),
        }
    }
}
