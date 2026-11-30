//! Markdown analysis shared by the editor, the preview, the panels and the MCP server.
//! It is a port of the design prototype's logic, so the results match it line for line.

use std::collections::BTreeMap;

/// The file name of a note without its folder and without `.md`.
pub fn base(p: &str) -> &str {
    let name = p.rsplit('/').next().unwrap_or(p);
    strip_md(name)
}

/// The folder part of a note path, or an empty string for a root note.
pub fn dir(p: &str) -> &str {
    p.rfind('/').map_or("", |i| &p[..i])
}

pub fn join(d: &str, n: &str) -> String {
    if d.is_empty() { n.to_string() } else { format!("{d}/{n}") }
}

pub fn strip_md(p: &str) -> &str {
    if p.len() >= 3 && p[p.len() - 3..].eq_ignore_ascii_case(".md") { &p[..p.len() - 3] } else { p }
}

/// A path from outside the app (a sync manifest, an MCP call) that stays inside the notes
/// folder on every system: relative, `/`-separated, with no empty, `.`, `..` or hidden parts and
/// no control characters. On Windows a backslash is a separator and a colon names a drive or a
/// stream, so neither may appear there.
pub fn safe_rel(p: &str) -> bool {
    let bad_char = |c: char| c.is_control() || (cfg!(windows) && matches!(c, '\\' | ':'));
    !p.is_empty() && p.len() <= 4096 && !p.chars().any(bad_char) && p.split('/').all(|s| !s.is_empty() && !s.starts_with('.'))
}

/// Makes a name safe as a file name: path separators and colons become dashes.
pub fn clean_name(s: &str) -> String {
    s.chars().map(|c| if matches!(c, '\\' | '/' | ':') { '-' } else { c }).collect::<String>().trim().to_string()
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Lowercased lookup from a note name (or a path without `.md`) to its path.
#[derive(Default, Clone)]
pub struct Names(BTreeMap<String, String>);

impl Names {
    pub fn build(files: &BTreeMap<String, String>) -> Names {
        let mut m = BTreeMap::new();
        for p in files.keys() {
            m.entry(base(p).to_lowercase()).or_insert_with(|| p.clone());
            m.insert(strip_md(p).to_lowercase(), p.clone());
        }
        Names(m)
    }
    pub fn resolve(&self, name: &str) -> Option<&str> {
        self.0.get(&name.trim().to_lowercase()).map(String::as_str)
    }
}

/// The target of a `[[link|alias]]`, without the alias.
pub fn link_target(inner: &str) -> String {
    inner.split('|').next().unwrap_or("").trim().replace('\u{a0}', " ")
}

/// CSS `text-wrap: pretty` keeps a paragraph from ending on one word. Joining the last two
/// words with a no-break space has the same effect on the last line.
pub fn pretty(t: &str) -> String {
    let t = t.trim_end();
    match t.rfind(' ') {
        Some(i) if t[..i].trim_end().contains(' ') => format!("{}\u{a0}{}", &t[..i], &t[i + 1..]),
        _ => t.to_string(),
    }
}

// ---------- Inline tokens ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tok {
    Code,
    Math,
    Wiki,
    Bold,
    Italic,
    Strike,
    Link,
    Tag,
}

