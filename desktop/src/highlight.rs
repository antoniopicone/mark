//! Syntax colours for fenced code blocks, in the preview and in the editor.
//!
//! This is a small lexer, not a parser: it finds comments, strings, numbers, keywords and the
//! names that stand out by their shape. It needs no grammar files, so it adds little to the app.

use rune::{Color, Span};

use crate::theme::{self, Pal};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Keyword,
    Str,
    /// Numbers and constants such as `true` and `null`.
    Number,
    Comment,
    /// A called or declared function, and a command in a shell script.
    Function,
    /// A type name, and a tag in HTML or XML.
    Type,
    /// A variable such as `$HOME`, a key, a property or an attribute.
    Name,
    /// A decorator, an annotation or a preprocessor line.
    Meta,
    /// A line that a diff adds or removes.
    Added,
    Removed,
}

/// A coloured byte range. The ranges of one text come in order and do not overlap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tok {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

/// A longer block stays in one colour.
const MAX_SOURCE: usize = 100_000;

/// The language words of a code language whose syntax is close to C's, or to a script's.
struct Syntax {
    line_comments: &'static [&'static str],
    block_comment: Option<(&'static str, &'static str)>,
    quotes: &'static [u8],
    /// Whether `"""` and `'''` open a string that ends at the same three quotes.
    triple: bool,
    /// The quotes whose strings can go on to the next line.
    multiline: &'static [u8],
    keywords: &'static str,
    types: &'static str,
    constants: &'static str,
    /// Whether the case of a keyword does not count, as in SQL.
    any_case: bool,
    /// Whether a name such as `String` is a type.
    capital_types: bool,
    /// `$name` and `${name}`.
    dollar: bool,
    /// `@name`.
    at: bool,
}

const PLAIN: Syntax = Syntax {
    line_comments: &[],
    block_comment: None,
    quotes: b"\"'",
    triple: false,
    multiline: b"",
    keywords: "",
    types: "",
    constants: "true false null",
    any_case: false,
    capital_types: false,
    dollar: false,
    at: false,
};

const C_LIKE: Syntax = Syntax { line_comments: &["//"], block_comment: Some(("/*", "*/")), capital_types: true, ..PLAIN };

const PYTHON: Syntax = Syntax {
    line_comments: &["#"],
    triple: true,
    keywords: "and as assert async await break case class continue def del elif else except finally for from global if import in is lambda match nonlocal not or pass raise return try while with yield self cls",
    types: "int float str bool bytes list dict set tuple object complex frozenset",
    constants: "True False None",
    capital_types: true,
    at: true,
    ..PLAIN
};

const SHELL: Syntax = Syntax {
    line_comments: &["#"],
    multiline: b"\"'",
    keywords: "if then elif else fi for in do done while until case esac function return local export readonly declare unset shift source alias set trap exit break continue select time",
    constants: "true false",
    dollar: true,
    ..PLAIN
};

const POWERSHELL: Syntax = Syntax {
    line_comments: &["#"],
    block_comment: Some(("<#", "#>")),
    keywords: "begin break catch class continue data do dynamicparam else elseif end enum exit filter finally for foreach from function if in param process return switch throw trap try until using while",
    constants: "",
    any_case: true,
    dollar: true,
    ..PLAIN
};

const JAVA: Syntax = Syntax {
    triple: true,
    keywords: "abstract assert break case catch class continue default do else enum extends final finally for goto if implements import instanceof interface native new package private protected public record return sealed permits static strictfp super switch synchronized this throw throws transient try var volatile while yield",
    types: "boolean byte char double float int long short void",
    at: true,
    ..C_LIKE
};

const JAVASCRIPT: Syntax = Syntax {
    quotes: b"\"'`",
    multiline: b"`",
    keywords: "as async await break case catch class const continue debugger default delete do else export extends finally for from function get if import in instanceof let new of return set static super switch this throw try typeof var void while with yield",
    constants: "true false null undefined NaN Infinity",
    at: true,
    ..C_LIKE
};

const TYPESCRIPT: Syntax = Syntax {
    keywords: "abstract as asserts async await break case catch class const continue debugger declare default delete do else enum export extends finally for from function get if implements import in infer instanceof interface is keyof let namespace new of private protected public readonly return satisfies set static super switch this throw try type typeof var void while with yield",
    types: "any bigint boolean never number object string symbol unknown",
    ..JAVASCRIPT
};

const C: Syntax = Syntax {
    keywords: "auto break case const continue default do else enum extern for goto if inline register restrict return sizeof static struct switch typedef union volatile while",
    types: "bool char double float int long short signed unsigned void size_t ssize_t int8_t int16_t int32_t int64_t uint8_t uint16_t uint32_t uint64_t FILE",
    constants: "true false NULL",
    capital_types: false,
    ..C_LIKE
};

const CPP: Syntax = Syntax {
    keywords: "alignas alignof auto break case catch class co_await co_return co_yield concept const consteval constexpr constinit const_cast continue decltype default delete do dynamic_cast else enum explicit export extern final for friend goto if inline mutable namespace new noexcept operator override private protected public register reinterpret_cast requires return sizeof static static_assert static_cast struct switch template this thread_local throw try typedef typeid typename union using virtual volatile while",
    types: "bool char char8_t char16_t char32_t double float int long short signed unsigned void wchar_t size_t int8_t int16_t int32_t int64_t uint8_t uint16_t uint32_t uint64_t",
    constants: "true false nullptr NULL",
    capital_types: true,
    ..C_LIKE
};

const CSHARP: Syntax = Syntax {
    triple: true,
    keywords: "abstract as async await base break case catch checked class const continue default delegate do else enum event explicit extern finally fixed for foreach get goto if implicit in init interface internal is lock namespace new operator out override params partial private protected public readonly record ref return sealed set sizeof stackalloc static struct switch this throw try typeof unchecked unsafe using var virtual volatile when where while yield",
    types: "bool byte char decimal double dynamic float int long nint object sbyte short string uint ulong ushort void",
    ..C_LIKE
};

const GO: Syntax = Syntax {
    quotes: b"\"'`",
    multiline: b"`",
    keywords: "break case chan const continue default defer else fallthrough for func go goto if import interface map package range return select struct switch type var",
    types: "any bool byte complex64 complex128 error float32 float64 int int8 int16 int32 int64 rune string uint uint8 uint16 uint32 uint64 uintptr",
    constants: "true false nil iota",
    ..C_LIKE
};

