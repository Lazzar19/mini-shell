use std::{
    cell::RefCell,
    fs::{File, OpenOptions},
    io::Write,
};

use crate::parser::Token;

enum RedirectMode {
    Overwrite,
    Append,
}

struct RedirectFile {
    filename: String,
    mode: RedirectMode,
    file: RefCell<Option<File>>,
}

impl RedirectFile {
    fn new(filename: String, mode: RedirectMode) -> Self {
        Self {
            filename,
            mode,
            file: RefCell::new(None),
        }
    }

    fn open_new(&self) -> Result<File, std::io::Error> {
        let append = matches!(self.mode, RedirectMode::Append);

        OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(&self.filename)
    }

    fn write(&self, output: &str) -> Result<(), std::io::Error> {
        let mut slot = self.file.borrow_mut();
        if slot.is_none() {
            *slot = Some(self.open_new()?);
        }
        slot.as_mut().unwrap().write_all(output.as_bytes())
    }

    fn take_file(&self) -> Result<File, std::io::Error> {
        let mut slot = self.file.borrow_mut();
        match slot.take() {
            Some(file) => Ok(file),
            None => self.open_new(),
        }
    }
}

pub struct Redirections {
    stdout: Option<RedirectFile>,
    stderr: Option<RedirectFile>,
}

impl Redirections {
    pub(crate) fn none() -> Self {
        Self::new()
    }

    fn new() -> Self {
        Self {
            stdout: None,
            stderr: None,
        }
    }

    pub fn write_stdout(&self, output: &str) -> Result<(), std::io::Error> {
        match &self.stdout {
            Some(redirect) => redirect.write(output),
            None => {
                let mut stdout = std::io::stdout();
                stdout.write_all(output.as_bytes())
            }
        }
    }

    pub fn open_stdout(&self) -> Result<Option<File>, std::io::Error> {
        match &self.stdout {
            Some(redirect) => Ok(Some(redirect.take_file()?)),
            None => Ok(None),
        }
    }

    pub fn write_stderr(&self, output: &str) -> Result<(), std::io::Error> {
        match &self.stderr {
            Some(redirect) => redirect.write(output),
            None => {
                let mut stderr = std::io::stderr();
                stderr.write_all(output.as_bytes())
            }
        }
    }

    pub fn open_stderr(&self) -> Result<Option<File>, std::io::Error> {
        match &self.stderr {
            Some(redirect) => Ok(Some(redirect.take_file()?)),
            None => Ok(None),
        }
    }
}

fn redirect_operator(token: &str) -> Option<(bool, RedirectMode)> {
    match token {
        ">" | "1>" => Some((true, RedirectMode::Overwrite)),
        ">>" | "1>>" => Some((true, RedirectMode::Append)),
        "2>" => Some((false, RedirectMode::Overwrite)),
        "2>>" => Some((false, RedirectMode::Append)),
        _ => None,
    }
}

pub fn split_redirections(tokens: &[Token]) -> Result<(Vec<String>, Redirections), String> {
    let mut command = Vec::new();
    let mut redirections = Redirections::new();
    let mut index = 0;

    while index < tokens.len() {
        if let Some(operator) = tokens[index].as_operator()
            && let Some((stdout, mode)) = redirect_operator(operator)
        {
            let filename = tokens.get(index + 1).ok_or_else(|| {
                format!("syntax error: expected filename after '{operator}'")
            })?;

            if filename.as_operator().is_some_and(|next| redirect_operator(next).is_some()) {
                return Err("syntax error: expected filename after redirect".to_string());
            }

            let target = if stdout {
                &mut redirections.stdout
            } else {
                &mut redirections.stderr
            };

            if target.is_some() {
                return Err(if stdout {
                    "syntax error: multiple stdout redirects".to_string()
                } else {
                    "syntax error: multiple stderr redirects".to_string()
                });
            }

            *target = Some(RedirectFile::new(filename.display_text(), mode));
            index += 2;
        } else {
            command.push(tokens[index].display_text());
            index += 1;
        }
    }

    if command.is_empty() && (redirections.stdout.is_some() || redirections.stderr.is_some()) {
        return Err("syntax error: expected command before redirect".to_string());
    }

    Ok((command, redirections))
}

#[cfg(test)]
mod tests {
    use super::split_redirections;
    use crate::parser::Token;
    use std::fs;

    fn tokens(values: &[&str]) -> Vec<Token> {
        values.iter().copied().map(Token::from_lexeme).collect()
    }

    #[test]
    fn splits_stdout_redirect() {
        let (command, redirections) =
            split_redirections(&tokens(&["echo", "hello", ">", "output.txt"])).unwrap();

        assert_eq!(command, ["echo", "hello"]);
        assert!(redirections.stdout.is_some());
    }

    #[test]
    fn splits_stderr_redirect() {
        let (command, redirections) =
            split_redirections(&tokens(&["ls", "missing", "2>", "errors.txt"])).unwrap();

        assert_eq!(command, ["ls", "missing"]);
        assert!(redirections.stderr.is_some());
    }

    #[test]
    fn splits_append_redirects() {
        let (command, redirections) = split_redirections(&tokens(&[
            "echo", "hello", ">>", "output.txt", "2>>", "errors.txt",
        ]))
        .unwrap();

        assert_eq!(command, ["echo", "hello"]);
        assert!(redirections.stdout.is_some());
        assert!(redirections.stderr.is_some());
    }

    #[test]
    fn quoted_redirect_stays_an_argument() {
        let quoted = vec![
            Token::expandable("echo"),
            Token::expandable("hello"),
            Token::expandable(">"),
            Token::expandable("output.txt"),
        ];
        let (command, redirections) = split_redirections(&quoted).unwrap();
        assert_eq!(command, ["echo", "hello", ">", "output.txt"]);
        assert!(redirections.stdout.is_none());
    }

    #[test]
    fn overwrite_keeps_every_write() {
        let path = std::env::temp_dir().join(format!(
            "mini-shell-redirect-multi-{}-{}",
            "type",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);

        let (_, redirections) =
            split_redirections(&tokens(&["type", "echo", "pwd", ">", path.to_str().unwrap()]))
                .unwrap();

        redirections.write_stdout("echo is shell builtin\n").unwrap();
        redirections.write_stdout("pwd is shell builtin\n").unwrap();

        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "echo is shell builtin\npwd is shell builtin\n"
        );
        let _ = fs::remove_file(path);
    }
}
