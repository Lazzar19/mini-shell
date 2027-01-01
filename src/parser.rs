#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    Word(Vec<WordPart>),
    Operator(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordPart {
    pub text: String,
    pub expand: bool,
}

impl Token {
    pub fn expandable(text: impl Into<String>) -> Self {
        Token::Word(vec![WordPart {
            text: text.into(),
            expand: true,
        }])
    }

    pub fn operator(text: impl Into<String>) -> Self {
        Token::Operator(text.into())
    }

    pub fn is_operator(&self, value: &str) -> bool {
        matches!(self, Token::Operator(op) if op == value)
    }

    pub fn as_operator(&self) -> Option<&str> {
        match self {
            Token::Operator(op) => Some(op),
            Token::Word(_) => None,
        }
    }

    pub fn display_text(&self) -> String {
        match self {
            Token::Word(parts) => parts.iter().map(|part| part.text.as_str()).collect(),
            Token::Operator(op) => op.clone(),
        }
    }

    #[cfg(test)]
    pub fn from_lexeme(value: &str) -> Self {
        match value {
            "|" | "&" | "&&" | ">" | ">>" | "1>" | "1>>" | "2>" | "2>>" => {
                Token::operator(value)
            }
            other => Token::expandable(other),
        }
    }
}

pub fn parse_command(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut expand = true;
    let mut token_started = false;
    let mut quote: Option<char> = None;
    let mut characters = input.chars().peekable();

    while let Some(character) = characters.next() {
        match quote {
            Some('\'') => {
                if character == '\'' {
                    flush_part(&mut parts, &mut current, false, true);
                    quote = None;
                    expand = true;
                } else {
                    current.push(character);
                }
            }

            Some('"') => match character {
                '"' => {
                    flush_part(&mut parts, &mut current, true, true);
                    quote = None;
                    expand = true;
                }
                '\\' => match characters.peek().copied() {
                    Some('$') => {
                        characters.next();
                        flush_part(&mut parts, &mut current, true, false);
                        parts.push(WordPart {
                            text: "$".to_string(),
                            expand: false,
                        });
                    }
                    Some('`' | '"' | '\\') => {
                        current.push(characters.next().unwrap());
                    }
                    Some(_) | None => current.push('\\'),
                },
                character => current.push(character),
            },

            Some(active_quote) => {
                if character == active_quote {
                    quote = None;
                } else {
                    current.push(character);
                }
            }

            None => match character {
                '\'' | '"' => {
                    flush_part(&mut parts, &mut current, expand, false);
                    quote = Some(character);
                    expand = character != '\'';
                    token_started = true;
                }

                '\\' => {
                    token_started = true;
                    match characters.next() {
                        Some('$') => {
                            flush_part(&mut parts, &mut current, true, false);
                            parts.push(WordPart {
                                text: "$".to_string(),
                                expand: false,
                            });
                        }
                        Some(escaped_char) => current.push(escaped_char),
                        None => current.push('\\'),
                    }
                }

                '|' => {
                    finish_word(&mut tokens, &mut parts, &mut current, expand, token_started);
                    tokens.push(Token::operator("|"));
                    token_started = false;
                    expand = true;
                }

                '&' => {
                    finish_word(&mut tokens, &mut parts, &mut current, expand, token_started);
                    if characters.peek() == Some(&'&') {
                        characters.next();
                        tokens.push(Token::operator("&&"));
                    } else {
                        tokens.push(Token::operator("&"));
                    }
                    token_started = false;
                    expand = true;
                }

                '>' => {
                    if parts.is_empty() && (current == "1" || current == "2") {
                        let prefix = std::mem::take(&mut current);
                        if characters.peek() == Some(&'>') {
                            characters.next();
                            tokens.push(Token::operator(format!("{prefix}>>")));
                        } else {
                            tokens.push(Token::operator(format!("{prefix}>")));
                        }
                    } else {
                        finish_word(
                            &mut tokens,
                            &mut parts,
                            &mut current,
                            expand,
                            token_started,
                        );
                        if characters.peek() == Some(&'>') {
                            characters.next();
                            tokens.push(Token::operator(">>"));
                        } else {
                            tokens.push(Token::operator(">"));
                        }
                    }
                    token_started = false;
                    expand = true;
                }

                character if character.is_whitespace() => {
                    finish_word(&mut tokens, &mut parts, &mut current, expand, token_started);
                    token_started = false;
                    expand = true;
                }

                character => {
                    current.push(character);
                    token_started = true;
                }
            },
        }
    }

    if let Some(quote) = quote {
        let quote_name = if quote == '\'' { "single" } else { "double" };
        return Err(format!("unterminated {quote_name} quote"));
    }

    finish_word(&mut tokens, &mut parts, &mut current, expand, token_started);

    Ok(tokens)
}

fn flush_part(parts: &mut Vec<WordPart>, current: &mut String, expand: bool, keep_empty: bool) {
    if !current.is_empty() || keep_empty {
        parts.push(WordPart {
            text: std::mem::take(current),
            expand,
        });
    }
}

fn finish_word(
    tokens: &mut Vec<Token>,
    parts: &mut Vec<WordPart>,
    current: &mut String,
    expand: bool,
    token_started: bool,
) {
    flush_part(parts, current, expand, false);
    if parts.is_empty() {
        if token_started {
            tokens.push(Token::expandable(""));
        }
        return;
    }
    tokens.push(Token::Word(std::mem::take(parts)));
}

#[cfg(test)]
mod tests {
    use super::{parse_command, Token};

    fn texts(input: &str) -> Vec<String> {
        parse_command(input)
            .unwrap()
            .iter()
            .map(Token::display_text)
            .collect()
    }

    #[test]
    fn parses_single_quoted_whitespace_as_one_token() {
        assert_eq!(texts("echo 'hello      world'"), vec!["echo", "hello      world"]);
    }

    #[test]
    fn preserves_empty_single_quoted_token() {
        assert_eq!(texts("echo ''"), vec!["echo", ""]);
    }

    #[test]
    fn joins_quoted_and_unquoted_text() {
        assert_eq!(texts("echo 'hello'world"), vec!["echo", "helloworld"]);
    }

    #[test]
    fn reports_unterminated_single_quote() {
        assert!(parse_command("echo 'hello").is_err());
    }

    #[test]
    fn removes_backslash_outside_quotes() {
        assert_eq!(texts(r#"echo hello\ world"#), vec!["echo", "hello world"]);
    }

    #[test]
    fn preserves_backslash_inside_single_quotes() {
        assert_eq!(texts(r#"echo 'hello\ world'"#), vec!["echo", r#"hello\ world"#]);
    }

    #[test]
    fn handles_escapes_inside_double_quotes() {
        assert_eq!(texts(r#"echo "hello\"world\\\$""#), vec!["echo", r#"hello"world\$"#]);
    }

    #[test]
    fn parses_append_redirect_operators() {
        assert_eq!(
            texts("echo hello>>output.txt"),
            vec!["echo", "hello", ">>", "output.txt"]
        );
        assert_eq!(texts("ls 2>>errors.txt"), vec!["ls", "2>>", "errors.txt"]);
    }

    #[test]
    fn parses_a_trailing_background_operator() {
        assert_eq!(texts("sleep 15 &"), vec!["sleep", "15", "&"]);
        assert_eq!(texts("sleep 15&"), vec!["sleep", "15", "&"]);
    }

    #[test]
    fn parses_a_pipe_operator() {
        assert_eq!(
            texts("cat /tmp/foo/file | wc"),
            vec!["cat", "/tmp/foo/file", "|", "wc"]
        );
        assert_eq!(
            texts("cat /tmp/foo/file|wc"),
            vec!["cat", "/tmp/foo/file", "|", "wc"]
        );
        assert_eq!(
            texts("cat /tmp/foo/file | head -n 3 | wc"),
            vec!["cat", "/tmp/foo/file", "|", "head", "-n", "3", "|", "wc"]
        );
    }

    #[test]
    fn parses_and_lists_with_a_trailing_ampersand() {
        assert_eq!(
            texts(r#"sleep 15 && echo "done" &"#),
            vec!["sleep", "15", "&&", "echo", "done", "&"]
        );
    }

    #[test]
    fn quoted_operators_stay_words() {
        let tokens = parse_command(r#"echo hello "|" wc"#).unwrap();
        assert!(!tokens.iter().any(|token| token.is_operator("|")));
        assert_eq!(texts(r#"echo hello "|" wc"#), vec!["echo", "hello", "|", "wc"]);
        assert_eq!(
            texts(r#"echo "a > b""#),
            vec!["echo", "a > b"]
        );
    }

    #[test]
    fn single_quoted_dollar_is_not_expandable() {
        let tokens = parse_command("echo '$NAME'").unwrap();
        match &tokens[1] {
            Token::Word(parts) => {
                assert_eq!(parts.len(), 1);
                assert_eq!(parts[0].text, "$NAME");
                assert!(!parts[0].expand);
            }
            other => panic!("expected a word, got {other:?}"),
        }
    }
}