const RUST: Syntax = Syntax {
    multiline: b"\"",
    keywords: "as async await break const continue crate dyn else enum extern fn for if impl in let loop match mod move mut pub ref return self static struct super trait type unsafe use where while",
    types: "bool char f32 f64 i8 i16 i32 i64 i128 isize str u8 u16 u32 u64 u128 usize",
    constants: "true false",
    ..C_LIKE
};

const SWIFT: Syntax = Syntax {
    quotes: b"\"",
    triple: true,
    keywords: "actor as associatedtype async await break case catch class continue default defer deinit do else enum extension fallthrough fileprivate final for func guard if import in init inout internal is lazy let mutating open operator override private protocol public repeat rethrows return self Self some static struct subscript super switch throw throws try typealias unowned var weak where while",
    constants: "true false nil",
    at: true,
    ..C_LIKE
};

const KOTLIN: Syntax = Syntax {
    triple: true,
    keywords: "abstract actual annotation as break by catch class companion const constructor continue crossinline data do else enum expect external final finally for fun if import in infix init inline inner interface internal is lateinit noinline object open operator out override package private protected public reified return sealed super suspend tailrec this throw try typealias val var vararg when where while",
    at: true,
    ..C_LIKE
};

const PHP: Syntax = Syntax {
    line_comments: &["//", "#"],
    multiline: b"\"'",
    keywords: "abstract and array as break callable case catch class clone const continue declare default do echo else elseif empty enddeclare endfor endforeach endif endswitch endwhile enum extends final finally fn for foreach function global goto if implements include include_once instanceof insteadof interface isset list match namespace new or print private protected public readonly require require_once return static switch throw trait try unset use var while xor yield",
    types: "bool float int mixed never object string void iterable",
    constants: "true false null TRUE FALSE NULL",
    dollar: true,
    ..C_LIKE
};

const RUBY: Syntax = Syntax {
    line_comments: &["#"],
    keywords: "alias and begin break case class def defined do else elsif end ensure extend for if in include module next not or redo require require_relative rescue retry return self super then undef unless until when while yield attr_accessor attr_reader attr_writer",
    constants: "true false nil",
    capital_types: true,
    dollar: true,
    at: true,
    ..PLAIN
};

const LUA: Syntax = Syntax {
    line_comments: &["--"],
    block_comment: Some(("--[[", "]]")),
    keywords: "and break do else elseif end for function goto if in local not or repeat return then until while",
    constants: "true false nil",
    ..PLAIN
};

const SQL: Syntax = Syntax {
    line_comments: &["--"],
    block_comment: Some(("/*", "*/")),
    multiline: b"'",
    keywords: "add all alter and any as asc begin between by cascade case check column commit constraint create cross database default delete desc distinct drop else end except exists explain foreign from full function grant group having if in index inner insert intersect into is join key left like limit not offset on or order outer over partition primary procedure references returning revoke right rollback schema select set table then transaction trigger truncate union unique update using values view when where window with",
    types: "bigint bit blob boolean char date datetime decimal double float int integer json jsonb numeric real serial smallint text time timestamp timestamptz uuid varchar",
    any_case: true,
    ..PLAIN
};

const DOCKERFILE: Syntax = Syntax {
    line_comments: &["#"],
    keywords: "ADD ARG AS CMD COPY ENTRYPOINT ENV EXPOSE FROM HEALTHCHECK LABEL MAINTAINER ONBUILD RUN SHELL STOPSIGNAL USER VOLUME WORKDIR",
    dollar: true,
    ..PLAIN
};

/// A language that has a lexer.
enum Lang {
    Code(&'static Syntax),
    Shell,
    Json,
    /// YAML, TOML and INI files: keys, values and `#` comments.
    Config,
    Markup,
    Css,
    Diff,
}

/// The language of a fence's first word, such as `python`, `py` or `{.python}`.
fn lang(name: &str) -> Option<Lang> {
    use Lang::*;
    Some(match name.to_ascii_lowercase().as_str() {
        "python" | "py" | "python3" => Code(&PYTHON),
        "bash" | "sh" | "shell" | "zsh" | "fish" | "ksh" | "shellscript" | "linux" | "unix" | "terminal" | "console" | "shellsession" | "shell-session" | "cli" => Shell,
        "powershell" | "ps1" | "pwsh" => Code(&POWERSHELL),
        "java" => Code(&JAVA),
        "javascript" | "js" | "jsx" | "mjs" | "cjs" | "node" => Code(&JAVASCRIPT),
        "typescript" | "ts" | "tsx" => Code(&TYPESCRIPT),
        "c" | "h" => Code(&C),
        "cpp" | "c++" | "cc" | "cxx" | "hpp" => Code(&CPP),
        "csharp" | "c#" | "cs" => Code(&CSHARP),
        "go" | "golang" => Code(&GO),
        "rust" | "rs" => Code(&RUST),
        "swift" => Code(&SWIFT),
        "kotlin" | "kt" | "kts" => Code(&KOTLIN),
        "php" => Code(&PHP),
        "ruby" | "rb" => Code(&RUBY),
        "lua" => Code(&LUA),
        "sql" | "mysql" | "postgres" | "postgresql" | "sqlite" | "plsql" => Code(&SQL),
        "dockerfile" | "docker" => Code(&DOCKERFILE),
        "json" | "jsonc" | "json5" => Json,
        "yaml" | "yml" | "toml" | "ini" | "conf" | "properties" | "env" | "dotenv" | "systemd" | "service" => Config,
        "html" | "xml" | "xhtml" | "svg" | "plist" | "vue" => Markup,
        "css" | "scss" | "less" => Css,
        "diff" | "patch" => Diff,
        _ => return None,
    })
}

/// The language word of a fence line, empty when it names none.
pub fn fence_lang(line: &str) -> &str {
    let info = line.trim_start().trim_start_matches(['`', '~']).trim_start();
    let info = info.trim_start_matches(['{', '.']);
    info.split(|c: char| c.is_whitespace() || matches!(c, ',' | '{' | '}' | ':')).next().unwrap_or("")
}

/// The coloured ranges of `src`, written in the language `name`.
pub fn tokens(name: &str, src: &str) -> Vec<Tok> {
    let mut out = Out(Vec::new());
    if src.len() > MAX_SOURCE {
        return out.0;
    }
    match lang(name) {
        Some(Lang::Code(s)) => code(s, src, &mut out),
        Some(Lang::Shell) => shell_text(src, &mut out),
        Some(Lang::Json) => json(src, &mut out),
        Some(Lang::Config) => config(src, &mut out),
        Some(Lang::Markup) => markup(src, &mut out),
        Some(Lang::Css) => css(src, &mut out),
        Some(Lang::Diff) => diff(src, &mut out),
        None => {}
    }
    out.0
}

struct Out(Vec<Tok>);

impl Out {
    fn push(&mut self, start: usize, end: usize, kind: Kind) {
        if start < end {
            self.0.push(Tok { start, end, kind });
        }
    }
}

// Every scan below stops only at an ASCII byte or at the end, so each range it returns starts
// and ends between characters. A byte of 0x80 or more is part of a letter.

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

fn word_end(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && is_word(b[i]) {
        i += 1;
    }
    i
}

fn line_end(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i] != b'\n' {
        i += 1;
    }
    i
}

