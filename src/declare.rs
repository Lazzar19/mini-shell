use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq)]
pub enum DeclareLine {
    Stdout(String),
    Stderr(String),
}

#[derive(Clone, Default)]
pub struct Variables {
    values: BTreeMap<String, String>,
}

impl Variables {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.values.insert(name.into(), value.into());
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    fn print_one(&self, name: &str) -> Option<String> {
        self.get(name).map(|value| format_binding(name, value))
    }

    fn print_all(&self) -> String {
        self.values
            .iter()
            .map(|(name, value)| format_binding(name, value))
            .collect()
    }
}

pub fn expand_parameters(
    tokens: Vec<crate::parser::Token>,
    variables: &Variables,
) -> Vec<crate::parser::Token> {
    tokens
        .into_iter()
        .map(|token| match token {
            crate::parser::Token::Operator(op) => crate::parser::Token::Operator(op),
            crate::parser::Token::Word(parts) => {
                let text: String = parts
                    .into_iter()
                    .map(|part| {
                        if part.expand {
                            expand_string(&part.text, variables)
                        } else {
                            part.text
                        }
                    })
                    .collect();
                crate::parser::Token::expandable(text)
            }
        })
        .collect()
}

fn expand_string(text: &str, variables: &Variables) -> String {
    let mut output = String::new();
    let mut characters = text.chars().peekable();

    while let Some(character) = characters.next() {
        if character != '$' {
            output.push(character);
            continue;
        }

        if characters.peek() == Some(&'{') {
            characters.next();
            let mut name = String::new();
            let mut closed = false;
            while let Some(next) = characters.next() {
                if next == '}' {
                    closed = true;
                    break;
                }
                name.push(next);
            }
            if !closed {
                output.push_str("${");
                output.push_str(&name);
                continue;
            }
            if is_valid_name(&name) {
                if let Some(value) = variables.get(&name) {
                    output.push_str(value);
                }
            } else {
                output.push_str("${");
                output.push_str(&name);
                output.push('}');
            }
            continue;
        }

        let mut name = String::new();
        while let Some(&next) = characters.peek() {
            let valid = if name.is_empty() {
                next.is_ascii_alphabetic() || next == '_'
            } else {
                next.is_ascii_alphanumeric() || next == '_'
            };
            if !valid {
                break;
            }
            name.push(next);
            characters.next();
        }

        if name.is_empty() {
            output.push('$');
        } else if let Some(value) = variables.get(&name) {
            output.push_str(value);
        }
    }

    output
}

pub fn run(args: &[String], variables: &mut Variables) -> (Vec<DeclareLine>, bool) {
    match args {
        [] => {
            let listing = variables.print_all();
            if listing.is_empty() {
                (Vec::new(), true)
            } else {
                (vec![DeclareLine::Stdout(listing)], true)
            }
        }
        [flag, names @ ..] if flag == "-p" => inspect(names, variables),
        assignments => assign(assignments, variables),
    }
}

fn inspect(names: &[String], variables: &Variables) -> (Vec<DeclareLine>, bool) {
    if names.is_empty() {
        let listing = variables.print_all();
        if listing.is_empty() {
            return (Vec::new(), true);
        }
        return (vec![DeclareLine::Stdout(listing)], true);
    }

    let mut lines = Vec::new();
    let mut ok = true;
    for name in names {
        match variables.print_one(name) {
            Some(listing) => lines.push(DeclareLine::Stdout(listing)),
            None => {
                lines.push(DeclareLine::Stderr(format!(
                    "declare: {name}: not found\n"
                )));
                ok = false;
            }
        }
    }
    (lines, ok)
}

fn assign(args: &[String], variables: &mut Variables) -> (Vec<DeclareLine>, bool) {
    let mut lines = Vec::new();
    let mut ok = true;
    for arg in args {
        if let Some((name, value)) = split_assignment(arg) {
            variables.set(name, value);
        } else if is_valid_name(arg) {
            variables.set(arg, "");
        } else {
            lines.push(DeclareLine::Stderr(format!(
                "declare: `{arg}': not a valid identifier\n"
            )));
            ok = false;
        }
    }
    (lines, ok)
}

