pub fn format_listing(entries: &[String]) -> String {
    entries
        .iter()
        .enumerate()
        .map(|(index, command)| format!("{:<4}{}\n", index + 1, command))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::format_listing;

    #[test]
    fn numbers_each_previous_command() {
        let listing = format_listing(&[
            "previous_command1".to_string(),
            "previous_command2".to_string(),
        ]);
        assert_eq!(listing, "1   previous_command1\n2   previous_command2\n");
    }

    #[test]
    fn empty_history_prints_nothing() {
        assert_eq!(format_listing(&[]), "");
    }
}
