pub fn format_listing(entries: &[String]) -> String {
    entries
        .iter()
        .enumerate()
        .map(|(index, command)| format!("{:>5}  {}\n", index + 1, command))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::format_listing;

    #[test]
    fn numbers_each_previous_command() {
        let listing = format_listing(&[
            "echo hello".to_string(),
            "echo world".to_string(),
            "invalid_command".to_string(),
            "history".to_string(),
        ]);
        assert_eq!(
            listing,
            "    1  echo hello\n    2  echo world\n    3  invalid_command\n    4  history\n"
        );
    }

    #[test]
    fn empty_history_prints_nothing() {
        assert_eq!(format_listing(&[]), "");
    }
}