/// The end of the text that closes with `close`, searched from `i`, or the end of `src`.
fn after(src: &str, i: usize, close: &str) -> usize {
    src[i..].find(close).map_or(src.len(), |n| i + n + close.len())
}

/// The end of the string that opens with the quote at `i`. Without `multiline`, a string
/// that does not close ends with its line, so one stray quote colours no more than that.
fn string_end(b: &[u8], i: usize, escapes: bool, multiline: bool) -> usize {
    let q = b[i];
    let mut j = i + 1;
    while j < b.len() {
        match b[j] {
            b'\\' if escapes && j + 1 < b.len() && b[j + 1] != b'\n' => j += 2,
            b'\n' if !multiline => return j,
            c if c == q => return j + 1,
            _ => j += 1,
        }
    }
    b.len()
}

fn number_end(b: &[u8], mut i: usize) -> usize {
    while i < b.len() {
        let c = b[i];
        let exponent_sign = matches!(c, b'+' | b'-') && matches!(b[i - 1], b'e' | b'E') && b.get(i + 1).is_some_and(u8::is_ascii_digit);
        // `1..5` is a range: its dots belong to no number.
        let point = c == b'.' && b.get(i + 1).is_some_and(u8::is_ascii_digit);
        if c.is_ascii_alphanumeric() || c == b'_' || point || exponent_sign {
            i += 1;
        } else {
            break;
        }
    }
    i
}

/// The next byte after spaces and tabs.
fn next_byte(b: &[u8], mut i: usize) -> Option<u8> {
    while i < b.len() && matches!(b[i], b' ' | b'\t') {
        i += 1;
    }
    b.get(i).copied()
}

fn has_word(list: &str, w: &str, any_case: bool) -> bool {
    list.split(' ').any(|k| if any_case { k.eq_ignore_ascii_case(w) } else { k == w })
}

/// The length of a terminal prompt at the start of a line, such as `$ ` or `me@host:~$ `.
fn prompt_len(line: &str) -> Option<usize> {
    let ws = line.len() - line.trim_start().len();
    let t = &line[ws..];
    if t.starts_with("$ ") {
        return Some(ws + 2);
    }
    // `user@host`, then the folder, then `$` for a user or `#` for root.
    let end = t.find("$ ").into_iter().chain(t.find("# ")).min()?;
    let head = &t[..end];
    let (user, host) = head.split_once('@')?;
    let named = !user.is_empty() && !user.contains(' ') && !host.is_empty() && !host.starts_with(' ');
    (named && (host.contains(':') || !host.contains(' '))).then_some(ws + end + 2)
}

/// A shell script, or a session copied from a terminal. In a session, which starts with a
/// prompt, only the commands take colours: the other lines are what they printed.
fn shell_text(src: &str, out: &mut Out) {
    if !src.lines().find(|l| !l.trim().is_empty()).is_some_and(|l| prompt_len(l).is_some()) {
        return code(&SHELL, src, out);
    }
    let mut lines = src.split_inclusive('\n').peekable();
    let mut at = 0;
    while let Some(line) = lines.next() {
        let start = at;
        at += line.len();
        let Some(n) = prompt_len(line.trim_end_matches('\n')) else { continue };
        out.push(start, start + line[..n].trim_end().len(), Kind::Comment);
        // A command goes on while its lines end with a backslash.
        let mut last = line;
        while last.trim_end_matches('\n').ends_with('\\') {
            let Some(next) = lines.next() else { break };
            at += next.len();
            last = next;
        }
        let first = out.0.len();
        code(&SHELL, &src[start + n..at], out);
        for t in &mut out.0[first..] {
            t.start += start + n;
            t.end += start + n;
        }
    }
}

/// The commands that run the command named after them, and their options that take a value.
fn runner(w: &str) -> Option<&'static [&'static str]> {
    Some(match w {
        "sudo" | "doas" => &["-u", "-g", "-h", "-p", "-C", "-U"],
        "xargs" => &["-n", "-I", "-P", "-L", "-d", "-s"],
        "nice" | "watch" => &["-n"],
        "env" => &["-u", "-C"],
        "time" | "nohup" | "exec" | "setsid" | "command" | "builtin" | "then" | "do" | "else" | "elif" | "if" | "while" | "until" => &[],
        _ => return None,
    })
}

