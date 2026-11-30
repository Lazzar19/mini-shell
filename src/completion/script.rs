use std::process::{Command, Stdio};

/// Arguments passed to a completer registered with `complete -C`.
///
/// `argv[1]` is the command name, `argv[2]` the word under the cursor, and
/// `argv[3]` the word immediately before it, or an empty string when none.
pub struct Args<'a> {
    pub command: &'a str,
    pub current: &'a str,
    pub previous: &'a str,
    pub line: &'a str,
    pub point: usize,
}

pub fn args<'a>(
    before_word: &'a str,
    prefix: &'a str,
    line: &'a str,
    point: usize,
) -> Option<Args<'a>> {
    let command = before_word.split_whitespace().next()?;
    let previous = before_word.split_whitespace().next_back().unwrap_or("");
    Some(Args {
        command,
        current: prefix,
        previous,
        line,
        point,
    })
}

/// Runs a registered completer and keeps stdout lines that match `prefix`.
pub fn candidates(completer: &str, invocation: Args<'_>) -> Vec<String> {
    let Ok(output) = Command::new(completer)
        .arg(invocation.command)
        .arg(invocation.current)
        .arg(invocation.previous)
        .env("COMP_LINE", invocation.line)
        .env("COMP_POINT", invocation.point.to_string())
        .stdin(Stdio::null())
        .output()
    else {
        return Vec::new();
    };

    let Ok(text) = String::from_utf8(output.stdout) else {
        return Vec::new();
    };

    from_stdout(&text, invocation.current)
}

