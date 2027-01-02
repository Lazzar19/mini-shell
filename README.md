# mini-shell

A small Unix shell written in Rust. It shows an interactive prompt, runs builtins and programs found on `PATH`, and supports quoting, redirection, pipes, `&&` lists, background jobs, `history` with Up/Down recall and optional `HISTFILE`, and Tab completion, including completer scripts registered with `complete -C`.

## Requirements

- Linux (WSL is fine). The code uses Unix APIs such as `fork`, `waitpid`, and file permission bits.
- Rust 1.88 or newer. The crate uses edition 2024, and the locked `home` dependency requires rustc 1.88.
- Dependencies: `rustyline` 17 (line editing and completion) and `libc` 0.2 (`fork` and `waitpid` for background jobs).

## Build and run

```bash
git clone https://github.com/Lazzar19/mini-shell.git
cd mini-shell
cargo run
```

```bash
cargo test
```

The prompt is `$ `. `Ctrl+C` prints `^C` and starts a new line. `Ctrl+D` prints `exit` and leaves the shell. The shell process itself exits with status 0.

## Sample session

```text
$ echo hello world
hello world
$ type echo
echo is shell builtin
$ type ls
ls is /usr/bin/ls
$ pwd
/tmp/ms-demo
$ echo saved > out.txt
$ cat out.txt | wc -c
6
$ history 3
    5  echo saved > out.txt
    6  cat out.txt | wc -c
    7  history 3
$ sleep 0.1 &
[1] 232150
$
[1]+  Done                    sleep 0.1
$ exit
```

The PID and the exact spacing of job lines depend on the run. The `Done` line is printed before the next prompt.

## Builtins

| Command | Behavior |
| --- | --- |
| `echo [args...]` | Prints its arguments separated by single spaces, followed by a newline |
| `exit` | Leaves the shell. Any argument is ignored |
| `type name...` | Prints `name is shell builtin`, `name is /path/to/name`, or `name: not found` on stderr. A missing name is a failing status, so `&&` stops |
| `pwd` | Prints the working directory. If the directory is gone, prints `pwd: No such file or directory` on stderr and fails |
| `cd [dir]` | Changes directory. With no argument or `~`, goes to `HOME`. `~` is expanded only as the whole argument, so `~/dir` is not expanded. A failed `cd` is a failing status, so `&&` stops |
| `complete` | `-C script cmd...` registers a completer, `-p cmd...` prints specs, `-r cmd...` removes them. `--C`, `--p`, and `--r` are accepted too. A missing spec or missing argument is a failing status |
| `jobs` | Lists background jobs with `+`/`-` markers. Finished jobs print `Done` once and are removed |
| `history [N]` | Lists numbered commands from this session, or the last `N`. A non-numeric argument prints `history: N: numeric argument required`, and extra arguments print `history: too many arguments` |
| `history -r file` | Appends non-empty lines from `file` after the current `history -r` entry. Missing file or `-r` without a path is an error |
| `history -w file` | Overwrites `file` with the current history, one command per line and a trailing newline. Creates the file if it is missing. The `history -w` command itself is included |
| `history -a file` | Appends history lines not yet written in this session, including the `history -a` command, and keeps a trailing newline. Creates the file if it is missing |
| `declare name=value` | Creates or updates a shell variable |
| `declare -p name` | Prints `declare -- name="value"`. Unknown names print `declare: name: not found` |

If `HISTFILE` is set, the shell loads that file at startup. On `exit` or `Ctrl+D` it appends only session lines that are not already in the file, including `exit`, and keeps a trailing newline. In-memory history is capped at 100 lines for Up/Down, but the flushed index follows those evictions so new session lines are still appended. `history -r` loads extra lines; `history -w` writes the whole list; `history -a` appends only new lines. Writing or appending to a file other than `HISTFILE` does not mark those lines as saved for `HISTFILE`. Blank lines are not recorded, but lines that fail to parse are. Loaded `HISTFILE` lines that still fit in memory count as already written, so a later append does not duplicate them.

