"""Check GNU grep parity and rgrep's documented NUL limits under LC_ALL=C."""
import os
import pathlib
import subprocess
import tempfile

ENV = {**os.environ, "LC_ALL": "C"}
PROGRAMS = ("/usr/bin/grep", "./target/debug/rgrep")

cases = [
    (["-n", "error"], b"info\nerror: disk\n"),
    (["-F", "a+b"], b"a+b\naaab\n"),
    (["-E", "a+b"], b"a+b\naaab\n"),
    (["a+b"], b"a+b\naaab\n"),
    (["-P", "foo(?=bar)"], b"foobar\nfoobaz\n"),
    (["-x", "x"], b"x"),
    (["missing"], b"present\n"),
    (["-E", "["], b""),
    (["-q", "x"], b"x\n"),
    (["-a", "x"], b"\xffx\n\x00x\n"),
    (["-in", "a"], b"B\nA\n"),
    (["-vc", "a"], b"a\nb\nc\n"),
    (["-Fx", ""], b"\na\n\n"),
    (["-F", ""], b""),
    (["-F", "-e", "ababaca", "-e", "done"], b"abababaca\nabababa\ndone\n"),
    (["-Fi", "aBaC"], b"ABAbaC\nabAB\n"),
    (["-Fix", "abc"], b"ABC\nxABC\n"),
    (["-aF", b"\xffx"], b"z\xffx\n\xffy\n"),
    (["-n", "^$"], b"xyz\n\n"),
    (["-efoo", "-e", "bar"], b"foo\nbar\nbaz\n"),
    (["-E", r"(a)\1"], b"ab\naa\n"),
    (["-xP", "a|ab"], b"abc\nab\na\n"),
    (["-Px", "(*UTF)a"], b"a\nab\nba\n"),
    (["-Pix", "(?x)a # comment"], b"A\nAB\nBA\n"),
    (["--", "-foo"], b"-foo\nfoo\n"),
    (["-H", "foo", "-"], b"foo\n"),
    (["-l", "foo", "-"], b"foo\n"),
    (["-e", "a\nb\n"], b"a\nb\n\nc\n"),
    (["-e", "\n"], b"a\nb\n\nc\n"),
    (["-P", "-e", "a", "-e", "b"], b"a\nb\n"),
    (["-f", "-"], b"a\nb\n"),
]

with tempfile.TemporaryDirectory() as directory:
    root = pathlib.Path(directory)
    one, two, patterns, empty, missing = [
        root / name for name in ("one", "two", "patterns", "empty", "missing")
    ]
    one.write_bytes(b"foo\nx\n")
    two.write_bytes(b"bar\nfoo")
    patterns.write_bytes(b"foo\nbar\n")
    empty.write_bytes(b"")
    cases.extend((args, b"") for args in [
        ["-n", "foo", one, two],
        ["-h", "foo", one, two],
        ["-c", "foo", one, two],
        ["-l", "foo", one, two],
        ["-f", patterns, one, two],
        ["-f", empty, one],
        ["-vf", empty, one],
        ["-q", "foo", missing, one],
        ["foo", missing, one],
        ["-q", "none", missing, one],
    ])
    for args, data in cases:
        gnu, rust = [
            subprocess.run([program, *args], input=data, capture_output=True, env=ENV)
            for program in PROGRAMS
        ]
        expected = gnu.returncode, gnu.stdout, bool(gnu.stderr)
        actual = rust.returncode, rust.stdout, bool(rust.stderr)
        assert actual == expected, (args, expected, actual)

    patterns.write_bytes(b"a\0b\n")
    nul_cases = [
        (["-a", mode, *args], expected)
        for mode in ("-G", "-E")
        for args, expected in [
            (["a.b"], (0, b"acb\n", False)),
            (["-f", patterns], (2, b"", True)),
        ]
    ]
    for args, expected in nul_cases:
        result = subprocess.run(
            [PROGRAMS[1], *args], input=b"a\0b\nacb\n", capture_output=True, env=ENV
        )
        actual = result.returncode, result.stdout, bool(result.stderr)
        assert actual == expected, (args, expected, actual)

print(f"{len(cases)} comparison cases passed")
print(f"{len(nul_cases)} NUL behavior cases passed")