fn code(s: &'static Syntax, src: &str, out: &mut Out) {
    let b = src.as_bytes();
    let shell = s.keywords == SHELL.keywords;
    let rust = s.keywords == RUST.keywords;
    let c_family = s.keywords == C.keywords || s.keywords == CPP.keywords || s.keywords == CSHARP.keywords;
    let js = s.quotes == JAVASCRIPT.quotes && s.keywords != GO.keywords;
    // In a shell script, whether the next word is the name of a command.
    let mut command = true;
    // The options with a value of the command that runs the next one, as `-u` of `sudo`.
    let mut valued: &[&str] = &[];
    // Whether the next word is such a value.
    let mut value = false;
    // The heredoc words whose text starts on the next line.
    let mut heredocs: Vec<&str> = Vec::new();
    // The last byte that is no space and no part of a comment, to tell `/` from a pattern.
    let mut last = 0u8;
    let mut last_word = "";
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let rest = &b[i..];
        if c == b'\n' {
            command = true;
            valued = &[];
            value = false;
            i += 1;
            for end in heredocs.drain(..) {
                let start = i;
                while i < b.len() {
                    let e = line_end(b, i);
                    let done = src[i..e].trim() == end;
                    if done {
                        out.push(start, i, Kind::Str);
                        out.push(i, e, Kind::Keyword);
                        i = (e + 1).min(b.len());
                        break;
                    }
                    i = (e + 1).min(b.len());
                    if i == b.len() {
                        out.push(start, i, Kind::Str);
                    }
                }
            }
            continue;
        }
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if let Some((open, close)) = s.block_comment {
            if rest.starts_with(open.as_bytes()) {
                let e = after(src, i + open.len(), close);
                out.push(i, e, Kind::Comment);
                i = e;
                continue;
            }
        }
        // In a shell script `#` opens a comment only at the start of a word: `$#` and `a#b` do not.
        let word_start = i == 0 || b[i - 1].is_ascii_whitespace() || matches!(b[i - 1], b';' | b'(' | b'&' | b'|');
        if s.line_comments.iter().any(|m| rest.starts_with(m.as_bytes()) && (!shell || word_start)) {
            let e = line_end(b, i);
            out.push(i, e, Kind::Comment);
            i = e;
            continue;
        }
        if c_family && c == b'#' && src[..i].rsplit('\n').next().is_some_and(|l| l.trim().is_empty()) {
            // `#include <stdio.h>`: the directive, then its text as code.
            let e = word_end(b, i + 1);
            out.push(i, e, Kind::Meta);
            i = e;
            if b[..e].ends_with(b"include") {
                let a = i + src[i..].len() - src[i..].trim_start_matches([' ', '\t']).len();
                if b.get(a) == Some(&b'<') {
                    let z = after(&src[..line_end(b, a)], a, ">");
                    out.push(a, z, Kind::Str);
                    i = z;
                }
            }
            continue;
        }
        if js && c == b'/' && (matches!(last, 0 | b'(' | b',' | b'=' | b':' | b'[' | b'!' | b'&' | b'|' | b'?' | b'{' | b'}' | b';') || last_word == "return") {
            // A regular expression such as `/["']/g`: its quotes open no string.
            let mut j = i + 1;
            let mut class = false;
            while j < b.len() && b[j] != b'\n' && (class || b[j] != b'/') {
                match b[j] {
                    b'\\' if j + 1 < b.len() && b[j + 1] != b'\n' => j += 1,
                    b'[' => class = true,
                    b']' => class = false,
                    _ => {}
                }
                j += 1;
            }
            if b.get(j) == Some(&b'/') {
                let e = word_end(b, j + 1);
                out.push(i, e, Kind::Str);
                i = e;
                last = b'/';
                last_word = "";
                continue;
            }
        }
        if shell && c == b'-' && (i == 0 || b[i - 1].is_ascii_whitespace()) && b.get(i + 1).is_some_and(|&n| is_word(n) || n == b'-') {
            // An option such as `-la` or `--force`. Its value after `=` stays apart.
            let mut e = i + 1;
            while e < b.len() && (is_word(b[e]) || b[e] == b'-') {
                e += 1;
            }
            out.push(i, e, Kind::Meta);
            let w = &src[i..e];
            value = command && valued.contains(&w);
            // `find` runs the command after these.
            if matches!(w, "-exec" | "-execdir" | "-ok") {
                command = true;
                valued = &[];
            }
            i = e;
            last = b'a';
            last_word = "";
            continue;
        }
        if s.quotes.contains(&c) {
            if rust && c == b'\'' {
                // `'a'` is a character, and `'a` is a lifetime.
                let ch = src[i + 1..].chars().next();
                let is_char = ch.is_some_and(|ch| ch == '\\' || b.get(i + 1 + ch.len_utf8()) == Some(&b'\''));
                if !is_char {
                    let e = word_end(b, i + 1);
                    out.push(i, e, Kind::Meta);
                    i = e;
                    last = b'a';
                    continue;
                }
            }
            let three = [c, c, c];
            let e = if s.triple && rest.starts_with(&three) {
                after(src, i + 3, if c == b'"' { "\"\"\"" } else { "'''" })
            } else {
                // A shell's single quotes take a backslash as it is.
                string_end(b, i, !(shell && c == b'\''), s.multiline.contains(&c))
            };
            out.push(i, e, Kind::Str);
            i = e;
            last = c;
            last_word = "";
            command = false;
            continue;
        }
        if s.dollar && c == b'$' {
            let e = match b.get(i + 1) {
                Some(b'{') => after(&src[..line_end(b, i)], i + 2, "}"),
                Some(&n) if is_word(n) => word_end(b, i + 1),
                Some(b'#' | b'?' | b'@' | b'*' | b'!' | b'$' | b'-') if shell => i + 2,
                _ => i + 1,
            };
            if e > i + 1 {
                out.push(i, e, Kind::Name);
                command = false;
            }
            i = e;
            last = b'a';
            continue;
        }
        if s.at && c == b'@' && b.get(i + 1).is_some_and(|&n| is_word(n)) {
            let e = word_end(b, i + 1);
            out.push(i, e, Kind::Meta);
            i = e;
            last = b'a';
            continue;
        }
        if c.is_ascii_digit() && !(shell && command) {
            let e = number_end(b, i + 1);
            out.push(i, e, Kind::Number);
            i = e;
            last = b'0';
            last_word = "";
            continue;
        }
        if is_word(c) {
            let mut e = word_end(b, i);
            // A shell word holds more than letters: `apt-get`, `./run.sh` and `--force`.
            if shell {
                while e < b.len() && (is_word(b[e]) || matches!(b[e], b'-' | b'.' | b'/')) {
                    e += 1;
                }
            }
            let w = &src[i..e];
            // `r"..."`, `f'...'` and `br#"..."#`: the letters before a quote belong to the string.
            if rust && matches!(w, "r" | "br" | "cr") {
                let hashes = b[e..].iter().take_while(|&&x| x == b'#').count();
                if b.get(e + hashes) == Some(&b'"') {
                    let close = format!("\"{}", "#".repeat(hashes));
                    let z = after(src, e + hashes + 1, &close);
                    out.push(i, z, Kind::Str);
                    i = z;
                    last = b'"';
                    continue;
                }
            }
            if s.triple && s.keywords == PYTHON.keywords && w.len() <= 2 && w.bytes().all(|x| b"rRbBfFuU".contains(&x)) && matches!(b.get(e), Some(b'"' | b'\'')) {
                let q = b[e];
                let z = if b[e..].starts_with(&[q, q, q]) {
                    after(src, e + 3, if q == b'"' { "\"\"\"" } else { "'''" })
                } else {
                    string_end(b, e, true, false)
                };
                out.push(i, z, Kind::Str);
                i = z;
                last = q;
                continue;
            }
            if shell && value {
                value = false;
                i = e;
                last = b'a';
                continue;
            }
            if shell && command && b.get(e) == Some(&b'=') {
                // `LANG=C sort`: the command comes after the variable and its value.
                out.push(i, e, Kind::Name);
                i = e + 1;
                match b.get(i) {
                    Some(&q @ (b'"' | b'\'')) => {
                        let z = string_end(b, i, q == b'"', true);
                        out.push(i, z, Kind::Str);
                        i = z;
                    }
                    _ => {
                        let z = (i..b.len()).find(|&j| b[j].is_ascii_whitespace() || b";|&()<>$`\\".contains(&b[j])).unwrap_or(b.len());
                        if z > i && src[i..z].bytes().all(|c| c.is_ascii_digit()) {
                            out.push(i, z, Kind::Number);
                        }
                        i = z;
                        // `x=$(date)`: what follows is part of the value.
                        command = !matches!(b.get(z), Some(b'$' | b'`' | b'\\'));
                    }
                }
                last = b'a';
                continue;
            }
            // After a dot a word is a member, so `file.type` is no keyword.
            let member = i > 0 && b[i - 1] == b'.';
            let kind = if !member && has_word(s.keywords, w, s.any_case) {
                Some(Kind::Keyword)
            } else if !member && has_word(s.constants, w, s.any_case) {
                Some(Kind::Number)
            } else if !member && has_word(s.types, w, s.any_case) {
                Some(Kind::Type)
            } else if shell {
                if b.get(e) == Some(&b'=') {
                    Some(Kind::Name)
                } else if w.starts_with(|c: char| c.is_ascii_digit()) {
                    Some(Kind::Number)
                } else {
                    (command && !(i > 0 && b[i - 1] == b'-')).then_some(Kind::Function)
                }
            } else if s.capital_types && w.starts_with(|c: char| c.is_ascii_uppercase()) && w.bytes().any(|c| c.is_ascii_lowercase()) {
                Some(Kind::Type)
            } else if next_byte(b, e) == Some(b'(') || (rust && b.get(e) == Some(&b'!') && b.get(e + 1) != Some(&b'=')) {
                Some(Kind::Function)
            } else {
                None
            };
            if let Some(k) = kind {
                out.push(i, e, k);
            }
            if shell {
                match runner(w).filter(|_| command) {
                    Some(options) => valued = options,
                    None => command = false,
                }
            }
            i = e;
            last = b'a';
            last_word = w;
            continue;
        }
        if shell {
            match c {
                b'|' | b';' | b'&' | b'(' | b')' | b'`' => {
                    command = true;
                    valued = &[];
                }
                // An escaped character opens no string, and an escaped newline ends no command.
                b'\\' => i += src[i + 1..].chars().next().map_or(0, char::len_utf8),
                b'<' if rest.starts_with(b"<<") && !rest.starts_with(b"<<<") => {
                    let mut a = i + 2;
                    while a < b.len() && matches!(b[a], b'-' | b' ' | b'\'' | b'"') {
                        a += 1;
                    }
                    let z = word_end(b, a);
                    if z > a && !b[a].is_ascii_digit() {
                        out.push(a, z, Kind::Keyword);
                        heredocs.push(&src[a..z]);
                        i = z;
                        continue;
                    }
                    i += 1;
                }
                _ => {}
            }
        }
        last = c;
        last_word = "";
        i += 1;
    }
}

