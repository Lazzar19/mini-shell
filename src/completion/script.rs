use std::process::{Command, Stdio};

/// Runs a registered completer and keeps stdout lines that match `prefix`.
pub fn candidates(completer: &str, prefix: &str, command: &str, previous: &str) -> Vec<String> {
    let Ok(output) = Command::new(completer)
        .arg(command)
        .arg(prefix)
        .arg(previous)
        .stdin(Stdio::null())
        .output()
    else {
        return Vec::new();
    };

    let Ok(text) = String::from_utf8(output.stdout) else {
        return Vec::new();
    };

    let mut names: Vec<String> = text
        .lines()
        .map(|line| line.trim_end_matches('\r'))
        .filter(|line| !line.is_empty() && line.starts_with(prefix))
        .filter(|line| !line.contains(char::is_whitespace))
        .map(str::to_string)
        .collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt};

    use super::candidates;
    use crate::completion::partial::insertion;

    #[test]
    fn uses_each_stdout_line_as_a_candidate() {
        let directory =
            std::env::temp_dir().join(format!("mini-shell-completer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        let script = directory.join("completer");
        fs::write(&script, "#!/bin/sh\nprintf 'run\\nbuild\\n'\n").unwrap();
        let mut permissions = fs::metadata(&script).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).unwrap();

        let names = candidates(script.to_str().unwrap(), "", "docker", "docker");
        assert_eq!(names, vec!["build".to_string(), "run".to_string()]);
        assert_eq!(
            insertion(
                "",
                &candidates(script.to_str().unwrap(), "r", "docker", "docker")
            )
            .as_deref(),
            Some("run ")
        );

        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn empty_stdout_yields_no_candidates() {
        let directory =
            std::env::temp_dir().join(format!("mini-shell-completer-empty-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        let script = directory.join("completer");
        fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        let mut permissions = fs::metadata(&script).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).unwrap();

        assert!(candidates(script.to_str().unwrap(), "xyz", "docker", "docker").is_empty());

        let _ = fs::remove_dir_all(&directory);
    }
}