/// Finds inline Markdown tokens in one line, as the prototype's `inlineRe` does: the leftmost
/// match wins, and at one position the first kind in this order.
pub fn inline_tokens(s: &str) -> Vec<(Tok, std::ops::Range<usize>)> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if let Some((t, end)) = token_at(s, i) {
            out.push((t, i..end));
            i = end;
        } else {
            i += s[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

fn prev_char(s: &str, i: usize) -> Option<char> {
    s[..i].chars().next_back()
}

/// Index of the first byte at or after `from` that is `stop`, scanning while `ok` holds.
fn scan(b: &[u8], from: usize, ok: impl Fn(u8) -> bool) -> usize {
    let mut j = from;
    while j < b.len() && ok(b[j]) {
        j += 1;
    }
    j
}

fn token_at(s: &str, i: usize) -> Option<(Tok, usize)> {
    let b = s.as_bytes();
    let at = |k: usize| b.get(k).copied();
    let c = b[i];
    // `code`
    if c == b'`' {
        let j = scan(b, i + 1, |x| x != b'`' && x != b'\n');
        if j > i + 1 && at(j) == Some(b'`') {
            return Some((Tok::Code, j + 1));
        }
    }
    // $$math$$ or $math$
    if c == b'$' && !escaped(b, i) {
        if at(i + 1) == Some(b'$') {
            let mut j = i + 2;
            while j + 1 < b.len() && b[j] != b'\n' && b[j] != b'`' {
                if b[j] == b'$' && b[j + 1] == b'$' && !escaped(b, j) {
                    if j > i + 2 {
                        return Some((Tok::Math, j + 2));
                    }
                    break;
                }
                j += 1;
            }
        } else if s[i + 1..].chars().next().is_some_and(|ch| ch != '$' && ch != '\n' && ch != '`' && !ch.is_whitespace()) {
            let mut j = i + 1;
            while j < b.len() && b[j] != b'\n' && b[j] != b'`' {
                if b[j] == b'$' && !escaped(b, j) {
                    let prev_ws = s[..j].chars().next_back().is_some_and(char::is_whitespace);
                    let next_digit = at(j + 1).is_some_and(|x| x.is_ascii_digit());
                    if !prev_ws && !next_digit && j > i + 1 {
                        return Some((Tok::Math, j + 1));
                    }
                    break;
                }
                j += 1;
            }
        }
    }
    // [[wiki]]
    if c == b'[' && at(i + 1) == Some(b'[') {
        let j = scan(b, i + 2, |x| x != b']' && x != b'\n');
        if j > i + 2 && at(j) == Some(b']') && at(j + 1) == Some(b']') {
            return Some((Tok::Wiki, j + 2));
        }
    }
    // **bold** or __bold__
    if (c == b'*' || c == b'_') && at(i + 1) == Some(c) {
        let j = scan(b, i + 2, |x| x != c && x != b'\n');
        if j > i + 2 && at(j) == Some(c) && at(j + 1) == Some(c) {
            return Some((Tok::Bold, j + 2));
        }
    }
    // *italic*
    if c == b'*' {
        if let Some(n) = at(i + 1) {
            if n != b'*' && !(n as char).is_whitespace() {
                let j = scan(b, i + 2, |x| x != b'*' && x != b'\n');
                if at(j) == Some(b'*') {
                    return Some((Tok::Italic, j + 1));
                }
            }
        }
    }
    // _italic_ with no word character on either side
    if c == b'_' && !prev_char(s, i).is_some_and(is_word) {
        if let Some(n) = at(i + 1) {
            if n != b'_' && !(n as char).is_whitespace() {
                let j = scan(b, i + 2, |x| x != b'_' && x != b'\n');
                if at(j) == Some(b'_') && !s[j + 1..].chars().next().is_some_and(is_word) {
                    return Some((Tok::Italic, j + 1));
                }
            }
        }
    }
    // ~~strike~~
    if c == b'~' && at(i + 1) == Some(b'~') {
        let j = scan(b, i + 2, |x| x != b'~' && x != b'\n');
        if j > i + 2 && at(j) == Some(b'~') && at(j + 1) == Some(b'~') {
            return Some((Tok::Strike, j + 2));
        }
    }
    // [text](url)
    if c == b'[' {
        let j = scan(b, i + 1, |x| x != b']' && x != b'\n');
        if j > i + 1 && at(j) == Some(b']') && at(j + 1) == Some(b'(') {
            let k = scan(b, j + 2, |x| x != b')' && !(x as char).is_whitespace());
            if k > j + 2 && at(k) == Some(b')') {
                return Some((Tok::Link, k + 1));
            }
        }
    }
    // #tag
    if c == b'#' && !prev_char(s, i).is_some_and(|p| is_word(p) || p == '#' || p == '&' || p == '/') {
        if at(i + 1).is_some_and(|x| x.is_ascii_alphabetic()) {
            let j = scan(b, i + 2, |x| x.is_ascii_alphanumeric() || x == b'_' || x == b'/' || x == b'-');
            return Some((Tok::Tag, j));
        }
    }
    None
}

// ---------- Line kinds (source highlighting and list continuation) ----------

/// `^(#{1,6})(\s+)(.*)$`: the marker with its spaces, and the heading text.
pub fn heading_line(ln: &str) -> Option<(usize, usize)> {
    let h = ln.bytes().take_while(|&c| c == b'#').count();
    if !(1..=6).contains(&h) {
        return None;
    }
    let sp = ln[h..].chars().take_while(|c| c.is_whitespace()).map(char::len_utf8).sum::<usize>();
    if sp == 0 {
        return None;
    }
    Some((h, h + sp))
}

/// `^\s*([-*_])(\s*\1){2,}\s*$`
pub fn is_hr(ln: &str) -> bool {
    let t: Vec<char> = ln.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3 && matches!(t[0], '-' | '*' | '_') && t.iter().all(|&c| c == t[0])
}

/// `^(\s*>+\s?)`: the length of the quote prefix.
pub fn quote_prefix(ln: &str) -> Option<usize> {
    let ws = ln.len() - ln.trim_start().len();
    let rest = &ln[ws..];
    let g = rest.bytes().take_while(|&c| c == b'>').count();
    if g == 0 {
        return None;
    }
    let mut end = ws + g;
    if let Some(c) = ln[end..].chars().next() {
        if c.is_whitespace() {
            end += c.len_utf8();
        }
    }
    Some(end)
}

/// A list line: `^(\s*)([-*+]|\d+[.)])(\s+)(\[[ xX]\]\s)?(.*)$`.
#[derive(Clone, Debug)]
pub struct ListLine {
    pub indent: usize,
    /// The marker's byte range.
    pub marker: std::ops::Range<usize>,
    /// The end of the spaces after the marker.
    pub after: usize,
    /// The task box `[ ] ` byte range, with one trailing space.
    pub task: Option<std::ops::Range<usize>>,
    pub done: bool,
    /// Where the item's text starts.
    pub text: usize,
    /// The number of an ordered marker and its closing `.` or `)`.
    pub number: Option<(u64, char)>,
}

pub fn list_line(ln: &str) -> Option<ListLine> {
    let b = ln.as_bytes();
    let indent = ln.len() - ln.trim_start().len();
    let mut i = indent;
    let start = i;
    let mut number = None;
    match b.get(i) {
        Some(b'-' | b'*' | b'+') => i += 1,
        Some(c) if c.is_ascii_digit() => {
            let j = scan(b, i, |x| x.is_ascii_digit());
            match b.get(j) {
                Some(&p @ (b'.' | b')')) => {
                    number = Some((ln[i..j].parse::<u64>().unwrap_or(0), p as char));
                    i = j + 1;
                }
                _ => return None,
            }
        }
        _ => return None,
    }
    let marker = start..i;
    let sp = ln[i..].chars().take_while(|c| c.is_whitespace()).map(char::len_utf8).sum::<usize>();
    if sp == 0 {
        return None;
    }
    let after = i + sp;
    let mut task = None;
    let mut done = false;
    let mut text = after;
    if b.get(after) == Some(&b'[') && b.get(after + 2) == Some(&b']') {
        if let Some(&m) = b.get(after + 1) {
            if matches!(m, b' ' | b'x' | b'X') {
                if let Some(c) = ln[after + 3..].chars().next() {
                    if c.is_whitespace() {
                        task = Some(after..after + 3 + c.len_utf8());
                        done = m != b' ';
                        text = after + 3 + c.len_utf8();
                    }
                }
            }
        }
    }
    Some(ListLine { indent, marker, after, task, done, text, number })
}

/// Numbers the ordered list that holds line `at` again, one step apart from its first item.
/// Only the items at the indent of line `at` change. Each change is the byte range of an old
/// number in `text` and the new number, from first to last.
pub fn renumber(text: &str, at: usize) -> Vec<(std::ops::Range<usize>, String)> {
    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Item,
        Inner,
        Blank,
        Text,
        Stop,
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let Some(me) = lines.get(at).and_then(|l| list_line(l)) else { return Vec::new() };
    if me.number.is_none() {
        return Vec::new();
    }
    let ind = me.indent;
    let kind = |l: &str| match list_line(l) {
        Some(x) if x.indent == ind && x.number.is_some() => Kind::Item,
        Some(x) if x.indent > ind => Kind::Inner,
        Some(_) => Kind::Stop,
        None if l.trim().is_empty() => Kind::Blank,
        // A line indented past the marker belongs to an item, also a code fence.
        None if l.len() - l.trim_start().len() > ind => Kind::Inner,
        None if is_block_start(l) => Kind::Stop,
        None => Kind::Text,
    };
    // A blank line stays in the list when an item, or text indented under one, comes next.
    let next_is_item = |from: usize, up: bool| {
        let mut i = from;
        loop {
            if up {
                if i == 0 {
                    return false;
                }
                i -= 1;
            } else {
                i += 1;
                if i >= lines.len() {
                    return false;
                }
            }
            match kind(lines[i]) {
                Kind::Blank => continue,
                Kind::Item | Kind::Inner => return true,
                Kind::Text => return up,
                Kind::Stop => return false,
            }
        }
    };
    let mut first = at;
    let mut below = Kind::Item;
    let mut i = at;
    while i > 0 {
        i -= 1;
        let k = kind(lines[i]);
        let ok = match k {
            Kind::Item | Kind::Inner | Kind::Text => true,
            // Text under a blank line starts a paragraph after the list.
            Kind::Blank => below != Kind::Text && next_is_item(i, true),
            Kind::Stop => false,
        };
        if !ok {
            break;
        }
        if k == Kind::Item {
            first = i;
        }
        below = k;
    }
    let mut last = at;
    let mut i = at + 1;
    while i < lines.len() {
        let k = kind(lines[i]);
        let ok = match k {
            Kind::Item | Kind::Inner | Kind::Text => true,
            Kind::Blank => next_is_item(i, false),
            Kind::Stop => false,
        };
        if !ok {
            break;
        }
        last = i;
        i += 1;
    }
    let mut starts = Vec::with_capacity(lines.len());
    let mut off = 0;
    for l in &lines {
        starts.push(off);
        off += l.len() + 1;
    }
    let mut out = Vec::new();
    let mut n = None;
    for (i, l) in lines.iter().enumerate().take(last + 1).skip(first) {
        if kind(l) != Kind::Item {
            continue;
        }
        let Some(x) = list_line(l) else { continue };
        let Some((num, _)) = x.number else { continue };
        let want = *n.get_or_insert(num);
        n = Some(want + 1);
        if num != want {
            out.push((starts[i] + x.marker.start..starts[i] + x.marker.end - 1, want.to_string()));
        }
    }
    out
}

/// A fence line opens or closes a code block: `^\s*(```|~~~)`.
pub fn is_fence(ln: &str) -> bool {
    let t = ln.trim_start();
    t.starts_with("```") || t.starts_with("~~~")
}

/// A line that opens or closes a multi-line display math block (`$$`).
pub fn is_math_fence(ln: &str) -> bool {
    ln.trim() == "$$"
}

/// A single-line display math block (`$$...$$`), returning its inner LaTeX.
pub fn single_line_math_block(ln: &str) -> Option<&str> {
    let t = ln.trim();
    let inner = t.strip_prefix("$$")?.strip_suffix("$$")?;
    if inner.trim().is_empty() || inner.contains("$$") {
        return None;
    }
    Some(inner.trim())
}

/// Strips `$...$` or `$$...$$` delimiters from a `Tok::Math` slice.
pub fn strip_math_delims(tok: &str) -> &str {
    if let Some(inner) = tok.strip_prefix("$$").and_then(|s| s.strip_suffix("$$")) {
        inner
    } else if let Some(inner) = tok.strip_prefix('$').and_then(|s| s.strip_suffix('$')) {
        inner
    } else {
        tok
    }
}

// ---------- Tables (GitHub Flavored Markdown) ----------

/// The alignment of a table column, from the colons in its delimiter cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// The part of a table that a line is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TableLine {
    Head,
    Delim,
    Row,
}

/// Whether the byte at `i` comes after an odd number of backslashes.
fn escaped(b: &[u8], i: usize) -> bool {
    b[..i].iter().rev().take_while(|&&c| c == b'\\').count() % 2 == 1
}

/// The byte offsets of the pipes that split a table row. `\|` is a pipe in the text.
pub fn table_pipes(ln: &str) -> Vec<usize> {
    let b = ln.as_bytes();
    (0..b.len()).filter(|&i| b[i] == b'|' && !escaped(b, i)).collect()
}

/// The cells of a table row, as byte ranges without the spaces around them. A pipe at the start
/// or at the end of the line is a border, not a cell.
pub fn table_cells(ln: &str) -> Vec<std::ops::Range<usize>> {
    let b = ln.as_bytes();
    let mut start = ln.len() - ln.trim_start().len();
    let mut end = ln.trim_end().len();
    if start < end && b[start] == b'|' {
        start += 1;
    }
    if end > start && b[end - 1] == b'|' && !escaped(b, end - 1) {
        end -= 1;
    }
    let trim = |a: usize, z: usize| {
        let s = &ln[a..z];
        let a2 = a + (s.len() - s.trim_start().len());
        a2..a2.max(a + s.trim_end().len())
    };
    let mut out = Vec::new();
    let mut a = start;
    for i in start..end {
        if b[i] == b'|' && !escaped(b, i) {
            out.push(trim(a, i));
            a = i + 1;
        }
    }
    out.push(trim(a, end));
    out
}

/// The column alignments of a delimiter row such as `| :--- | :---: | ---: |`, or None when the
/// line is no delimiter row.
pub fn table_delim(ln: &str) -> Option<Vec<Align>> {
    if !ln.contains('|') {
        return None;
    }
    table_cells(ln)
        .into_iter()
        .map(|r| {
            let c = &ln[r];
            let (left, rest) = c.strip_prefix(':').map_or((false, c), |r| (true, r));
            let (right, dashes) = rest.strip_suffix(':').map_or((false, rest), |r| (true, r));
            if dashes.is_empty() || !dashes.bytes().all(|x| x == b'-') {
                return None;
            }
            Some(match (left, right) {
                (true, true) => Align::Center,
                (false, true) => Align::Right,
                _ => Align::Left,
            })
        })
        .collect()
}

/// The column alignments when a table starts at line `i`: a row with a pipe, then a delimiter
/// row with the same number of cells.
fn table_at(lines: &[&str], i: usize) -> Option<Vec<Align>> {
    let head = lines[i];
    if is_block_start(head) || table_pipes(head).is_empty() {
        return None;
    }
    let align = table_delim(lines.get(i + 1)?)?;
    (table_cells(head).len() == align.len()).then_some(align)
}

/// Whether line `i` is a table row: not blank, and no start of another block.
fn table_row_at(lines: &[&str], i: usize) -> bool {
    i < lines.len() && !lines[i].trim().is_empty() && !is_block_start(lines[i])
}

/// The table part of each line, for source highlighting. It finds the same tables as `blocks`.
pub fn table_lines(text: &str) -> Vec<Option<TableLine>> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = vec![None; lines.len()];
    let mut fence = false;
    let mut math = false;
    let mut i = 0;
    while i < lines.len() {
        if lines[i].trim_start().starts_with("```") {
            fence = !fence;
        } else if !fence && is_math_fence(lines[i]) {
            math = !math;
        } else if !fence && !math && single_line_math_block(lines[i]).is_none() && table_at(&lines, i).is_some() {
            out[i] = Some(TableLine::Head);
            out[i + 1] = Some(TableLine::Delim);
            i += 2;
            while table_row_at(&lines, i) {
                out[i] = Some(TableLine::Row);
                i += 1;
            }
            continue;
        }
        i += 1;
    }
    out
}