At an empty prompt, **Up** replaces the line with the previous command, and another Up goes further back. **Down** walks toward the most recent command, then back to an empty line. Enter runs the recalled line. This needs a real terminal; piped stdin cannot send arrow keys.

External commands are looked up on `PATH` (a regular file with any execute bit). Absolute paths such as `/bin/echo` work; relative paths such as `./prog` do not. An unknown command prints `name: command not found`.

## Syntax

- **Quoting:** single quotes are literal, including `$`, `|`, `&`, and `>`. Inside double quotes, `$NAME` still expands, and a backslash escapes only `$`, `` ` ``, `"`, and `\`. Quoted `|` and `>` are arguments, not operators. Outside quotes, a backslash escapes the next character. An unterminated quote is a parse error.
- **Parameters:** `$NAME` and `${NAME}` are replaced with the `declare`d value before a builtin or external command runs, except inside single quotes. Braces let the name sit next to other text (`${Var1}end`). A missing name becomes empty. Names follow the same rules as `declare`. There is no `$?`.
- **Redirection:** `>`, `1>`, `2>` overwrite; `>>`, `1>>`, `2>>` append. Two redirects of the same stream are a syntax error. There is no `<`, `2>&1`, or `&>`.
- **Pipes:** `a | b | c` connects stdout to stdin across any number of stages, and builtins can appear in a pipeline. A leading, trailing, or doubled `|` is a syntax error. A stdout redirect on a non-final stage is ignored.
- **`&&`:** the next command runs only if the previous one succeeded. `||` and `;` are not supported.
- **Background:** a trailing `&` runs the command, pipeline, or `&&` list in the background and prints `[job] pid`. `&` is allowed only at the end.

## Completion

Tab completes builtins and executables on `PATH` at the start of a line, including symbolic links to programs, and file and directory names in argument position. A unique match gets a trailing space; directories keep a trailing `/`. When several matches share a longer prefix, that prefix is filled in. Otherwise the first Tab rings the bell and later Tabs list the matches alphabetically. Hidden files are skipped unless the typed prefix starts with `.`.

If the command has a completer registered with `complete -C`, Tab on its arguments runs that script with the command, the current word, and the previous word as arguments, plus `COMP_LINE` and `COMP_POINT`. Each stdout line that starts with the current word and contains no whitespace is a candidate. After `complete -r`, Tab falls back to file completion.

## Background jobs

- Finished jobs are collected and reported as `Done` before each prompt, and also by `jobs`.
- Job numbers use the smallest free number, so numbering restarts at 1 once the table is empty.
- A single external command runs as a child process. A builtin, pipeline, or `&&` list runs in a forked shell process.
- There is no `fg`, `bg`, `wait`, `kill %n`, or `Ctrl+Z` job control.

## Layout

| Path | Role |
| --- | --- |
| `src/main.rs` | Prompt loop, builtins, `PATH` lookup, pipelines, background start |
| `src/parser.rs` | Tokenizing with quotes and escapes; splits out `\|`, `&`, `&&`, and redirect operators |
| `src/redirection.rs` | Separates redirects from the command and opens redirect files |
| `src/pipeline.rs` | Splits tokens into pipeline stages |
| `src/jobs.rs` | Job table, `Done` reporting, `&` and `&&` splitting |
| `src/history.rs` | `history` builtin formatting and argument checks |
| `src/declare.rs` | `declare` assignments and `declare -p` |
| `src/completion_spec.rs` | `complete -C` / `-p` / `-r` |
| `src/completion/` | Tab completion for commands, files, and completer scripts |
| `tests/` | End-to-end tests for `history`, `declare`, and pipelines |

## Testing

`cargo test` runs the unit tests and the integration tests in `tests/`, which feed scripts to the shell on stdin. There is no CI workflow yet.

## Limitations

Not implemented: `$?`, globbing, tilde expansion outside a bare `cd ~`, `<`, `2>&1`, `||`, `;`, subshells, command substitution, `fg`/`bg`/`wait`, `Ctrl+Z`, process groups (`Ctrl+C` also stops background jobs), and running commands by relative path such as `./prog`.

## License

No license file is included yet.