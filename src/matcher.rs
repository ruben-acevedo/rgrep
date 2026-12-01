use std::ffi::CString;
use std::io;
use std::mem::MaybeUninit;
use std::ptr::{self, NonNull};

use pcre2_sys as pcre;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    Basic,
    Extended,
    Fixed,
    Perl,
}

pub enum Matcher {
    Fixed {
        patterns: Vec<FixedPattern>,
        ignore_case: bool,
        whole_line: bool,
    },
    Posix {
        patterns: Vec<PosixRegex>,
        whole_line: bool,
    },
    Perl(Option<PerlRegex>),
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
                patterns: patterns
                    .iter()
                    .map(|pattern| FixedPattern::new(pattern, ignore_case, whole_line))
                    .collect(),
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
                    return Err("-P supports only one pattern".into());
                }
                Self::Perl(
                    patterns
                        .first()
                        .map(|pattern| PerlRegex::compile(pattern, ignore_case, whole_line))
                        .transpose()?,
                )
            }
        })
    }

    pub fn is_match(&mut self, line: &[u8]) -> io::Result<bool> {
        match self {
            Self::Fixed {
                patterns,
                ignore_case,
                whole_line,
            } => Ok(patterns.iter().any(|pattern| {
                if *whole_line {
                    if *ignore_case {
                        line.eq_ignore_ascii_case(&pattern.bytes)
                    } else {
                        line == pattern.bytes
                    }
                } else {
                    pattern.is_substring_of(line, *ignore_case)
                }
            })),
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
            Self::Perl(Some(pattern)) => pattern.is_match(line),
            Self::Perl(None) => Ok(false),
        }
    }
}

pub struct FixedPattern {
    bytes: Vec<u8>,
    prefix_lengths: Vec<usize>,
}

impl FixedPattern {
    fn new(bytes: &[u8], ignore_case: bool, whole_line: bool) -> Self {
        let mut pattern = Self {
            bytes: bytes.to_vec(),
            prefix_lengths: Vec::new(),
        };
        if !whole_line && bytes.len() > 1 {
            pattern.prefix_lengths.reserve_exact(bytes.len());
            pattern.prefix_lengths.push(0);
            let mut matched = 0;
            for &byte in &bytes[1..] {
                matched = pattern.advance(matched, byte, ignore_case);
                pattern.prefix_lengths.push(matched);
            }
        }
        pattern
    }

    fn is_substring_of(&self, line: &[u8], ignore_case: bool) -> bool {
        match self.bytes.as_slice() {
            [] => return true,
            [byte] if !ignore_case => return line.contains(byte),
            _ if self.bytes.len() > line.len() => return false,
            _ => {}
        }
        let mut matched = 0;
        for &byte in line {
            matched = self.advance(matched, byte, ignore_case);
            if matched == self.bytes.len() {
                return true;
            }
        }
        false
    }

    fn advance(&self, mut matched: usize, byte: u8, ignore_case: bool) -> usize {
        // KMP reuses the longest prefix that still matches after a mismatch.
        loop {
            let expected = self.bytes[matched];
            if expected == byte || (ignore_case && expected.eq_ignore_ascii_case(&byte)) {
                return matched + 1;
            }
            if matched == 0 {
                return 0;
            }
            matched = self.prefix_lengths[matched - 1];
        }
    }
}

pub struct PerlRegex {
    code: NonNull<pcre::pcre2_code_8>,
    match_data: NonNull<pcre::pcre2_match_data_8>,
}

impl PerlRegex {
    fn compile(pattern: &[u8], ignore_case: bool, whole_line: bool) -> Result<Self, String> {
        std::str::from_utf8(pattern).map_err(|error| error.to_string())?;
        let mut flags = 0;
        if ignore_case {
            flags |= pcre::PCRE2_CASELESS;
        }
        if whole_line {
            flags |= pcre::PCRE2_ANCHORED | pcre::PCRE2_ENDANCHORED;
        }
        let mut status = 0;
        let mut offset = 0;
        // SAFETY: The pattern is readable for its given length and both outputs are writable.
        unsafe {
            let code = pcre::pcre2_compile_8(
                pattern.as_ptr(),
                pattern.len(),
                flags,
                &mut status,
                &mut offset,
                ptr::null_mut(),
            );
            let code = NonNull::new(code)
                .ok_or_else(|| format!("PCRE2 at byte {offset}: {}", perl_error(status)))?;
            let data = pcre::pcre2_match_data_create_from_pattern_8(code.as_ptr(), ptr::null_mut());
            let Some(match_data) = NonNull::new(data) else {
                pcre::pcre2_code_free_8(code.as_ptr());
                return Err("PCRE2 could not allocate match data".into());
            };
            Ok(Self { code, match_data })
        }
    }

    fn is_match(&mut self, line: &[u8]) -> io::Result<bool> {
        // SAFETY: Both PCRE2 objects are live, match data is exclusive, and the line length is valid.
        let status = unsafe {
            pcre::pcre2_match_8(
                self.code.as_ptr(),
                line.as_ptr(),
                line.len(),
                0,
                0,
                self.match_data.as_ptr(),
                ptr::null_mut(),
            )
        };
        match status {
            pcre::PCRE2_ERROR_NOMATCH => Ok(false),
            0.. => Ok(true),
            _ => Err(io::Error::other(format!("PCRE2: {}", perl_error(status)))),
        }
    }
}

impl Drop for PerlRegex {
    fn drop(&mut self) {
        // SAFETY: This instance owns both allocations and frees each one once.
        unsafe {
            pcre::pcre2_match_data_free_8(self.match_data.as_ptr());
            pcre::pcre2_code_free_8(self.code.as_ptr());
        }
    }
}

fn perl_error(status: libc::c_int) -> String {
    let mut bytes = [0; 256];
    // SAFETY: The writable buffer has the length passed to PCRE2.
    let len = unsafe { pcre::pcre2_get_error_message_8(status, bytes.as_mut_ptr(), bytes.len()) };
    match usize::try_from(len) {
        Ok(len) => String::from_utf8_lossy(&bytes[..len]).into_owned(),
        Err(_) => format!("error {status}"),
    }
}

pub struct PosixRegex(libc::regex_t);

impl PosixRegex {
    fn compile(pattern: &[u8], flags: libc::c_int) -> Result<Self, String> {
        let pattern = CString::new(pattern).map_err(|_| "NUL byte in BRE/ERE pattern")?;
        let mut regex = MaybeUninit::<libc::regex_t>::uninit();
        // SAFETY: Both pointers are valid, and regcomp initializes regex on success.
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
            .map_err(|_| io::Error::other("line too long for the POSIX regex engine"))?;
        let mut span = libc::regmatch_t {
            rm_so: 0,
            rm_eo: end,
        };
        // SAFETY: REG_STARTEND bounds reads to the byte range in span.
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
        // SAFETY: This type takes ownership only after regcomp succeeds.
        unsafe { libc::regfree(&mut self.0) }
    }
}

fn regex_error(status: libc::c_int) -> String {
    let mut bytes = [0; 256];
    // SAFETY: With glibc, regerror accepts a null regex pointer for an error code.
    unsafe { libc::regerror(status, ptr::null(), bytes.as_mut_ptr().cast(), bytes.len()) };
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}