fn json(src: &str, out: &mut Out) {
    let b = src.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let e = match c {
            b'"' | b'\'' => {
                let e = string_end(b, i, true, false);
                out.push(i, e, if next_byte(b, e) == Some(b':') { Kind::Name } else { Kind::Str });
                e
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                let e = line_end(b, i);
                out.push(i, e, Kind::Comment);
                e
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let e = after(src, i + 2, "*/");
                out.push(i, e, Kind::Comment);
                e
            }
            _ if c.is_ascii_digit() || (c == b'-' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) => {
                let e = number_end(b, i + 1);
                out.push(i, e, Kind::Number);
                e
            }
            _ if is_word(c) => {
                let e = word_end(b, i);
                if next_byte(b, e) == Some(b':') {
                    out.push(i, e, Kind::Name);
                } else if matches!(&src[i..e], "true" | "false" | "null") {
                    out.push(i, e, Kind::Number);
                }
                e
            }
            _ => i + 1,
        };
        i = e;
    }
}

/// YAML, TOML and INI, one line at a time.
fn config(src: &str, out: &mut Out) {
    let b = src.as_bytes();
    let mut at = 0;
    for line in src.split('\n') {
        let end = at + line.len();
        let mut i = at + (line.len() - line.trim_start().len());
        // The dash of a YAML list item.
        while i + 1 < end && b[i] == b'-' && b[i + 1] == b' ' {
            i += 2;
        }
        let t = &src[i..end];
        if t.starts_with('[') && t.trim_end().ends_with(']') && !t.contains(',') {
            out.push(i, i + t.trim_end().len(), Kind::Type);
            at = end + 1;
            continue;
        }
        if !t.starts_with(['#', ';']) {
            // The key ends at the first `=`, or at a `:` before a space or the line's end.
            let key = (i..end).find(|&j| b[j] == b'=' || (b[j] == b':' && (j + 1 == end || b[j + 1].is_ascii_whitespace())));
            if let Some(j) = key.filter(|&j| !src[i..j].contains([' ', '#']) || b[j] == b'=') {
                out.push(i, i + src[i..j].trim_end().len(), Kind::Name);
                i = j + 1;
            }
        }
        while i < end {
            let c = b[i];
            let spaced = i == at || b[i - 1].is_ascii_whitespace();
            let e = if spaced && (c == b'#' || (c == b';' && src[at..i].trim().is_empty())) {
                out.push(i, end, Kind::Comment);
                end
            } else if c == b'"' || c == b'\'' {
                let e = string_end(&b[..end], i, c == b'"', false);
                // An apostrophe inside a plain word opens no string.
                if i > at && is_word(b[i - 1]) {
                    i + 1
                } else {
                    out.push(i, e, Kind::Str);
                    e
                }
            } else if is_word(c) {
                let mut e = i;
                while e < end && (is_word(b[e]) || matches!(b[e], b'-' | b'.' | b':' | b'+')) {
                    e += 1;
                }
                let w = &src[i..e];
                if matches!(w, "true" | "false" | "null" | "yes" | "no" | "on" | "off") || (c.is_ascii_digit() && w.bytes().all(|c| c.is_ascii_digit() || b"._-+:eTZ".contains(&c))) {
                    out.push(i, e, Kind::Number);
                }
                e
            } else {
                i + 1
            };
            i = e;
        }
        at = end + 1;
    }
}

