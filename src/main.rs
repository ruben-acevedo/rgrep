mod matcher;

use matcher::{Matcher, Syntax};
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::process::ExitCode;

const HELP: &str = "Usage: rgrep [OPTIONS] PATTERN [FILE ...]
       rgrep [OPTIONS] {-e PATTERN | -f PATTERN_FILE} ... [FILE ...]

Read standard input when FILE is omitted or is -.

  -G              use basic regular expressions (default)
  -E              use extended regular expressions
  -F              match literal strings
  -P              use a Perl-compatible regular expression (one pattern only)
  -i              ignore ASCII case
  -v              select non-matching lines
  -x              match whole lines only
  -n              show line numbers
  -H              show file names
  -h              hide file names
  -c              print the count of selected lines per file
  -l              list files with selected lines
  -q              suppress standard output
  -a              treat input as text (default)
  -e PATTERN      use PATTERN for matching
  -f PATTERN_FILE  read patterns from PATTERN_FILE
  --help          display this help

Exit status is 0 if a line is selected, 1 if no lines are selected, or 2 on error.
";

#[derive(Clone, Copy, Default)]
enum Output {
    #[default]
    Lines,
    Count,
    Names,
    Quiet,
}

#[derive(Default)]
struct Options {
    syntax: Option<Syntax>,
    output: Output,
    ignore_case: bool,
    invert: bool,
    whole_line: bool,
    number: bool,
    filename: Option<bool>,
    patterns: Vec<Vec<u8>>,
    files: Vec<OsString>,
}

fn add_patterns(patterns: &mut Vec<Vec<u8>>, bytes: &[u8]) {
    for pattern in bytes.split(|&b| b == b'\n') {
        patterns.push(pattern.to_vec());
    }
}

impl Options {
    fn parse() -> Result<Option<Self>, String> {
        let mut args = env::args_os().skip(1);
        let mut options = Self::default();
        let mut operands = Vec::new();
        let mut explicit_pattern = false;
        let mut parse_flags = true;

        while let Some(arg) = args.next() {
            match (parse_flags, arg.as_bytes()) {
                (true, b"--help") => return Ok(None),
                (true, b"--") => parse_flags = false,
                (true, [b'-', b'-', ..]) => {
                    return Err(format!("unknown option: {}", arg.to_string_lossy()));
                }
                (true, [b'-', flags @ ..]) if !flags.is_empty() => {
                    for (index, &flag) in flags.iter().enumerate() {
                        match flag {
                            b'G' => options.set_syntax(Syntax::Basic)?,
                            b'E' => options.set_syntax(Syntax::Extended)?,
                            b'F' => options.set_syntax(Syntax::Fixed)?,
                            b'P' => options.set_syntax(Syntax::Perl)?,
                            b'i' => options.ignore_case = true,
                            b'v' => options.invert = true,
                            b'x' => options.whole_line = true,
                            b'n' => options.number = true,
                            b'H' => options.filename = Some(true),
                            b'h' => options.filename = Some(false),
                            b'c' if matches!(options.output, Output::Lines) => {
                                options.output = Output::Count
                            }
                            b'l' if !matches!(options.output, Output::Quiet) => {
                                options.output = Output::Names
                            }
                            b'q' => options.output = Output::Quiet,
                            b'a' | b'c' | b'l' => {}
                            b'e' | b'f' => {
                                let tail = &flags[index + 1..];
                                let value = if tail.is_empty() {
                                    args.next().ok_or_else(|| {
                                        format!("missing argument for -{}", char::from(flag))
                                    })?
                                } else {
                                    OsString::from_vec(tail.to_vec())
                                };
                                explicit_pattern = true;
                                options.read_patterns(flag, &value)?;
                                break;
                            }
                            _ => return Err(format!("unknown option: -{}", char::from(flag))),
                        }
                    }
                }
                _ => operands.push(arg),
            }
        }

        let mut operands = operands.into_iter();
        if !explicit_pattern {
            let pattern = operands
                .next()
                .ok_or("missing search pattern (see --help)")?;
            add_patterns(&mut options.patterns, pattern.as_bytes());
        }
        options.files = operands.collect();
        if options.files.is_empty() {
            options.files.push("-".into());
        }
        Ok(Some(options))
    }