/// The text of each cell in a row, with `\|` as `|`, as many cells as the table has columns.
fn row_cells(ln: &str, n: usize) -> Vec<String> {
    let mut cells: Vec<String> = table_cells(ln).into_iter().take(n).map(|r| ln[r].replace("\\|", "|")).collect();
    cells.resize(n, String::new());
    cells
}

// ---------- Document facts ----------

#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
    pub level: usize,
    pub text: String,
    pub line: usize,
}

pub fn headings(text: &str) -> Vec<Heading> {
    let mut out = Vec::new();
    let mut fence = false;
    let mut math = false;
    for (i, ln) in text.split('\n').enumerate() {
        if ln.trim_start().starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        if is_math_fence(ln) {
            math = !math;
            continue;
        }
        if math || single_line_math_block(ln).is_some() {
            continue;
        }
        if let Some((h, start)) = heading_line(ln) {
            let mut t = ln[start..].trim_end();
            t = t.trim_end_matches('#').trim_end();
            if t.is_empty() {
                continue;
            }
            let clean = t.replace("**", "").replace("__", "").replace("[[", "").replace("]]", "");
            let clean: String = clean.chars().filter(|c| !matches!(c, '*' | '_' | '`')).collect();
            out.push(Heading { level: h, text: clean, line: i });
        }
    }
    out
}

