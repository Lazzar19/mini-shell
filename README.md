# mini-shell

A small Unix shell in Rust. It runs an interactive prompt, executes builtins and programs from `PATH`, and supports quoting, redirection, pipes, tab completion, background jobs, and `&&` lists.

## Requirements

- Rust (edition 2024)
- Linux (WSL is fine)

## Build and run

```bash
cd mini-shell
cargo run
```

The prompt is `$ `. `Ctrl+C` cancels the current line. `Ctrl+D` exits.

```bash
cargo test
```

## What works today

### Builtins

| Command | Role |
| --- | --- |
| `echo` | Print arguments |
| `exit` | Leave the shell |
| `type` | Say whether a name is a builtin or an executable |
| `pwd` | Print the working directory |
| `cd` | Change directory (`~` is `HOME`) |
| `complete` | Register, print, or remove completer scripts (`-C`, `-p`, `-r`) |
| `jobs` | List background jobs; finished jobs print `Done` once, then drop off the list |

### Language

- Single and double quotes, and backslash escapes
- stdout/stderr redirect: `>`, `>>`, `1>`, `1>>`, `2>`, `2>>`
- Background jobs: `sleep 15 &` prints `[job] pid` and returns the prompt
- `&&`: run the next command only if the previous one succeeded (`sleep 1 && echo done &`)
- Pipes: stdout of one command becomes stdin of the next, including builtins and chains of three or more (`cat file | head -n 3 | wc`, `ls -la dir | tail -n 5 | head -n 3 | grep file`)
- External commands looked up on `PATH`

### Completion

Tab completes builtins, executables on `PATH`, and file/directory names. Several matches ring the bell on the first Tab and list names on later Tabs. A longer shared prefix is filled in (LCP). Directories keep a trailing `/`.

`complete -C` attaches a script to a command. The script receives `argv[1..3]` (command, current word, previous word) plus `COMP_LINE` and `COMP_POINT`. Each stdout line is a candidate. Empty stdout rings the bell. `complete -r` removes the spec and Tab falls back to ordinary file completion.

## Possible additions

These are not implemented. They are the next layers a POSIX-like shell usually grows.

### Syntax and expansion

- `\|\|` (run the next command only if the previous one failed)
- `;` to run commands in sequence regardless of status
- Subshells: `(cd /tmp && pwd)`
- Command substitution: `$(...)` and backticks
- Arithmetic: `$((1 + 2))`
- Parameter expansion: `$VAR`, `${VAR}`, `$?`, `$#`, `$$`
- `export`, `unset`, and a real environment block for child processes
- Globbing: `*`, `?`, `[abc]`, `**`
- Tilde expansion outside `cd`
- Here-documents and here-strings: `<<`, `<<<`
- `2>&1` / `>&2` fd duplication
- stdin redirect: `<`

### Job control

- `fg`, `bg`, `wait`, `kill %1`
- `Ctrl+Z` to stop a foreground job
- Process groups and a controlling terminal so background jobs do not steal the TTY
- Notify as soon as a job exits, not only when `jobs` runs
- Recycle job numbers the way bash does after `Done` is printed

### Builtin set

- `export`, `unset`, `readonly`
- `alias` / `unalias`
- `history` and a persistent history file
- `help`, `true`, `false`, `test` / `[`
- `read`, `printf`, `umask`, `ulimit`
- `source` / `.` to run a file in the current shell
- `exec` to replace the shell process
- `times`, `hash`

### Programming constructs

- `if` / `then` / `else` / `fi`
- `for`, `while`, `until`
- `case`
- Shell functions
- `return`, `break`, `continue`
- A startup file (`~/.minishrc`)

### Completion and editing

- Filename completion inside quotes
- Completing after `=` and `--flag=`
- Menu-complete / cycling matches
- Hinting (ghost text)
- Custom key bindings
- Multiline editing
- Vi editing mode

### Robustness and UX

- A configurable prompt (`PS1`)
- Colored output
- Signal handling for `SIGTERM`, `SIGHUP`, `SIGWINCH`
- Locale / UTF-8 edge cases in completion
- Limit completer-script runtime
- Structured error codes from builtins
- Windows / macOS support (the current code assumes Unix)

## Layout

| Path | Role |
| --- | --- |
| `src/main.rs` | Prompt loop and command dispatch |
| `src/parser.rs` | Tokenize quotes, escapes, `>`, `>>`, `&`, `&&` |
| `src/redirection.rs` | Split redirects from the command |
| `src/jobs.rs` | Background table, `&&` lists, reaping |
| `src/completion/` | Tab completion (commands, files, scripts) |
| `src/completion_spec.rs` | `complete -C` / `-p` / `-r` |

## License

No license file is included yet. Add one before you publish the repository.
