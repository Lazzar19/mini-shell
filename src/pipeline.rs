pub fn split_pipeline(tokens: &[String]) -> Result<Vec<Vec<String>>, String> {
    let mut stages = Vec::new();
    let mut current = Vec::new();

    for token in tokens {
        if token == "|" {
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

    fn tokens(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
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
}