fn strip_code(t: &str) -> String {
    // Remove fenced code and display math blocks, then inline code spans.
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(a) = rest.find("```") {
        out.push_str(&rest[..a]);
        match rest[a + 3..].find("```") {
            Some(b) => rest = &rest[a + 3 + b + 3..],
            None => {
                rest = &rest[a..];
                break;
            }
        }
    }
    out.push_str(rest);
    let mut no_math = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(a) = rest.find("$$") {
        no_math.push_str(&rest[..a]);
        match rest[a + 2..].find("$$") {
            Some(b) => rest = &rest[a + 2 + b + 2..],
            None => {
                rest = &rest[a..];
                break;
            }
        }
    }
    no_math.push_str(rest);
    let out = no_math;
    let mut res = String::with_capacity(out.len());
    for line in out.split_inclusive('\n') {
        let mut l = line;
        loop {
            let Some(a) = l.find('`') else { break };
            let Some(b) = l[a + 1..].find('`') else { break };
            if b == 0 {
                res.push_str(&l[..a + 1]);
                l = &l[a + 1..];
                continue;
            }
            res.push_str(&l[..a]);
            l = &l[a + 1 + b + 1..];
        }
        res.push_str(l);
    }
    res
}

/// Every `#tag` in a note, lowercased and once each.
pub fn note_tags(text: &str) -> Vec<String> {
    let t = strip_code(text);
    let mut seen: Vec<String> = Vec::new();
    let b = t.as_bytes();
    for (i, c) in t.char_indices() {
        if c != '#' {
            continue;
        }
        let ok_before = match prev_char(&t, i) {
            None => true,
            Some(p) => p.is_whitespace() || p == '(',
        };
        if !ok_before || !b.get(i + 1).is_some_and(|x| x.is_ascii_alphabetic()) {
            continue;
        }
        let j = scan(b, i + 2, |x| x.is_ascii_alphanumeric() || x == b'_' || x == b'/' || x == b'-');
        let tag = t[i + 1..j].to_lowercase();
        if !seen.contains(&tag) {
            seen.push(tag);
        }
    }
    seen
}

/// Tags across all notes with the number of notes using each, most used first.
pub fn tags(files: &BTreeMap<String, String>) -> Vec<(String, usize)> {
    let mut m: BTreeMap<String, usize> = BTreeMap::new();
    for t in files.values() {
        for tag in note_tags(t) {
            *m.entry(tag).or_default() += 1;
        }
    }
    let mut v: Vec<(String, usize)> = m.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v
}

/// The `[[...]]` links in a text, as inner text.
pub fn wiki_links(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    let mut off = 0;
    while let Some(a) = rest.find("[[") {
        let after = &rest[a + 2..];
        let end = after.find(|c| c == ']' || c == '\n');
        match end {
            Some(e) if e > 0 && after[e..].starts_with("]]") => {
                out.push(&text[off + a + 2..off + a + 2 + e]);
                let adv = a + 2 + e + 2;
                off += adv;
                rest = &rest[adv..];
            }
            _ => {
                off += a + 2;
                rest = &rest[a + 2..];
            }
        }
    }
    out
}

/// Notes that link to `active`, with the number of links in each.
pub fn backlinks(files: &BTreeMap<String, String>, active: &str) -> Vec<(String, usize)> {
    let b = base(active).to_lowercase();
    let full = strip_md(active).to_lowercase();
    let mut out = Vec::new();
    for (p, t) in files {
        if p == active {
            continue;
        }
        let n = wiki_links(t).iter().filter(|x| {
            let t = link_target(x).to_lowercase();
            t == b || t == full
        }).count();
        if n > 0 {
            out.push((p.clone(), n));
        }
    }
    out
}

