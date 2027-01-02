use crate::parser::Token;

pub fn split_pipeline(tokens: &[Token]) -> Result<Vec<Vec<Token>>, String> {
    let mut stages = Vec::new();
    let mut current = Vec::new();

    for token in tokens {
        if token.is_operator("|") {
            if current.is_empty() {
                return Err("syntax error: unexpected '|'".to_string());
            }
            stages.push(std::mem::take(&mut current));
        } else {
            current.push(token.clone());
        }
    }

    if current.is_empty() {
        return Err("syntax error: unexpected end of file after '|'".to_string());
    }

    stages.push(current);
    Ok(stages)
}

#[cfg(test)]
mod tests {
    use super::split_pipeline;
    use crate::parser::Token;

    fn tokens(values: &[&str]) -> Vec<Token> {
        values.iter().copied().map(Token::from_lexeme).collect()
    }

    #[test]
    fn keeps_a_single_command_as_one_stage() {
        assert_eq!(
            split_pipeline(&tokens(&["wc"])).unwrap(),
            vec![tokens(&["wc"])]
        );
    }

    #[test]
    fn splits_two_commands_on_a_pipe() {
        assert_eq!(
            split_pipeline(&tokens(&["cat", "/tmp/foo/file", "|", "wc"])).unwrap(),
            vec![tokens(&["cat", "/tmp/foo/file"]), tokens(&["wc"])]
        );
    }

    #[test]
    fn splits_three_or_more_commands_on_pipes() {
        assert_eq!(
            split_pipeline(&tokens(&[
                "cat",
                "/tmp/foo/file",
                "|",
                "head",
                "-n",
                "3",
                "|",
                "wc",
            ]))
            .unwrap(),
            vec![
                tokens(&["cat", "/tmp/foo/file"]),
                tokens(&["head", "-n", "3"]),
                tokens(&["wc"]),
            ]
        );
        assert_eq!(
            split_pipeline(&tokens(&[
                "ls", "-la", "/tmp/foo", "|", "tail", "-n", "5", "|", "head", "-n", "3", "|",
                "grep", "file",
            ]))
            .unwrap()
            .len(),
            4
        );
    }

    #[test]
    fn rejects_a_leading_pipe() {
        assert!(split_pipeline(&tokens(&["|", "wc"])).is_err());
    }

    #[test]
    fn quoted_pipe_words_are_not_stages() {
        assert_eq!(
            split_pipeline(&tokens(&["echo", "hello", "|", "wc"])).unwrap().len(),
            2
        );
        let quoted_pipe = vec![
            Token::expandable("echo"),
            Token::expandable("hello"),
            Token::expandable("|"),
            Token::expandable("wc"),
        ];
        assert_eq!(split_pipeline(&quoted_pipe).unwrap().len(), 1);
    }
}