/// HTML and XML: tags, attributes, quoted values and comments.
fn markup(src: &str, out: &mut Out) {
    let b = src.as_bytes();
    let mut tag = false;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let name_end = |mut j: usize| {
            while j < b.len() && (is_word(b[j]) || matches!(b[j], b'-' | b':' | b'.')) {
                j += 1;
            }
            j
        };
        let e = if b[i..].starts_with(b"<!--") {
            let e = after(src, i + 4, "-->");
            out.push(i, e, Kind::Comment);
            e
        } else if !tag && (b[i..].starts_with(b"<!") || b[i..].starts_with(b"<?")) {
            let e = after(src, i + 2, ">");
            out.push(i, e, Kind::Meta);
            e
        } else if !tag && c == b'<' {
            let a = i + 1 + usize::from(b.get(i + 1) == Some(&b'/'));
            let e = name_end(a);
            if e > a {
                out.push(a, e, Kind::Type);
                tag = true;
            }
            e.max(i + 1)
        } else if tag && c == b'>' {
            tag = false;
            i + 1
        } else if tag && (c == b'"' || c == b'\'') {
            let e = string_end(b, i, false, true);
            out.push(i, e, Kind::Str);
            e
        } else if tag && is_word(c) {
            let e = name_end(i);
            out.push(i, e, Kind::Name);
            e
        } else {
            i + 1
        };
        i = e;
    }
}

fn css(src: &str, out: &mut Out) {
    let b = src.as_bytes();
    let mut depth = 0usize;
    // Whether the text is after a property's `:`.
    let mut value = false;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let name_end = |mut j: usize| {
            while j < b.len() && (is_word(b[j]) || b[j] == b'-') {
                j += 1;
            }
            j
        };
        let e = match c {
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let e = after(src, i + 2, "*/");
                out.push(i, e, Kind::Comment);
                e
            }
            b'"' | b'\'' => {
                let e = string_end(b, i, true, false);
                out.push(i, e, Kind::Str);
                e
            }
            b'{' | b'}' | b';' => {
                depth = match c {
                    b'{' => depth + 1,
                    b'}' => depth.saturating_sub(1),
                    _ => depth,
                };
                value = false;
                i + 1
            }
            b'@' => {
                let e = name_end(i + 1);
                out.push(i, e, Kind::Keyword);
                e
            }
            b':' if depth > 0 => {
                value = true;
                i + 1
            }
            // A colour such as `#fff`, or a length such as `1.5em` or `50%`.
            b'#' if value => {
                let e = name_end(i + 1);
                out.push(i, e, Kind::Number);
                e
            }
            _ if c.is_ascii_digit() => {
                let mut e = number_end(b, i + 1);
                e += usize::from(b.get(e) == Some(&b'%'));
                out.push(i, e, Kind::Number);
                e
            }
            _ if is_word(c) || c == b'-' => {
                let e = name_end(i);
                if value {
                    if b.get(e) == Some(&b'(') {
                        out.push(i, e, Kind::Function);
                    }
                } else {
                    // Before a `{` on the same rule, a word is a selector.
                    let selector = depth == 0 || b[e..].iter().find(|&&x| matches!(x, b'{' | b';' | b'}')) == Some(&b'{');
                    out.push(i, e, if selector { Kind::Type } else { Kind::Name });
                }
                e
            }
            _ => i + 1,
        };
        i = e;
    }
}

fn diff(src: &str, out: &mut Out) {
    let mut at = 0;
    for line in src.split('\n') {
        let kind = if line.starts_with("+++") || line.starts_with("---") || line.starts_with("diff ") || line.starts_with("index ") {
            Some(Kind::Meta)
        } else if line.starts_with("@@") {
            Some(Kind::Function)
        } else if line.starts_with('+') {
            Some(Kind::Added)
        } else if line.starts_with('-') {
            Some(Kind::Removed)
        } else {
            None
        };
        if let Some(k) = kind {
            out.push(at, at + line.len(), k);
        }
        at += line.len() + 1;
    }
}

/// The colour of a kind of code, on the palette's code background.
pub fn color(p: &Pal, kind: Kind) -> Color {
    let (light, dark) = match kind {
        Kind::Keyword => return p.acc,
        Kind::Comment => return p.mute,
        Kind::Removed => return p.err,
        Kind::Str | Kind::Added => ("#4a6a1c", "#a9c77d"),
        Kind::Number => ("#94500a", "#e0a566"),
        Kind::Function => ("#1d5c96", "#85b5e2"),
        Kind::Type => ("#0d6a64", "#6fc4b8"),
        Kind::Name => ("#8c3a55", "#e29caf"),
        Kind::Meta => ("#78610f", "#d3bd6a"),
    };
    theme::hex(if p.dark { dark } else { light })
}