/// Counts words as the prototype does: letter or number runs, fenced code left out.
pub fn words(t: &str) -> usize {
    // A line break ends a word, so each line counts on its own, with no copy of the text.
    let mut fence = false;
    let mut n = 0;
    for ln in t.split('\n') {
        if ln.starts_with("```") || (fence && ln.contains("```")) {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        let mut in_word = false;
        for c in ln.chars() {
            let starts = c.is_alphanumeric();
            let cont = starts || c == '\'' || c == '’' || c == '-';
            if in_word {
                if !cont {
                    in_word = false;
                }
            } else if starts {
                in_word = true;
                n += 1;
            }
        }
    }
    n
}

/// The paragraph (run of non-blank lines) around byte `pos`, as first and last line index.
pub fn para_range(text: &str, pos: usize) -> (usize, usize) {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut li = 0;
    let mut acc = 0;
    while li < lines.len() - 1 {
        if pos <= acc + lines[li].len() {
            break;
        }
        acc += lines[li].len() + 1;
        li += 1;
    }
    if lines[li].trim().is_empty() {
        return (li, li);
    }
    let (mut a, mut b) = (li, li);
    while a > 0 && !lines[a - 1].trim().is_empty() {
        a -= 1;
    }
    while b < lines.len() - 1 && !lines[b + 1].trim().is_empty() {
        b += 1;
    }
    (a, b)
}

/// Fuzzy match of `q` in `s`: a score and the matched character indices.
pub fn fuzzy(q: &str, s: &str) -> Option<(f32, Vec<usize>)> {
    let ql: Vec<char> = q.to_lowercase().chars().collect();
    let sl: Vec<char> = s.to_lowercase().chars().collect();
    if ql.is_empty() {
        return Some((0.0, vec![]));
    }
    let slen = s.chars().count() as f32;
    if let Some(sub) = sl.windows(ql.len()).position(|w| w == ql.as_slice()) {
        let idx = (sub..sub + ql.len()).collect();
        let score = 1000.0 - sub as f32 * 2.0 - slen * 0.1 + if sub == 0 { 50.0 } else { 0.0 };
        return Some((score, idx));
    }
    let (mut j, mut prev, mut score) = (0usize, -2i64, 0.0f32);
    let mut idx = Vec::new();
    for (i, &c) in sl.iter().enumerate() {
        if j >= ql.len() {
            break;
        }
        if c == ql[j] {
            idx.push(i);
            let boundary = i == 0 || matches!(sl[i - 1], ' ' | '\t' | '/' | '_' | '-');
            score += if i as i64 == prev + 1 { 4.0 } else { 1.0 } + if boundary { 3.0 } else { 0.0 };
            prev = i as i64;
            j += 1;
        }
    }
    (j == ql.len()).then_some((score, idx))
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub line: usize,
    /// Byte offset of the match in its line.
    pub col: usize,
    /// Byte offset of the match in the note.
    pub pos: usize,
}

#[derive(Clone, Debug)]
pub struct SearchResult {
    pub path: String,
    pub hits: Vec<Hit>,
    pub name_hit: bool,
}

/// Case-insensitive full-text search, sorted as the prototype sorts.
pub fn search(files: &BTreeMap<String, String>, q: &str) -> Vec<SearchResult> {
    let ql = q.to_lowercase();
    let mut out = Vec::new();
    if ql.is_empty() {
        return out;
    }
    for (p, t) in files {
        // A locked note's text is sealed, so search has nothing to find in it.
        if t.starts_with(crate::lock::MAGIC) {
            continue;
        }
        let mut hits = Vec::new();
        let mut off = 0;
        for (li, ln) in t.split('\n').enumerate() {
            let low = ln.to_lowercase();
            // Lowercasing can change byte lengths; only trust offsets when it does not.
            if low.len() == ln.len() {
                let mut from = 0;
                while let Some(i) = low[from..].find(&ql) {
                    let col = from + i;
                    hits.push(Hit { line: li, col, pos: off + col });
                    from = col + ql.len().max(1);
                    if from >= low.len() {
                        break;
                    }
                }
            } else if low.contains(&ql) {
                hits.push(Hit { line: li, col: 0, pos: off });
            }
            off += ln.len() + 1;
        }
        let name_hit = base(p).to_lowercase().contains(&ql);
        if !hits.is_empty() || name_hit {
            out.push(SearchResult { path: p.clone(), hits, name_hit });
        }
    }
    out.sort_by(|a, b| {
        (b.name_hit as u8).cmp(&(a.name_hit as u8)).then(b.hits.len().cmp(&a.hits.len())).then_with(|| a.path.cmp(&b.path))
    });
    out
}

/// Line index and byte offset of the line start for byte `pos`.
pub fn line_col(text: &str, pos: usize) -> (usize, usize) {
    let pos = pos.min(text.len());
    let mut line = 0;
    let mut ls = 0;
    for (i, b) in text.as_bytes()[..pos].iter().enumerate() {
        if *b == b'\n' {
            line += 1;
            ls = i + 1;
        }
    }
    (line, ls)
}

/// Byte offset where line `line` starts.
pub fn line_start(text: &str, line: usize) -> usize {
    let mut pos = 0;
    for _ in 0..line {
        match text[pos..].find('\n') {
            Some(n) => pos += n + 1,
            None => break,
        }
    }
    pos
}

/// Flips the first task box on line `line`.
pub fn toggle_task(text: &str, line: usize) -> String {
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    if let Some(l) = lines.get_mut(line) {
        if let Some(i) = l.find('[') {
            let b = l.as_bytes();
            if b.get(i + 2) == Some(&b']') {
                match b.get(i + 1) {
                    Some(b' ') => l.replace_range(i + 1..i + 2, "x"),
                    Some(b'x' | b'X') => l.replace_range(i + 1..i + 2, " "),
                    _ => {}
                }
            }
        }
    }
    lines.join("\n")
}

/// Rewrites `[[old]]` and `[[old|alias]]` links to `new`, case-insensitively.
pub fn rewrite_links(text: &str, old: &str, new: &str) -> String {
    let old_l = old.to_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(a) = rest.find("[[") {
        out.push_str(&rest[..a]);
        let after = &rest[a + 2..];
        let Some(e) = after.find("]]") else {
            out.push_str(&rest[a..]);
            rest = "";
            break;
        };
        let inner = &after[..e];
        let (target, alias) = match inner.find('|') {
            Some(k) => (&inner[..k], &inner[k..]),
            None => (inner, ""),
        };
        if !inner.contains('\n') && target.to_lowercase() == old_l {
            out.push_str("[[");
            out.push_str(new);
            out.push_str(alias);
            out.push_str("]]");
        } else {
            out.push_str("[[");
            out.push_str(inner);
            out.push_str("]]");
        }
        rest = &after[e + 2..];
    }
    out.push_str(rest);
    out
}

// ---------- Preview blocks ----------

#[derive(Clone, Debug, Hash)]
pub struct Item {
    pub indent: usize,
    pub marker: String,
    pub task: bool,
    pub done: bool,
    pub text: String,
    pub line: usize,
}

#[derive(Clone, Debug, Hash)]
pub enum Block {
    /// A line of nothing but images.
    Image { line: usize, images: Vec<Img> },
    /// A fenced code block, with the language its fence names (empty for none).
    Pre { line: usize, lang: String, text: String },
    /// A fenced code block marked `mermaid`: a diagram.
    Mermaid { line: usize, text: String },
    /// A display LaTeX math block (`$$...$$`).
    Math { line: usize, text: String },
    Heading { line: usize, level: usize, index: usize, text: String },
    Rule,
    Quote { line: usize, text: String },
    List { line: usize, items: Vec<Item> },
    /// A table: the alignment of each column, the header cells and the body rows. Each row has
    /// one cell for each column.
    Table { line: usize, align: Vec<Align>, head: Vec<String>, rows: Vec<Vec<String>> },
    Para { line: usize, text: String },
}

fn is_list(l: &str) -> bool {
    list_line(l).is_some()
}

fn is_block_start(l: &str) -> bool {
    let t = l.trim_start();
    t.starts_with("```") || is_math_fence(l) || single_line_math_block(l).is_some() || heading_line(l).is_some() || t.starts_with('>') || is_list(l) || is_hr(l) || image_line(l).is_some()
}

/// The file types the preview shows as images, and that sync carries next to the notes.
pub const IMAGE_EXT: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "avif"];

/// Whether a path names an image file, by its extension.
pub fn is_image(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, e)| IMAGE_EXT.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// An image in a note: `![alt](src)`, or `![[name]]` as other Markdown apps write an embed.
#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Img {
    pub alt: String,
    pub src: String,
    /// Written as `![[name]]`: `src` is a file name to find anywhere in the folder.
    pub embed: bool,
}

/// The images of a line that holds only images, with spaces between them.
pub fn image_line(l: &str) -> Option<Vec<Img>> {
    let mut rest = l.trim();
    if !rest.starts_with("![") {
        return None;
    }
    let mut out = Vec::new();
    while !rest.is_empty() {
        let (img, used) = image_at(rest)?;
        out.push(img);
        rest = rest[used..].trim_start();
    }
    Some(out)
}

/// One image at the start of `s`, and how many bytes it takes.
pub fn image_at(s: &str) -> Option<(Img, usize)> {
    if let Some(inner) = s.strip_prefix("![[") {
        let end = inner.find("]]")?;
        let name = inner[..end].split('|').next().unwrap_or("").trim();
        if name.is_empty() || !is_image(name) {
            return None;
        }
        let alt = name.rsplit('/').next().unwrap_or(name);
        let alt = alt.rsplit_once('.').map_or(alt, |(b, _)| b).to_string();
        return Some((Img { alt, src: name.to_string(), embed: true }, 3 + end + 2));
    }
    let inner = s.strip_prefix("![")?;
    let close = inner.find("](")?;
    let alt = &inner[..close];
    if alt.contains(['[', ']', '\n']) {
        return None;
    }
    let after = &inner[close + 2..];
    let end = if after.starts_with('<') { after.find(">)").map(|i| i + 1)? } else { after.find(')')? };
    let src = image_src(&after[..end]);
    if src.is_empty() {
        return None;
    }
    Some((Img { alt: alt.to_string(), src, embed: false }, 2 + close + 2 + end + 1))
}