fn split_assignment(arg: &str) -> Option<(&str, &str)> {
    let (name, value) = arg.split_once('=')?;
    is_valid_name(name).then_some((name, value))
}

fn is_valid_name(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn format_binding(name: &str, value: &str) -> String {
    format!("declare -- {name}=\"{}\"\n", escape_value(value))
}

fn escape_value(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::{expand_parameters, expand_string, run, DeclareLine, Variables};

    fn stdout(args: &[&str], variables: &mut Variables) -> String {
        let args: Vec<String> = args.iter().map(|value| (*value).to_string()).collect();
        let (lines, ok) = run(&args, variables);
        assert!(ok, "expected success, got {lines:?}");
        lines
            .into_iter()
            .map(|line| match line {
                DeclareLine::Stdout(text) => text,
                DeclareLine::Stderr(error) => panic!("unexpected stderr: {error}"),
            })
            .collect()
    }

    #[test]
    fn expands_dollar_names_before_the_command_runs() {
        let mut variables = Variables::new();
        variables.set("Variable_1", "value");
        variables.set("Variable_2", "value2");
        assert_eq!(
            expand_parameters(
                vec![
                    crate::parser::Token::expandable("echo"),
                    crate::parser::Token::expandable("$Variable_1"),
                    crate::parser::Token::expandable("$Variable_2"),
                ],
                &variables
            )
            .iter()
            .map(crate::parser::Token::display_text)
            .collect::<Vec<_>>(),
            vec!["echo", "value", "value2"]
        );
    }

    #[test]
    fn unset_names_expand_to_empty() {
        let variables = Variables::new();
        assert_eq!(expand_string("$missing", &variables), "");
        assert_eq!(expand_string("$", &variables), "$");
    }

    #[test]
    fn braced_names_can_sit_next_to_other_text() {
        let mut variables = Variables::new();
        variables.set("Var1", "foo");
        variables.set("Var2", "bar");
        assert_eq!(expand_string("${Var1}end", &variables), "fooend");
        assert_eq!(expand_string("${Var1}and${Var2}", &variables), "fooandbar");
    }

    #[test]
    fn missing_braced_names_expand_to_empty() {
        let mut variables = Variables::new();
        variables.set("greeting", "hello");
        assert_eq!(expand_string("${greeting}world", &variables), "helloworld");
        assert_eq!(expand_string("${missing}world", &variables), "world");
    }

    #[test]
    fn single_quoted_names_are_not_expanded() {
        let mut variables = Variables::new();
        variables.set("NAME", "value");
        let expanded = expand_parameters(
            vec![
                crate::parser::Token::expandable("echo"),
                crate::parser::Token::Word(vec![crate::parser::WordPart {
                    text: "$NAME".to_string(),
                    expand: false,
                }]),
            ],
            &variables,
        );
        assert_eq!(expanded[1].display_text(), "$NAME");
    }

    #[test]
    fn sets_a_variable_and_prints_it() {
        let mut variables = Variables::new();
        assert!(stdout(&["variable=value"], &mut variables).is_empty());
        assert_eq!(
            stdout(&["-p", "variable"], &mut variables),
            "declare -- variable=\"value\"\n"
        );
    }

    #[test]
    fn rejects_a_name_that_does_not_start_with_a_letter_or_underscore() {
        let mut variables = Variables::new();
        let args = vec!["67=x".to_string()];
        let (lines, ok) = run(&args, &mut variables);
        assert!(!ok);
        assert_eq!(
            lines,
            vec![DeclareLine::Stderr(
                "declare: `67=x': not a valid identifier\n".to_string()
            )]
        );
        assert!(variables.get("67").is_none());
    }

    #[test]
    fn reports_a_missing_variable() {
        let mut variables = Variables::new();
        let args = vec!["-p".to_string(), "variable".to_string()];
        let (lines, ok) = run(&args, &mut variables);
        assert!(!ok);
        assert_eq!(
            lines,
            vec![DeclareLine::Stderr(
                "declare: variable: not found\n".to_string()
            )]
        );
    }
}
