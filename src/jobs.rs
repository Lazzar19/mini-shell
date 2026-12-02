use std::process::Child;

pub struct Job {
    pub id: usize,
    pub command: String,
    child: Child,
}

#[derive(Default)]
pub struct JobTable {
    jobs: Vec<Job>,
    next_id: usize,
}

impl JobTable {
    pub fn new() -> Self {
        Self {
            jobs: Vec::new(),
            next_id: 1,
        }
    }

    pub fn add(&mut self, child: Child, command: String) -> (usize, u32) {
        let id = self.next_id;
        self.next_id += 1;
        let pid = child.id();
        self.jobs.push(Job { id, command, child });
        (id, pid)
    }

    pub fn list(&mut self) -> String {
        self.jobs
            .retain_mut(|job| job.child.try_wait().ok().flatten().is_none());

        let last = self.jobs.len().saturating_sub(1);
        self.jobs
            .iter()
            .enumerate()
            .map(|(index, job)| {
                let marker = if index == last {
                    '+'
                } else if index + 1 == last {
                    '-'
                } else {
                    ' '
                };
                format!(
                    "[{}]{}  {:<24}{} &\n",
                    job.id, marker, "Running", job.command
                )
            })
            .collect()
    }
}

pub fn split_background(tokens: &[String]) -> Result<(Vec<String>, bool), String> {
    if tokens.last().is_some_and(|token| token == "&") {
        let command = tokens[..tokens.len() - 1].to_vec();
        if command.is_empty() {
            return Err("syntax error: unexpected end of file after '&'".to_string());
        }
        if command.iter().any(|token| token == "&") {
            return Err("syntax error: '&' is only allowed at the end of a command".to_string());
        }
        return Ok((command, true));
    }

    if tokens.iter().any(|token| token == "&") {
        return Err("syntax error: '&' is only allowed at the end of a command".to_string());
    }

    Ok((tokens.to_vec(), false))
}

#[cfg(test)]
mod tests {
    use super::split_background;

    #[test]
    fn detects_a_trailing_ampersand() {
        let tokens = ["sleep", "15", "&"].map(str::to_string);
        let (command, background) = split_background(&tokens).unwrap();
        assert_eq!(command, ["sleep", "15"]);
        assert!(background);
    }

    #[test]
    fn empty_job_table_lists_nothing() {
        let mut table = super::JobTable::new();
        assert!(table.list().is_empty());
    }

    #[test]
    fn leaves_a_foreground_command_unchanged() {
        let tokens = ["echo", "Test"].map(str::to_string);
        let (command, background) = split_background(&tokens).unwrap();
        assert_eq!(command, ["echo", "Test"]);
        assert!(!background);
    }
}