fn from_stdout(text: &str, prefix: &str) -> Vec<String> {
    let mut names: Vec<String> = text
        .lines()
        .map(|line| line.trim_end_matches('\r').trim())
        .filter(|line| !line.is_empty() && line.starts_with(prefix))
        .filter(|line| !line.contains(char::is_whitespace))
        .map(str::to_string)
        .collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

    use super::{Args, args, candidates, from_stdout};
    use crate::completion::multiple::{AmbiguousTab, ambiguous_tab};
    use crate::completion::partial::insertion;

    #[test]
    fn passes_command_current_word_and_previous_word() {
        let invocation = args("git remote", "set", "git remote set", 14).unwrap();
        assert_eq!(invocation.command, "git");
        assert_eq!(invocation.current, "set");
        assert_eq!(invocation.previous, "remote");
    }

    #[test]
    fn previous_word_is_the_command_when_completing_the_first_argument() {
        let invocation = args("git", "re", "git re", 6).unwrap();
        assert_eq!(invocation.command, "git");
        assert_eq!(invocation.current, "re");
        assert_eq!(invocation.previous, "git");
    }

    #[test]
    fn skips_the_completer_when_there_is_no_command() {
        assert!(args("", "set", "set", 3).is_none());
    }

    #[test]
    fn forwards_the_three_arguments_to_the_completer() {
        let directory = temp_dir("argv");
        let capture = directory.join("argv.txt");
        let script = write_script(
            &directory,
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"$1\" \"$2\" \"$3\" > '{}'\n",
                capture.display()
            ),
        );

        let _ = candidates(
            script.to_str().unwrap(),
            invocation("git", "set", "remote", "git remote set", 14),
        );
        let recorded = fs::read_to_string(&capture).unwrap();
        assert_eq!(recorded, "git\nset\nremote\n");

        let _ = candidates(
            script.to_str().unwrap(),
            invocation("git", "set", "", "git set", 7),
        );
        let recorded = fs::read_to_string(&capture).unwrap();
        assert_eq!(recorded, "git\nset\n\n");

        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn sets_comp_line_and_comp_point() {
        let directory = temp_dir("comp-env");
        let capture = directory.join("env.txt");
        let script = write_script(
            &directory,
            &format!(
                "#!/bin/sh\nprintf '%s\\n%s\\n' \"$COMP_LINE\" \"$COMP_POINT\" > '{}'\n",
                capture.display()
            ),
        );

        let _ = candidates(
            script.to_str().unwrap(),
            invocation("git", "ad", "git", "git ad", 6),
        );
        assert_eq!(fs::read_to_string(&capture).unwrap(), "git ad\n6\n");

        let _ = candidates(
            script.to_str().unwrap(),
            invocation("git", "ad", "git", "git ad extra", 6),
        );
        assert_eq!(fs::read_to_string(&capture).unwrap(), "git ad extra\n6\n");

        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn completer_can_filter_candidates_by_the_current_word() {
        let directory = temp_dir("filter");
        let script = write_script(
            &directory,
            "#!/bin/sh\nfor word in add set-url show; do\n  case \"$word\" in\n    \"$2\"*) printf '%s\\n' \"$word\" ;;\n  esac\ndone\n",
        );

        let names = candidates(
            script.to_str().unwrap(),
            invocation("git", "set", "remote", "git remote set", 14),
        );
        assert_eq!(names, vec!["set-url".to_string()]);
        assert_eq!(insertion("set", &names).as_deref(), Some("set-url "));

        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn uses_each_stdout_line_as_a_candidate() {
        let directory = temp_dir("lines");
        let script = write_script(&directory, "#!/bin/sh\nprintf 'run\\nbuild\\n'\n");

        let names = candidates(
            script.to_str().unwrap(),
            invocation("docker", "", "docker", "docker ", 7),
        );
        assert_eq!(names, vec!["build".to_string(), "run".to_string()]);
        assert_eq!(
            insertion(
                "",
                &candidates(
                    script.to_str().unwrap(),
                    invocation("docker", "r", "docker", "docker r", 8),
                )
            )
            .as_deref(),
            Some("run ")
        );

        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn lists_multiple_candidates_alphabetically_when_they_share_no_extra_prefix() {
        let names = from_stdout("add \ncommit \npush\n", "");
        assert_eq!(
            names,
            vec!["add".to_string(), "commit".to_string(), "push".to_string()]
        );
        assert_eq!(insertion("", &names), None);
        assert!(matches!(ambiguous_tab(&names, false), AmbiguousTab::Bell));
        match ambiguous_tab(&names, true) {
            AmbiguousTab::Show(line) => assert_eq!(line, "add  commit  push"),
            AmbiguousTab::Bell => panic!("later tabs should list matches"),
        }
    }

    #[test]
    fn completes_completer_output_to_the_longest_common_prefix() {
        let names = from_stdout("checkout\ncherry-pick\n", "c");
        assert_eq!(
            names,
            vec!["checkout".to_string(), "cherry-pick".to_string()]
        );
        assert_eq!(insertion("c", &names).as_deref(), Some("che"));

        let names = from_stdout("checkout\ncherry-pick\n", "chec");
        assert_eq!(names, vec!["checkout".to_string()]);
        assert_eq!(insertion("chec", &names).as_deref(), Some("checkout "));
    }

    #[test]
    fn empty_stdout_yields_no_candidates() {
        let directory = temp_dir("empty");
        let script = write_script(&directory, "#!/bin/sh\nexit 0\n");

        assert!(
            candidates(
                script.to_str().unwrap(),
                invocation("docker", "xyz", "docker", "docker xyz", 10),
            )
            .is_empty()
        );

        let _ = fs::remove_dir_all(&directory);
    }

    fn invocation<'a>(
        command: &'a str,
        current: &'a str,
        previous: &'a str,
        line: &'a str,
        point: usize,
    ) -> Args<'a> {
        Args {
            command,
            current,
            previous,
            line,
            point,
        }
    }

    fn temp_dir(label: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "mini-shell-completer-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn write_script(directory: &std::path::Path, body: &str) -> PathBuf {
        let script = directory.join("completer");
        fs::write(&script, body).unwrap();
        let mut permissions = fs::metadata(&script).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).unwrap();
        script
    }
}