/// The spans that colour `toks`.
pub fn spans(p: &Pal, toks: &[Tok]) -> Vec<Span> {
    toks.iter().map(|t| Span { color: Some(color(p, t.kind)), ..Span::new(t.start, t.end) }).collect()
}

/// The tokens of each line of a note that is inside a code block, with ranges in that line.
/// The editor needs them by line, and a comment or a string can span several lines. It finds
/// the same blocks as the editor's source highlighting.
pub fn note_lines(text: &str) -> std::collections::HashMap<usize, Vec<Tok>> {
    let mut found = std::collections::HashMap::new();
    let mut lines = text.split('\n').enumerate();
    let mut at = 0;
    let mut math = false;
    // The open block: its language, where its code starts, and the number of its first line.
    let mut open: Option<(&str, usize, usize)> = None;
    let mut close = |(name, start, first): (&str, usize, usize), end: usize| {
        let src = &text[start.min(end)..end];
        let toks = tokens(name, src);
        let mut next = 0;
        let mut from = 0;
        for (n, line) in src.split('\n').enumerate() {
            let to = from + line.len();
            while toks.get(next).is_some_and(|t| t.end <= from) {
                next += 1;
            }
            let here: Vec<Tok> = toks[next..]
                .iter()
                .take_while(|t| t.start < to)
                .map(|t| Tok { start: t.start.max(from) - from, end: t.end.min(to) - from, kind: t.kind })
                .filter(|t| t.start < t.end)
                .collect();
            if !here.is_empty() {
                found.insert(first + n, here);
            }
            from = to + 1;
        }
    };
    for (i, line) in &mut lines {
        let start = at;
        at += line.len() + 1;
        if !math && crate::md::is_fence(line) {
            match open.take() {
                // The newline before the closing fence is no part of the code.
                Some(block) => close(block, start.saturating_sub(1)),
                None => open = Some((fence_lang(line), at, i + 1)),
            }
        } else if open.is_none() && crate::md::is_math_fence(line) {
            math = !math;
        }
    }
    // A block that is still being typed has no closing fence.
    if let Some(block) = open {
        close(block, text.len());
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::*;

    /// The coloured words of `src`.
    fn words<'a>(name: &str, src: &'a str) -> Vec<(Kind, &'a str)> {
        tokens(name, src).into_iter().map(|t| (t.kind, &src[t.start..t.end])).collect()
    }

    fn has(name: &str, src: &str, want: &[(Kind, &str)]) {
        let got = words(name, src);
        for w in want {
            assert!(got.contains(w), "{name}: no {w:?} in {got:?}");
        }
    }

    #[test]
    fn the_known_languages_are_coloured() {
        has("python", "@cache\ndef area(r: float) -> float:\n    \"\"\"Doc\n    it's\"\"\"\n    return 3.14 * r  # note", &[(Meta, "@cache"), (Keyword, "def"), (Function, "area"), (Type, "float"), (Str, "\"\"\"Doc\n    it's\"\"\""), (Number, "3.14"), (Comment, "# note")]);
        has("py", "x = f'{a}' if True else None", &[(Str, "f'{a}'"), (Number, "True"), (Number, "None")]);
        has("bash", "# setup\nNAME=\"mark\"\nif [ $# -eq 0 ]; then\n  echo \"hi ${NAME}\" | grep -v x\nfi", &[(Comment, "# setup"), (Name, "NAME"), (Str, "\"mark\""), (Keyword, "if"), (Name, "$#"), (Function, "echo"), (Function, "grep"), (Keyword, "fi")]);
        has("sh", "cat <<EOF\nit's here\nEOF\nls", &[(Str, "it's here\n"), (Keyword, "EOF"), (Function, "ls")]);
        has("java", "@Override\npublic String toString() { return \"a\"; /* b */ }", &[(Meta, "@Override"), (Keyword, "public"), (Type, "String"), (Function, "toString"), (Str, "\"a\""), (Comment, "/* b */")]);
        has("js", "const re = /[\"']/g; let s = `a\nb`; x = a / 2 // half", &[(Keyword, "const"), (Str, "/[\"']/g"), (Str, "`a\nb`"), (Number, "2"), (Comment, "// half")]);
        has("ts", "interface A { n: number }", &[(Keyword, "interface"), (Type, "number")]);
        has("c", "#include <stdio.h>\nint main(void) { return 0; }", &[(Meta, "#include"), (Str, "<stdio.h>"), (Type, "int"), (Function, "main")]);
        has("cpp", "auto x = nullptr;", &[(Keyword, "auto"), (Number, "nullptr")]);
        has("c#", "public string Name { get; set; }", &[(Type, "string"), (Keyword, "get")]);
        has("go", "func main() { for i := range 10 {} }", &[(Keyword, "func"), (Function, "main"), (Number, "10")]);
        has("rust", "fn f<'a>(s: &'a str) -> char { println!(r#\"a \"b\"\"#); 'x' }", &[(Keyword, "fn"), (Meta, "'a"), (Type, "str"), (Function, "println"), (Str, "r#\"a \"b\"\"#"), (Str, "'x'")]);
        has("swift", "let a: Int = 1", &[(Keyword, "let"), (Type, "Int")]);
        has("kotlin", "fun main() = println(\"x\")", &[(Keyword, "fun"), (Function, "println")]);
        has("php", "<?php $a = 'x'; # c", &[(Name, "$a"), (Str, "'x'"), (Comment, "# c")]);
        has("ruby", "def hi\n  @name = nil\nend", &[(Keyword, "def"), (Meta, "@name"), (Number, "nil")]);
        has("lua", "--[[ a\nb ]] local x = 1 -- c", &[(Comment, "--[[ a\nb ]]"), (Keyword, "local"), (Comment, "-- c")]);
        has("SQL", "SELECT name FROM users WHERE id = 1 -- one", &[(Keyword, "SELECT"), (Keyword, "FROM"), (Number, "1"), (Comment, "-- one")]);
        has("powershell", "ForEach ($x in $list) { }", &[(Keyword, "ForEach"), (Name, "$x")]);
        has("dockerfile", "FROM rust:1\nRUN cargo build", &[(Keyword, "FROM"), (Keyword, "RUN")]);
        has("json", "{\"a\": [1, -2.5e+3, true, \"b\"]}", &[(Name, "\"a\""), (Number, "1"), (Number, "-2.5e+3"), (Number, "true"), (Str, "\"b\"")]);
        has("yaml", "# c\n- name: it's fine\n  on: true\n  url: http://a.b/#x", &[(Comment, "# c"), (Name, "name"), (Number, "true"), (Name, "url")]);
        has("toml", "[package]\nversion = \"1.0\" # v", &[(Type, "[package]"), (Name, "version"), (Str, "\"1.0\""), (Comment, "# v")]);
        has("html", "<!DOCTYPE html><a href=\"/x\">it's</a><!-- c -->", &[(Meta, "<!DOCTYPE html>"), (Type, "a"), (Name, "href"), (Str, "\"/x\""), (Comment, "<!-- c -->")]);
        has("css", "a:hover { color: #fff; width: calc(50% - 1px) }", &[(Type, "a"), (Name, "color"), (Number, "#fff"), (Function, "calc"), (Number, "50%")]);
        has("diff", "@@ -1 +1 @@\n-a\n+b", &[(Removed, "-a"), (Added, "+b")]);
    }

    #[test]
    fn linux_commands() {
        let commands = |src: &'static str| words("bash", src).into_iter().filter(|w| w.0 == Function).map(|w| w.1).collect::<Vec<_>>();
        assert_eq!(commands("sudo apt-get install -y nginx"), ["sudo", "apt-get"]);
        assert_eq!(commands("sudo -u www-data ls -la /var/www"), ["sudo", "ls"]);
        assert_eq!(commands("ps aux | grep nginx && systemctl restart nginx; df -h"), ["ps", "grep", "systemctl", "df"]);
        assert_eq!(commands("find . -name '*.log' -exec rm {} \\;"), ["find", "rm"]);
        assert_eq!(commands("ls | xargs -n 1 basename"), ["ls", "xargs", "basename"]);
        assert_eq!(commands("LANG=C DEBUG=1 sort f.txt"), ["sort"]);
        assert_eq!(commands("today=$(date +%F)"), ["date"]);
        assert_eq!(commands("tar -czf a.tgz \\\n  src docs\nchmod 755 run.sh"), ["tar", "chmod"]);
        has("linux", "tar --exclude=node_modules -xzf a.tgz", &[(Function, "tar"), (Meta, "--exclude"), (Meta, "-xzf")]);
    }

    #[test]
    fn a_terminal_session_colours_only_its_commands() {
        let session = "$ ls -l\ntotal 8\nit's -rw file\nme@web:~/site$ sudo reboot\nroot@web:/# echo a \\\n  --b\ndone";
        assert_eq!(
            words("console", session),
            [(Comment, "$"), (Function, "ls"), (Meta, "-l"), (Comment, "me@web:~/site$"), (Function, "sudo"), (Function, "reboot"), (Comment, "root@web:/#"), (Function, "echo"), (Meta, "--b")]
        );
        // A script that names a prompt further down is no session.
        has("bash", "# note: a@b# c\nls", &[(Function, "ls")]);
    }

    #[test]
    fn apostrophes_do_not_colour_the_prose_around_them() {
        assert!(!words("yaml", "note: it's what's here").iter().any(|w| w.0 == Str));
        assert!(!words("html", "<p>it's</p>").iter().any(|w| w.0 == Str));
        assert!(words("python", "x = 'open\ny = 1").contains(&(Number, "1")));
        assert!(!words("bash", "echo it\\'s done").iter().any(|w| w.0 == Str));
    }

    #[test]
    fn an_unknown_language_stays_plain() {
        assert!(tokens("", "if x").is_empty());
        assert!(tokens("brainfuck", "if x").is_empty());
        assert!(tokens("python", &"x = 1\n".repeat(MAX_SOURCE)).is_empty());
    }

    #[test]
    fn fence_words() {
        for (line, want) in [("```python", "python"), ("  ``` Rust ,ignore", "Rust"), ("```{.js .x}", "js"), ("~~~sh", "sh"), ("```c++ title=\"a\"", "c++"), ("```", "")] {
            assert_eq!(fence_lang(line), want, "{line}");
        }
    }

    /// Every range of every lexer is in order, inside the text and between characters.
    #[test]
    fn odd_input_gives_valid_ranges() {
        let parts = ["a", "é", "€", "𝄞", " ", "\n", "\"", "'", "`", "\\", "/", "*", "#", "$", "{", "}", "<", ">", "!", "-", "=", ":", ";", "@", "r", "f", "1", ".", "e", "+", "<<", "\"\"\"", "<!--", "/*", "--[[", "include", "EOF", "(", ")", "[", "]", "%", "$ ", "a@b:~# ", "sudo ", "-u ", "\\\n"];
        let names = ["python", "bash", "console", "powershell", "java", "js", "ts", "c", "cpp", "cs", "go", "rust", "swift", "kotlin", "php", "ruby", "lua", "sql", "dockerfile", "json", "yaml", "html", "css", "diff"];
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        for _ in 0..4000 {
            let mut src = String::new();
            for _ in 0..40 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                src.push_str(parts[(seed % parts.len() as u64) as usize]);
            }
            for name in names {
                let mut end = 0;
                for t in tokens(name, &src) {
                    assert!(t.start >= end && t.end > t.start && t.end <= src.len(), "{name} {t:?} {src:?}");
                    assert!(src.is_char_boundary(t.start) && src.is_char_boundary(t.end), "{name} {t:?} {src:?}");
                    end = t.end;
                }
            }
            for toks in note_lines(&format!("```c\n{src}\n```")).values() {
                assert!(!toks.is_empty());
            }
        }
    }

    #[test]
    fn the_editor_gets_ranges_by_line() {
        let note = "a\n```python\nx = \"\"\"one\ntwo\"\"\"\n```\nif\n```js\n// open";
        let got = note_lines(note);
        let at = |i: usize| got.get(&i).map(|v| v.iter().map(|t| (t.kind, &note.split('\n').nth(i).unwrap()[t.start..t.end])).collect::<Vec<_>>());
        assert_eq!(at(2), Some(vec![(Str, "\"\"\"one")]));
        assert_eq!(at(3), Some(vec![(Str, "two\"\"\"")]));
        assert_eq!(at(5), None);
        assert_eq!(at(7), Some(vec![(Comment, "// open")]));
    }
}