/// The path or URL of `![alt](…)`: without `<…>`, without a `"title"`, with `%20` and the
/// other escapes decoded for paths.
pub fn image_src(raw: &str) -> String {
    let t = raw.trim();
    if let Some(inner) = t.strip_prefix('<').and_then(|r| r.strip_suffix('>')) {
        return inner.to_string();
    }
    let t = match t.find(" \"") {
        Some(i) => &t[..i],
        None => t,
    };
    if t.contains("://") {
        return t.to_string();
    }
    percent_decode(t)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() {
            let hexval = |c: u8| (c as char).to_digit(16).unwrap_or(0) as u8;
            out.push(hexval(b[i + 1]) * 16 + hexval(b[i + 2]));
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// A path for a Markdown link: spaces and the characters that end a link become escapes.
pub fn link_path(p: &str) -> String {
    let mut out = String::with_capacity(p.len());
    for c in p.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            _ => out.push(c),
        }
    }
    out
}

/// `to` written relative to the folder `from_dir`, both relative to the notes folder, with
/// `../` to go up.
pub fn relative(from_dir: &str, to: &str) -> String {
    let a: Vec<&str> = from_dir.split('/').filter(|s| !s.is_empty()).collect();
    let b: Vec<&str> = to.split('/').filter(|s| !s.is_empty()).collect();
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut parts: Vec<&str> = vec![".."; a.len() - same];
    parts.extend(&b[same..]);
    parts.join("/")
}

/// `rel` inside the folder `dir`, with `.` and `..` resolved. None when it leaves the notes
/// folder.
pub fn resolve(dir: &str, rel: &str) -> Option<String> {
    let mut parts: Vec<&str> = if rel.starts_with('/') { Vec::new() } else { dir.split('/').filter(|s| !s.is_empty()).collect() };
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

/// Splits a note into preview blocks, as the prototype's `renderPreview` does.
/// The lines of a paragraph, a quote or a list item as the preview shows them: each line on its
/// own line, as in the source. Spaces around a line go. A `\` or two spaces that end a line mark
/// a line break in Markdown, and the line breaks anyway, so the mark goes too. A `\` at the end
/// of the last line stays, as Markdown keeps it.
fn join_lines(lines: &[&str]) -> String {
    let n = lines.len();
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        let mut t = l.trim();
        if i + 1 < n {
            if let Some(s) = t.strip_suffix('\\').filter(|s| !s.ends_with('\\')) {
                t = s.trim_end();
            }
        }
        if i > 0 {
            out.push('\n');
        }
        out.push_str(t);
    }
    out
}

