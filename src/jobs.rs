use std::process::Child;

enum Handle {
    Child(Child),
    Pid(u32),
}

pub struct Job {
    pub id: usize,
    pub command: String,
    handle: Handle,
}

#[derive(Default)]
pub struct JobTable {
    jobs: Vec<Job>,
}

impl JobTable {
    pub fn new() -> Self {
        Self { jobs: Vec::new() }
    }

    pub fn add(&mut self, child: Child, command: String) -> (usize, u32) {
        let pid = child.id();
        self.push(Handle::Child(child), command, pid)
    }

    pub fn add_pid(&mut self, pid: u32, command: String) -> (usize, u32) {
        self.push(Handle::Pid(pid), command, pid)
    }

    fn push(&mut self, handle: Handle, command: String, pid: u32) -> (usize, u32) {
        let id = self.smallest_unused_id();
        self.jobs.push(Job {
            id,
            command,
            handle,
        });
        self.jobs.sort_by_key(|job| job.id);
        (id, pid)
    }

    fn smallest_unused_id(&self) -> usize {
        let mut candidate = 1;
        while self.jobs.iter().any(|job| job.id == candidate) {
            candidate += 1;
        }
        candidate
    }

    /// Drop finished jobs and return their `Done` lines. Running jobs stay in the table.
    pub fn reap(&mut self) -> String {
        self.report(false)
    }

    /// List every job. Finished jobs print `Done` once, then leave the table.
    pub fn list(&mut self) -> String {
        self.report(true)
    }

    fn report(&mut self, include_running: bool) -> String {
        let running: Vec<bool> = self.jobs.iter_mut().map(Job::is_running).collect();
        let last = self.jobs.len().saturating_sub(1);
        let listing = self
            .jobs
            .iter()
            .zip(running.iter().copied())
            .enumerate()
            .filter(|(_, (_, still_running))| include_running || !still_running)
            .map(|(index, (job, still_running))| job.line(marker(index, last), still_running))
            .collect();

        let mut index = 0;
        self.jobs.retain(|_| {
            let keep = running[index];
            index += 1;
            keep
        });

        listing
    }
}

fn marker(index: usize, last: usize) -> char {
    if index == last {
        '+'
    } else if index + 1 == last {
        '-'
    } else {
        ' '
    }
}

impl Job {
    fn line(&self, marker: char, still_running: bool) -> String {
        if still_running {
            format!(
                "[{}]{}  {:<24}{} &\n",
                self.id, marker, "Running", self.command
            )
        } else {
            format!("[{}]{}  {:<24}{}\n", self.id, marker, "Done", self.command)
        }
    }

    fn is_running(&mut self) -> bool {
        match &mut self.handle {
            Handle::Child(child) => child.try_wait().ok().flatten().is_none(),
            Handle::Pid(pid) => {
                let mut status = 0;
                match unsafe { libc::waitpid(*pid as i32, &mut status, libc::WNOHANG) } {
                    0 => true,
                    _ => false,
                }
            }
        }
    }
}

pub fn split_background(tokens: &[crate::parser::Token]) -> Result<(Vec<crate::parser::Token>, bool), String> {
    if tokens.last().is_some_and(|token| token.is_operator("&")) {
        let command = tokens[..tokens.len() - 1].to_vec();
        if command.is_empty() {
            return Err("syntax error: unexpected end of file after '&'".to_string());
        }
        if command.iter().any(|token| token.is_operator("&")) {
            return Err("syntax error: '&' is only allowed at the end of a command".to_string());
        }
        return Ok((command, true));
    }

    if tokens.iter().any(|token| token.is_operator("&")) {
        return Err("syntax error: '&' is only allowed at the end of a command".to_string());
    }

    Ok((tokens.to_vec(), false))
}

pub fn split_and(tokens: &[crate::parser::Token]) -> Result<Vec<Vec<crate::parser::Token>>, String> {
    let mut segments = Vec::new();
    let mut current = Vec::new();

    for token in tokens {
        if token.is_operator("&&") {
            if current.is_empty() {
                return Err("syntax error: unexpected '&&'".to_string());
            }
            segments.push(std::mem::take(&mut current));
        } else {
            current.push(token.clone());
        }
    }

    if current.is_empty() {
        return Err("syntax error: unexpected end of file after '&&'".to_string());
    }

    segments.push(current);
    Ok(segments)
}