    fn set_syntax(&mut self, syntax: Syntax) -> Result<(), String> {
        if self.syntax.is_some_and(|current| current != syntax) {
            return Err("conflicting pattern syntax options".into());
        }
        self.syntax = Some(syntax);
        Ok(())
    }

    fn read_patterns(&mut self, flag: u8, value: &OsStr) -> Result<(), String> {
        if flag == b'e' {
            add_patterns(&mut self.patterns, value.as_bytes());
        } else {
            use std::io::Read;
            let data = if value == "-" {
                let mut data = Vec::new();
                io::stdin().lock().read_to_end(&mut data).map(|_| data)
            } else {
                fs::read(value)
            }
            .map_err(|error| format!("{}: {error}", value.to_string_lossy()))?;
            if !data.is_empty() {
                // A trailing newline terminates the final pattern in the file.
                add_patterns(
                    &mut self.patterns,
                    data.strip_suffix(b"\n").unwrap_or(&data),
                );
            }
        }
        Ok(())
    }
}

fn write_prefix(output: &mut impl Write, label: Option<&[u8]>) -> io::Result<()> {
    if let Some(label) = label {
        output.write_all(label)?;
        output.write_all(b":")?;
    }
    Ok(())
}

fn scan(
    mut input: impl BufRead,
    output: &mut impl Write,
    options: &Options,
    matcher: &mut Matcher,
    name: &OsStr,
) -> io::Result<bool> {
    let label: &[u8] = if name == "-" {
        b"(standard input)"
    } else {
        name.as_bytes()
    };
    let prefix = options
        .filename
        .unwrap_or(options.files.len() > 1)
        .then_some(label);
    let mut buffer = Vec::new();
    let mut number = 0u64;
    let mut count = 0u64;

    loop {
        buffer.clear();
        if input.read_until(b'\n', &mut buffer)? == 0 {
            break;
        }
        number += 1;
        let line = buffer.strip_suffix(b"\n").unwrap_or(&buffer);
        if matcher.is_match(line)? == options.invert {
            continue;
        }

        count += 1;
        match options.output {
            Output::Quiet => return Ok(true),
            Output::Names => {
                output.write_all(label)?;
                output.write_all(b"\n")?;
                return Ok(true);
            }
            Output::Count => {}
            Output::Lines => {
                write_prefix(output, prefix)?;
                if options.number {
                    write!(output, "{number}:")?;
                }
                output.write_all(line)?;
                output.write_all(b"\n")?;
            }
        }
    }

    if matches!(options.output, Output::Count) {
        write_prefix(output, prefix)?;
        writeln!(output, "{count}")?;
    }
    Ok(count > 0)
}

fn run() -> Result<u8, String> {
    let mut stdout = BufWriter::new(io::stdout().lock());
    let Some(options) = Options::parse()? else {
        stdout
            .write_all(HELP.as_bytes())
            .and_then(|_| stdout.flush())
            .map_err(|error| error.to_string())?;
        return Ok(0);
    };
    let mut matcher = Matcher::compile(
        options.syntax.unwrap_or(Syntax::Basic),
        &options.patterns,
        options.ignore_case,
        options.whole_line,
    )?;
    let mut selected = false;
    let mut failed = false;
    for name in &options.files {
        let result = if name == "-" {
            scan(
                io::stdin().lock(),
                &mut stdout,
                &options,
                &mut matcher,
                name,
            )
        } else {
            File::open(name).and_then(|file| {
                scan(
                    BufReader::new(file),
                    &mut stdout,
                    &options,
                    &mut matcher,
                    name,
                )
            })
        };
        match result {
            Ok(true) if matches!(options.output, Output::Quiet) => return Ok(0),
            Ok(found) => selected |= found,
            Err(error) => {
                eprintln!("rgrep: {}: {error}", name.to_string_lossy());
                failed = true;
            }
        }
    }

    stdout.flush().map_err(|error| error.to_string())?;
    Ok(if failed { 2 } else { u8::from(!selected) })
}

fn main() -> ExitCode {
    match run() {
        Ok(status) => ExitCode::from(status),
        Err(error) => {
            eprintln!("rgrep: {error}");
            ExitCode::from(2)
        }
    }
}