pub fn blocks(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut hi = 0;
    while i < lines.len() {
        let ln = lines[i];
        let start = i;
        if ln.trim().is_empty() {
            i += 1;
            continue;
        }
        if ln.trim_start().starts_with("```") {
            let info = ln.trim_start().trim_start_matches('`');
            let mermaid = info.split_whitespace().next().is_some_and(|w| w.trim_matches(['{', '}']).eq_ignore_ascii_case("mermaid"));
            let mut buf = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                buf.push(lines[i]);
                i += 1;
            }
            i += 1;
            let text = buf.join("\n");
            out.push(if mermaid { Block::Mermaid { line: start, text } } else { Block::Pre { line: start, lang: crate::highlight::fence_lang(ln).to_string(), text } });
            continue;
        }
        if let Some(inner) = single_line_math_block(ln) {
            out.push(Block::Math { line: start, text: inner.to_string() });
            i += 1;
            continue;
        }
        if is_math_fence(ln) {
            let mut buf = Vec::new();
            i += 1;
            while i < lines.len() && !is_math_fence(lines[i]) {
                buf.push(lines[i]);
                i += 1;
            }
            i += 1;
            out.push(Block::Math { line: start, text: buf.join("\n") });
            continue;
        }
        if let Some((h, s)) = heading_line(ln) {
            out.push(Block::Heading { line: start, level: h.min(3), index: hi, text: ln[s..].to_string() });
            hi += 1;
            i += 1;
            continue;
        }
        if is_hr(ln) {
            out.push(Block::Rule);
            i += 1;
            continue;
        }
        if let Some(images) = image_line(ln) {
            out.push(Block::Image { line: start, images });
            i += 1;
            continue;
        }
        if ln.trim_start().starts_with('>') {
            let mut buf = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                let p = quote_prefix(lines[i]).unwrap_or(0);
                buf.push(&lines[i][p..]);
                i += 1;
            }
            out.push(Block::Quote { line: start, text: join_lines(&buf) });
            continue;
        }
        if is_list(ln) {
            let mut items = Vec::new();
            // The next number at each open level. A numbered list counts on from its first
            // number, the way CommonMark does, so `1. 1. 1.` shows as 1, 2 and 3.
            let mut levels: Vec<(usize, u64)> = Vec::new();
            while i < lines.len() {
                let Some(l) = list_line(lines[i]) else { break };
                let raw = lines[i];
                // A task box needs one or more spaces after it in the preview.
                let (task, done, text_at) = match &l.task {
                    Some(_) => (true, l.done, l.text + raw[l.text..].len() - raw[l.text..].trim_start().len()),
                    None => (false, false, l.after),
                };
                let indent = raw[..l.indent].chars().map(|c| if c == '\t' { 2 } else { 1 }).sum();
                let item_line = i;
                let mut own = vec![&raw[text_at..]];
                i += 1;
                // Lines under an item that start no new block belong to the item, indented or not.
                while i < lines.len() && !lines[i].trim().is_empty() && !is_block_start(lines[i]) && table_at(&lines, i).is_none() {
                    own.push(lines[i]);
                    i += 1;
                }
                while levels.last().is_some_and(|(d, _)| *d > indent) {
                    levels.pop();
                }
                let marker = match l.number {
                    Some((n, delim)) => {
                        let shown = match levels.last_mut() {
                            Some((d, next)) if *d == indent => {
                                *next += 1;
                                *next - 1
                            }
                            _ => {
                                levels.push((indent, n + 1));
                                n
                            }
                        };
                        format!("{shown}{delim}")
                    }
                    None => {
                        if levels.last().is_some_and(|(d, _)| *d == indent) {
                            levels.pop();
                        }
                        raw[l.marker.clone()].to_string()
                    }
                };
                items.push(Item { indent, marker, task, done, text: join_lines(&own), line: item_line });
            }
            out.push(Block::List { line: start, items });
            continue;
        }
        if let Some(align) = table_at(&lines, i) {
            let n = align.len();
            let head = row_cells(ln, n);
            i += 2;
            let mut rows = Vec::new();
            while table_row_at(&lines, i) {
                rows.push(row_cells(lines[i], n));
                i += 1;
            }
            out.push(Block::Table { line: start, align, head, rows });
            continue;
        }
        let mut buf = Vec::new();
        // A table can start under the lines of a paragraph, as GitHub reads it.
        while i < lines.len() && !lines[i].trim().is_empty() && (buf.is_empty() || (!is_block_start(lines[i]) && table_at(&lines, i).is_none())) {
            buf.push(lines[i]);
            i += 1;
        }
        out.push(Block::Para { line: start, text: join_lines(&buf) });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_follow_the_prototype_order() {
        let s = "See [[Ideas]] and **bold** with *em* and #tag, `code` ~~x~~ [a](b)";
        let t: Vec<Tok> = inline_tokens(s).into_iter().map(|x| x.0).collect();
        assert_eq!(t, vec![Tok::Wiki, Tok::Bold, Tok::Italic, Tok::Tag, Tok::Code, Tok::Strike, Tok::Link]);
        assert!(inline_tokens("a#b").is_empty());
        assert!(inline_tokens("snake_case_name").is_empty());
    }

    #[test]
    fn list_lines_parse_tasks_and_numbers() {
        let l = list_line("  - [x] done").unwrap();
        assert!(l.done && l.task.is_some());
        assert_eq!(list_line("12. twelve").unwrap().number, Some((12, '.')));
        assert!(list_line("-nope").is_none());
    }

    /// Applies the changes from `renumber`, for the tests.
    fn renumbered(text: &str, at: usize) -> String {
        let mut t = text.to_string();
        for (r, n) in renumber(text, at).into_iter().rev() {
            t.replace_range(r, &n);
        }
        t
    }

    #[test]
    fn lists_number_again() {
        // The numbers from the report: one list, numbered from its first item.
        assert_eq!(renumbered("1. a\n2. b\n3. c\n2. d\n2. e\n3. f", 4), "1. a\n2. b\n3. c\n4. d\n5. e\n6. f");
        // A new item in the middle moves the items under it down.
        assert_eq!(renumbered("1. a\n2. new\n2. b\n3. c", 1), "1. a\n2. new\n3. b\n4. c");
        // The first number stays, and `)` stays.
        assert_eq!(renumbered("5) a\n5) b", 1), "5) a\n6) b");
        // Nested items, text under an item and blank lines between items stay in the list.
        let t = "1. a\n   1. inner\n   1. inner\n   more\n\n1. b\nlazy\n1. c";
        assert_eq!(renumbered(t, 0), "1. a\n   1. inner\n   1. inner\n   more\n\n2. b\nlazy\n3. c");
        assert_eq!(renumbered(t, 1), "1. a\n   1. inner\n   2. inner\n   more\n\n1. b\nlazy\n1. c");
        // A paragraph, a heading or a bullet list ends the list.
        assert_eq!(renumbered("1. a\n\nText\n\n1. b", 4), "1. a\n\nText\n\n1. b");
        assert_eq!(renumbered("1. a\n# H\n1. b", 2), "1. a\n# H\n1. b");
        assert_eq!(renumbered("1. a\n- x\n1. b", 2), "1. a\n- x\n1. b");
        assert_eq!(renumbered("Intro\n3. a\n3. b", 2), "Intro\n3. a\n4. b");
        // A line that is no numbered item changes nothing.
        assert!(renumber("- a\n- b", 0).is_empty());
        assert!(renumber("text", 5).is_empty());
    }

    #[test]
    fn preview_counts_on() {
        let markers = |t: &str| match &blocks(t)[..] {
            [Block::List { items, .. }] => items.iter().map(|i| i.marker.clone()).collect::<Vec<_>>(),
            b => panic!("{b:?}"),
        };
        assert_eq!(markers("1. a\n2. b\n3. c\n2. d\n2. e\n3. f"), ["1.", "2.", "3.", "4.", "5.", "6."]);
        assert_eq!(markers("3) a\n1) b"), ["3)", "4)"]);
        assert_eq!(markers("1. a\n  1. x\n  1. y\n1. b\n  1. z"), ["1.", "1.", "2.", "2.", "1."]);
        assert_eq!(markers("1. a\n- b\n1. c"), ["1.", "-", "1."]);
    }

    #[test]
    fn words_and_paragraphs() {
        assert_eq!(words("Hello world, it's 2026.\n```\nskip me\n```\nend"), 5);
        assert_eq!(para_range("a\nb\n\nc", 0), (0, 1));
    }

    #[test]
    fn links_rewrite_with_alias() {
        assert_eq!(rewrite_links("x [[Old|o]] [[old]] [[Other]]", "Old", "New"), "x [[New|o]] [[New]] [[Other]]");
    }

    #[test]
    fn fuzzy_prefers_substrings() {
        let (a, idx) = fuzzy("slo", "On slow software").unwrap();
        assert_eq!(idx, vec![3, 4, 5]);
        let (b, _) = fuzzy("oss", "On slow software").unwrap();
        assert!(a > b);
        assert!(fuzzy("zz", "abc").is_none());
    }
}

#[cfg(test)]
mod image_tests {
    use super::*;

    #[test]
    fn image_lines_parse() {
        let one = image_line("![A cat](attachments/My%20cat.png)").unwrap();
        assert_eq!(one, vec![Img { alt: "A cat".into(), src: "attachments/My cat.png".into(), embed: false }]);
        let two = image_line("  ![](a.png \"Title\")  ![[Photos/b.jpg|300]]").unwrap();
        assert_eq!(two[0].src, "a.png");
        assert_eq!(two[1], Img { alt: "b".into(), src: "Photos/b.jpg".into(), embed: true });
        assert_eq!(image_line("![x](<with space.png>)").unwrap()[0].src, "with space.png");
        assert_eq!(image_line("![x](https://example.com/a%20b.png)").unwrap()[0].src, "https://example.com/a%20b.png");
        assert!(image_line("text ![x](a.png)").is_none());
        assert!(image_line("![x](a.png) and text").is_none());
        assert!(image_line("![[Note]]").is_none(), "an embed of a note is not an image");
        assert_eq!(percent_decode("%E2%9C%93 100%"), "✓ 100%");
        assert_eq!(percent_decode("%é"), "%é");
    }

    #[test]
    fn image_blocks_and_paths() {
        let b = blocks("Text\n![a](a.png)\nmore");
        assert!(matches!(&b[..], [Block::Para { .. }, Block::Image { .. }, Block::Para { .. }]), "{b:?}");
        assert_eq!(relative("Drafts/Old", "attachments/a.png"), "../../attachments/a.png");
        assert_eq!(relative("", "attachments/a.png"), "attachments/a.png");
        assert_eq!(resolve("Drafts", "../attachments/a.png").as_deref(), Some("attachments/a.png"));
        assert_eq!(resolve("", "../a.png"), None);
        assert_eq!(link_path("My cat (1).png"), "My%20cat%20%281%29.png");
        assert!(is_image("x/Y.JPG") && !is_image("x.md"));
    }