#[cfg(test)]
mod tests {
    use super::{split_and, split_background};
    use crate::parser::Token;

    fn tokens(values: &[&str]) -> Vec<Token> {
        values.iter().copied().map(Token::from_lexeme).collect()
    }

    #[test]
    fn detects_a_trailing_ampersand() {
        let (command, background) = split_background(&tokens(&["sleep", "15", "&"])).unwrap();
        assert_eq!(command, tokens(&["sleep", "15"]));
        assert!(background);
    }

    #[test]
    fn empty_job_table_lists_nothing() {
        let mut table = super::JobTable::new();
        assert!(table.list().is_empty());
    }

    #[test]
    fn recycles_job_numbers_when_the_table_is_empty() {
        let mut table = super::JobTable::new();
        let (first, _) = table.add(
            std::process::Command::new("true").spawn().unwrap(),
            "sleep 1".to_string(),
        );
        let (second, _) = table.add(
            std::process::Command::new("true").spawn().unwrap(),
            "sleep 2".to_string(),
        );
        assert_eq!(first, 1);
        assert_eq!(second, 2);

        std::thread::sleep(std::time::Duration::from_millis(50));
        let done = table.reap();
        assert!(done.contains("[1]"));
        assert!(done.contains("[2]"));
        assert!(table.list().is_empty());

        let (again, _) = table.add(
            std::process::Command::new("true").spawn().unwrap(),
            "sleep 10".to_string(),
        );
        assert_eq!(again, 1);
    }

    #[test]
    fn lists_a_finished_job_as_done_then_removes_it() {
        let mut table = super::JobTable::new();
        let child = std::process::Command::new("true").spawn().unwrap();
        table.add(child, "true".to_string());
        std::thread::sleep(std::time::Duration::from_millis(50));

        let first = table.list();
        assert!(first.contains("Done"));
        assert!(first.contains("true\n"));
        assert!(!first.contains("true &\n"));

        assert!(table.list().is_empty());
    }

    #[test]
    fn reaps_every_finished_job_and_leaves_running_ones() {
        let mut table = super::JobTable::new();
        table.add(
            std::process::Command::new("true").spawn().unwrap(),
            "true".to_string(),
        );
        table.add(
            std::process::Command::new("true").spawn().unwrap(),
            "true".to_string(),
        );
        let (_, pid) = table.add(
            std::process::Command::new("sleep")
                .arg("10")
                .spawn()
                .unwrap(),
            "sleep 10".to_string(),
        );
        std::thread::sleep(std::time::Duration::from_millis(50));

        let finished = table.reap();
        assert_eq!(finished.matches("Done").count(), 2);
        assert!(!finished.contains("Running"));

        let remaining = table.list();
        assert!(remaining.contains("Running"));
        assert!(remaining.contains("sleep 10 &"));
        assert!(!remaining.contains("Done"));

        unsafe {
            libc::kill(pid as i32, libc::SIGKILL);
        }
    }

    #[test]
    fn leaves_a_foreground_command_unchanged() {
        let (command, background) = split_background(&tokens(&["echo", "Test"])).unwrap();
        assert_eq!(command, tokens(&["echo", "Test"]));
        assert!(!background);
    }

    #[test]
    fn splits_an_and_list_before_background() {
        let (command, background) =
            split_background(&tokens(&["sleep", "15", "&&", "echo", "done", "&"])).unwrap();
        assert!(background);
        assert_eq!(
            split_and(&command).unwrap(),
            vec![tokens(&["sleep", "15"]), tokens(&["echo", "done"])]
        );
    }

    #[test]
    fn keeps_a_single_command_as_one_segment() {
        assert_eq!(
            split_and(&tokens(&["echo", "done"])).unwrap(),
            vec![tokens(&["echo", "done"])]
        );
    }
}
