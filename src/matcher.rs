use std::ffi::CString;
use std::io;
use std::mem::MaybeUninit;
use std::ptr;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    Basic,
    Extended,
    Fixed,
    Perl,
}

pub enum Matcher {
    Fixed {
        patterns: Vec<Vec<u8>>,
        ignore_case: bool,
        whole_line: bool,
    },
    Posix {
        patterns: Vec<PosixRegex>,
        whole_line: bool,
    },
    Perl(Vec<pcre2::bytes::Regex>),
}

impl Matcher {
    pub fn compile(
        syntax: Syntax,
        patterns: &[Vec<u8>],
        ignore_case: bool,
        whole_line: bool,
    ) -> Result<Self, String> {
        Ok(match syntax {
            Syntax::Fixed => Self::Fixed {
                patterns: patterns.to_vec(),
                ignore_case,
                whole_line,
            },
            Syntax::Basic | Syntax::Extended => {
                let mut flags = 0;
                if syntax == Syntax::Extended {
                    flags |= libc::REG_EXTENDED;
                }
                if ignore_case {
                    flags |= libc::REG_ICASE;
                }
                let patterns = patterns
                    .iter()
                    .map(|pattern| PosixRegex::compile(pattern, flags))
                    .collect::<Result<_, _>>()?;
                Self::Posix {
                    patterns,
                    whole_line,
                }
            }
            Syntax::Perl => {
                if patterns.len() > 1 {
                    return Err("-P aceita apenas um padrão neste rgrep".into());
                }
                let patterns = patterns
                    .iter()
                    .map(|pattern| {
                        let pattern =
                            std::str::from_utf8(pattern).map_err(|error| error.to_string())?;
                        let pattern = if whole_line {
                            format!(r"\A(?:{pattern})\z")
                        } else {
                            pattern.to_owned()
                        };
                        pcre2::bytes::RegexBuilder::new()
                            .caseless(ignore_case)
                            .build(&pattern)
                            .map_err(|error| error.to_string())
                    })
                    .collect::<Result<_, String>>()?;
                Self::Perl(patterns)
            }
        })
    }

    pub fn is_match(&self, line: &[u8]) -> io::Result<bool> {
        match self {
            Self::Fixed {
                patterns,
                ignore_case,
                whole_line,
            } => {
                let equal = |a: &[u8], b: &[u8]| {
                    if *ignore_case {
                        a.eq_ignore_ascii_case(b)
                    } else {
                        a == b
                    }
                };
                Ok(patterns.iter().any(|pattern| {
                    if *whole_line {
                        equal(line, pattern)
                    } else {
                        pattern.is_empty()
                            || line
                                .windows(pattern.len())
                                .any(|window| equal(window, pattern))
                    }
                }))
            }
            Self::Posix {
                patterns,
                whole_line,
            } => {
                for pattern in patterns {
                    if pattern.is_match(line, *whole_line)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Self::Perl(patterns) => {
                for pattern in patterns {
                    if pattern.is_match(line).map_err(io::Error::other)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }
}

pub struct PosixRegex(libc::regex_t);

impl PosixRegex {
    fn compile(pattern: &[u8], flags: libc::c_int) -> Result<Self, String> {
        let pattern = CString::new(pattern).map_err(|_| "byte NUL no padrão BRE/ERE")?;
        let mut regex = MaybeUninit::<libc::regex_t>::uninit();
        // SAFETY: os ponteiros são válidos e regcomp inicializa regex em caso de sucesso.
        unsafe {
            let status = libc::regcomp(regex.as_mut_ptr(), pattern.as_ptr(), flags);
            if status != 0 {
                return Err(regex_error(status));
            }
            Ok(Self(regex.assume_init()))
        }
    }

    fn is_match(&self, line: &[u8], whole_line: bool) -> io::Result<bool> {
        let end = libc::regoff_t::try_from(line.len())
            .map_err(|_| io::Error::other("linha grande demais para o motor POSIX"))?;
        let mut span = libc::regmatch_t {
            rm_so: 0,
            rm_eo: end,
        };
        // SAFETY: REG_STARTEND limita a leitura ao intervalo de bytes em span.
        let status = unsafe {
            libc::regexec(
                &self.0,
                line.as_ptr().cast(),
                1,
                &mut span,
                libc::REG_STARTEND,
            )
        };
        match status {
            0 => Ok(!whole_line || (span.rm_so == 0 && span.rm_eo == end)),
            libc::REG_NOMATCH => Ok(false),
            _ => Err(io::Error::other(regex_error(status))),
        }
    }
}

impl Drop for PosixRegex {
    fn drop(&mut self) {
        // SAFETY: este tipo só assume propriedade após regcomp bem-sucedido.
        unsafe { libc::regfree(&mut self.0) }
    }
}

fn regex_error(status: libc::c_int) -> String {
    let mut bytes = [0; 256];
    // SAFETY: na glibc, preg pode ser NULL para obter a mensagem do código de erro.
    unsafe { libc::regerror(status, ptr::null(), bytes.as_mut_ptr().cast(), bytes.len()) };
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}