    #[test]
    fn line_breaks_stay() {
        let b = blocks("one\ntwo  \nthree\\\nfour\\\n\n- a\n  more a\nlazy a\n- b\n\n> q1\n> q2");
        match &b[..] {
            [Block::Para { text: p, .. }, Block::List { items, .. }, Block::Quote { text: q, .. }] => {
                assert_eq!(p, "one\ntwo\nthree\nfour\\");
                assert_eq!(items.len(), 2);
                assert_eq!(items[0].text, "a\nmore a\nlazy a");
                assert_eq!((items[0].line, items[1].line), (5, 8));
                assert_eq!(items[1].text, "b");
                assert_eq!(q, "q1\nq2");
            }
            other => panic!("{other:?}"),
        }
        // A heading, a quote or a new item ends a list item.
        let b = blocks("- a\n# H\n- b\n> q");
        assert!(matches!(&b[..], [Block::List { .. }, Block::Heading { .. }, Block::List { .. }, Block::Quote { .. }]), "{b:?}");
    }
}

#[cfg(test)]
mod table_tests {
    use super::*;

    fn table(t: &str) -> (Vec<Align>, Vec<String>, Vec<Vec<String>>) {
        match blocks(t).into_iter().find(|b| matches!(b, Block::Table { .. })) {
            Some(Block::Table { align, head, rows, .. }) => (align, head, rows),
            _ => panic!("no table in {t:?}: {:?}", blocks(t)),
        }
    }

    #[test]
    fn tables_parse() {
        let (align, head, rows) = table("| Name | Qty | Note |\n| :--- | ---: | :-: |\n| **Tea** | 2 | a \\| b |\n| Cake |");
        assert_eq!(align, [Align::Left, Align::Right, Align::Center]);
        assert_eq!(head, ["Name", "Qty", "Note"]);
        // `\|` is a pipe in the text, and a short row gets empty cells.
        assert_eq!(rows, [vec!["**Tea**", "2", "a | b"], vec!["Cake", "", ""]]);
        // The pipes at the ends are optional, and a row with more cells loses the extra ones.
        let (_, head, rows) = table("a | b\n--- | ---\n1 | 2 | 3");
        assert_eq!((head, rows), (vec!["a".to_string(), "b".into()], vec![vec!["1".to_string(), "2".into()]]));
        // One column needs the pipes.
        assert_eq!(table("| One |\n| --- |\n| 1 |").2, [vec!["1"]]);
        // A table without rows is a header.
        assert!(table("| a |\n|---|").2.is_empty());
    }

    #[test]
    fn tables_end_and_interrupt() {
        // A blank line or a new block ends the table. A paragraph above it stays a paragraph.
        let b = blocks("Intro\n| a | b |\n|---|---|\n| 1 | 2 |\n\nAfter\n| x |\n|---|\n- item");
        assert!(
            matches!(&b[..], [Block::Para { .. }, Block::Table { line: 1, .. }, Block::Para { line: 5, .. }, Block::Table { line: 6, .. }, Block::List { .. }]),
            "{b:?}"
        );
        // The delimiter row needs as many cells as the header.
        assert!(matches!(&blocks("| a | b |\n| --- |")[..], [Block::Para { .. }]));
        // Without a pipe a line of dashes is a rule.
        assert!(matches!(&blocks("a\n---")[..], [Block::Para { .. }, Block::Rule]));
        // A table in code stays code.
        assert!(matches!(&blocks("```\n| a |\n|---|\n```")[..], [Block::Pre { .. }]));
        assert!(matches!(&blocks("```Mermaid\nflowchart TD\n```")[..], [Block::Mermaid { text, .. }] if text == "flowchart TD"));
        assert!(matches!(&blocks("```mermaidx\na\n```")[..], [Block::Pre { .. }]));
        // A list item ends where a table starts.
        let b = blocks("- item\n| a |\n| - |");
        assert!(matches!(&b[..], [Block::List { .. }, Block::Table { .. }]), "{b:?}");
    }

    #[test]
    fn table_lines_match_blocks() {
        use TableLine::*;
        let t = "Text\n| a | b |\n| - | - |\n| 1 | 2 |\n\n```\n| x |\n|---|\n```\n| c |\n|:-:|";
        assert_eq!(table_lines(t), [None, Some(Head), Some(Delim), Some(Row), None, None, None, None, None, Some(Head), Some(Delim)]);
        assert_eq!(table_cells("| a | `b` |  |"), [2..3, 6..9, 13..13]);
        assert_eq!(table_pipes("| a \\| b |"), [0, 9]);
        assert_eq!(table_delim("|:--|--:|:-:|---|"), Some(vec![Align::Left, Align::Right, Align::Center, Align::Left]));
        assert_eq!(table_delim("| -x- |"), None);
        assert_eq!(table_delim("---"), None);
    }
}

#[cfg(test)]
mod math_tests {
    use super::*;

    #[test]
    fn inline_and_block_math_parse() {
        let t = "Formula $x_1 + x_2 = y$ and price $5 to $10 and `$not$`";
        let toks: Vec<(Tok, &str)> = inline_tokens(t).into_iter().map(|(k, r)| (k, &t[r])).collect();
        assert_eq!(toks, vec![(Tok::Math, "$x_1 + x_2 = y$"), (Tok::Code, "`$not$`")]);

        let b = blocks("Intro\n$$\nE = mc^2\n$$\nAfter\n$$a^2 + b^2 = c^2$$");
        match &b[..] {
            [Block::Para { .. }, Block::Math { line: 1, text: m1 }, Block::Para { .. }, Block::Math { line: 5, text: m2 }] => {
                assert_eq!(m1, "E = mc^2");
                assert_eq!(m2, "a^2 + b^2 = c^2");
            }
            other => panic!("{other:?}"),
        }
    }
}

#[cfg(test)]
mod safe_rel_tests {
    use super::*;

    /// Paths from a sync manifest or an MCP call that would leave the notes folder.
    #[test]
    fn paths_stay_inside_the_folder() {
        for ok in ["A.md", "Drafts/Plan.md", "attachments/Pasted image 1.png", "Blåbær/Ünïcode.md"] {
            assert!(safe_rel(ok), "{ok}");
        }
        for bad in ["", "/etc/passwd", "../x.md", "a/../../x.md", "a//b.md", ".mark/format.json", "a/.hidden.md", "a/\0.md", "a/\n.md"] {
            assert!(!safe_rel(bad), "{bad:?}");
        }
        // Windows reads these as a drive, a stream or a separator.
        assert_eq!(safe_rel("C:/Windows/x.md"), !cfg!(windows));
        assert_eq!(safe_rel("a\\..\\..\\x.md"), !cfg!(windows));
        assert_eq!(safe_rel("note.md:stream"), !cfg!(windows));
    }
}
