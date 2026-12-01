# rgrep

grep built in Rust.

Because, why not?

## do you have what it takes to run this?

You’ll need Rust with Cargo and a C compiler. On Ubuntu or WSL, run `sudo apt install build-essential`. If you still need Rust, use [rustup](https://rustup.rs/).

Run this:

```bash
cargo install --locked --git https://github.com/ruben-acevedo/rgrep.git
```

Cargo installs the executable in `~/.cargo/bin` by default. If Bash on WSL still can’t find the command after installing Rust with rustup, open a new terminal or run `. "$HOME/.cargo/env"`.

If you already have a local copy, run this from its root:

```bash
cargo install --locked --path .
```

## Usage

rgrep is an educational reimplementation of GNU grep for Linux and WSL. It searches files or standard input using literal patterns or BRE, ERE, and PCRE regular expressions.

```bash
rgrep --help
rgrep -n '^ID=' /etc/os-release
printf 'a+b\naaab\n' | rgrep -nE 'a+b'
```

The exit status is `0` when at least one line is selected, `1` when no lines are selected, and `2` on error. This version supports the options listed in `--help`. It treats input as text and uses ASCII case rules. Recursive search, context lines, and colors are outside the scope of this version.

In BRE (`-G`, the default) and ERE (`-E`), the libc regex engine does not match a NUL byte with `.`. For example, `a.b` skips a line containing `a<NUL>b`. A pattern file (`-f`) containing a literal NUL is rejected in these modes with exit status `2`. These limits also apply with `-a`.

## Explore the code

- [src/main.rs](src/main.rs) parses options, reads each line, and writes the output.
- [src/matcher.rs](src/matcher.rs) handles literal matching, POSIX regular expressions, and PCRE2.
- [tests/compare_grep.py](tests/compare_grep.py) compares output and exit status with the local GNU grep. Run `cargo build && python3 tests/compare_grep.py` from the project root.
