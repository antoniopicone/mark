//! Lightweight typographic LaTeX-to-Unicode renderer.
//!
//! Converts inline (`$...$`) and display (`$$...$$`) LaTeX math into clean Unicode
//! typography: Greek letters, mathematical operators, arrows, blackboard bold, roots,
//! fractions, accents and common environments. Superscripts and subscripts come out as
//! ranges of the text, which the preview draws smaller and above or below the line.

/// While parsing, a script lies between one of these and `END`.
const SUP: char = '\u{E000}';
const SUB: char = '\u{E001}';
const END: char = '\u{E002}';

/// A rendered expression: lines are separated by `\n`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Math {
    pub text: String,
    pub scripts: Vec<Script>,
}

/// A superscript or subscript. A script inside another has a range of its own, and its
/// size and shift count from the main text, so it comes after the one around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Script {
    pub start: usize,
    pub end: usize,
    /// The size, as a part of the main text's.
    pub scale: f32,
    /// How far above the baseline it sits, in parts of the main text's size. Negative is below.
    pub rise: f32,
}

impl Math {
    /// Each line as an expression of its own.
    pub fn lines(&self) -> Vec<Math> {
        let mut from = 0;
        self.text
            .split('\n')
            .map(|line| {
                let (a, b) = (from, from + line.len());
                from = b + 1;
                let scripts = self
                    .scripts
                    .iter()
                    .filter(|s| s.start < b && s.end > a)
                    .map(|s| Script { start: s.start.max(a) - a, end: s.end.min(b) - a, ..*s })
                    .collect();
                Math { text: line.to_string(), scripts }
            })
            .collect()
    }
}

/// Renders a LaTeX math expression.
pub fn render(src: &str) -> Math {
    // The preview ties a paragraph's last two words with a no-break space.
    let src = src.replace('\u{a0}', " ");
    let mut p = Parser::new(src.trim());
    let out = p.parse_until(None);
    place_scripts(&clean_spaces(&out))
}

/// Turns the script marks into ranges.
fn place_scripts(marked: &str) -> Math {
    let mut m = Math::default();
    // The open scripts: where each is in `m.scripts`.
    let mut open: Vec<usize> = Vec::new();
    for c in marked.chars() {
        match c {
            SUP | SUB => {
                let (scale, rise) = open.last().map_or((1.0, 0.0), |&i| (m.scripts[i].scale, m.scripts[i].rise));
                let rise = rise + scale * if c == SUP { 0.38 } else { -0.18 };
                open.push(m.scripts.len());
                m.scripts.push(Script { start: m.text.len(), end: m.text.len(), scale: (scale * 0.72).max(0.55), rise });
            }
            END => {
                if let Some(i) = open.pop() {
                    m.scripts[i].end = m.text.len();
                }
            }
            _ => m.text.push(c),
        }
    }
    m.scripts.retain(|s| s.end > s.start);
    m
}

fn script(mark: char, body: &str) -> String {
    let body = body.trim();
    if body.is_empty() { String::new() } else { format!("{mark}{body}{END}") }
}

/// The text without its scripts.
fn base_of(s: &str) -> String {
    let mut depth = 0usize;
    s.chars()
        .filter(|&c| match c {
            SUP | SUB => {
                depth += 1;
                false
            }
            END => {
                depth = depth.saturating_sub(1);
                false
            }
            _ => depth == 0,
        })
        .collect()
}

struct Parser<'a> {
    s: &'a str,
    i: usize,
    /// Inside `\mathrm` and the like, where `\_` is an underscore.
    upright: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self { s, i: 0, upright: 0 }
    }

    fn peek(&self) -> Option<char> {
        self.s[self.i..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += c.len_utf8();
        Some(c)
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c == ' ' || c == '\t' {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    /// Reads one raw `{...}` group without interpreting its contents (e.g. for `\text{...}`).
    fn read_raw_group(&mut self) -> Option<String> {
        self.skip_ws();
        if self.peek() != Some('{') {
            return None;
        }
        self.bump();
        let mut depth = 1usize;
        let mut out = String::new();
        while let Some(c) = self.bump() {
            match c {
                '\\' => {
                    if let Some(n) = self.bump() {
                        out.push(n);
                    }
                }
                '{' => {
                    depth += 1;
                    out.push('{');
                }
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(out);
                    }
                    out.push('}');
                }
                _ => out.push(c),
            }
        }
        Some(out)
    }

    /// Reads one LaTeX argument: either `{...}` (parsed) or a single token (command or char).
    fn read_arg(&mut self) -> String {
        self.skip_ws();
        match self.peek() {
            Some('{') => {
                self.bump();
                self.parse_until(Some('}'))
            }
            Some('\\') => self.parse_command(),
            Some(c) => {
                self.bump();
                c.to_string()
            }
            None => String::new(),
        }
    }

    /// Reads an optional `[...]` argument if immediately present.
    fn read_opt_arg(&mut self) -> Option<String> {
        self.skip_ws();
        if self.peek() != Some('[') {
            return None;
        }
        self.bump();
        Some(self.parse_until(Some(']')))
    }

    fn parse_until(&mut self, stop: Option<char>) -> String {
        let mut out = String::new();
        while let Some(c) = self.peek() {
            if stop == Some(c) {
                self.bump();
                break;
            }
            match c {
                '\\' => {
                    let piece = self.parse_command();
                    push_token(&mut out, &piece);
                }
                '{' => {
                    self.bump();
                    let inner = self.parse_until(Some('}'));
                    out.push_str(&inner);
                }
                '}' => {
                    self.bump();
                }
                '^' => {
                    self.bump();
                    let arg = self.read_arg();
                    if arg == "∘" || arg == "°" {
                        out.push('°');
                    } else {
                        out.push_str(&script(SUP, &arg));
                    }
                }
                '_' => {
                    self.bump();
                    let arg = self.read_arg();
                    out.push_str(&script(SUB, &arg));
                }
                '&' => {
                    self.bump();
                    if !out.ends_with(' ') && !out.ends_with('\n') && !out.is_empty() {
                        out.push(' ');
                    }
                    out.push(' ');
                }
                '~' => {
                    self.bump();
                    out.push('\u{00A0}');
                }
                '\n' => {
                    self.bump();
                    if !out.ends_with('\n') && !out.is_empty() {
                        out.push('\n');
                    }
                }
                '-' => {
                    self.bump();
                    out.push('−');
                }
                '\'' => {
                    self.bump();
                    out.push('′');
                }
                _ => {
                    self.bump();
                    out.push(c);
                }
            }
        }
        out
    }

    fn parse_command(&mut self) -> String {
        let before = self.s[..self.i].chars().next_back();
        self.bump(); // consume '\'
        let Some(first) = self.peek() else { return String::new() };
        // Markdown editors and many pages write a subscript as `v\_L`. Between two symbols it
        // means that. Anywhere else, and in upright text, it is an underscore.
        if first == '_' && self.upright == 0 {
            self.bump();
            let joins = before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '}' | ')' | ']'))
                && self.peek().is_some_and(|c| c.is_alphanumeric() || matches!(c, '{' | '\\'));
            if !joins {
                return "_".into();
            }
            let arg = self.read_arg();
            return script(SUB, &arg);
        }
        if !first.is_ascii_alphabetic() {
            self.bump();
            return match first {
                '\\' => {
                    // Optional spacing hint like `\\[4pt]`
                    let _ = self.read_opt_arg();
                    "\n".into()
                }
                ',' | ':' | ';' | ' ' => " ".into(),
                '!' => String::new(),
                '|' => "‖".into(),
                '{' | '}' | '%' | '$' | '_' | '&' | '#' => first.to_string(),
                _ => first.to_string(),
            };
        }
        let start = self.i;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphabetic() {
                self.i += 1;
            } else {
                break;
            }
        }
        let cmd = &self.s[start..self.i];
        // Consume optional `*` on commands like `\operatorname*`.
        if matches!(cmd, "operatorname" | "hspace" | "vspace") && self.peek() == Some('*') {
            self.bump();
        }
        match cmd {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let num = self.read_arg();
                let den = self.read_arg();
                format_frac(&num, &den)
            }
            "binom" | "dbinom" | "tbinom" => {
                let n = self.read_arg();
                let k = self.read_arg();
                format!("C({n}, {k})")
            }
            "sqrt" => {
                let idx = self.read_opt_arg();
                let body = self.read_arg();
                let rad = match idx.as_deref().map(str::trim) {
                    None | Some("") | Some("2") => "√".to_string(),
                    Some("3") => "∛".to_string(),
                    Some("4") => "∜".to_string(),
                    Some(n) => format!("{}√", script(SUP, n)),
                };
                if is_atomic(&body) {
                    format!("{rad}{body}")
                } else {
                    format!("{rad}({body})")
                }
            }
            "text" | "textrm" | "textup" | "textnormal" | "mbox" => self.read_raw_group().unwrap_or_default(),
            "mathrm" | "mathbf" | "textbf" | "mathit" | "textit" | "mathsf" | "mathtt" | "operatorname" | "texttt" | "textsf" | "emph" => {
                self.upright += 1;
                let arg = self.read_arg();
                self.upright -= 1;
                arg
            }
            "mathcal" | "mathscr" | "mathfrak" | "boldsymbol" | "bm" | "pmb" | "mathnormal" | "boxed" | "fbox" | "smash" | "mathop" | "mathrel" | "mathbin" | "mathord"
            | "underbrace" | "overbrace" | "substack" => self.read_arg(),
            "overset" | "stackrel" => {
                let top = self.read_arg();
                let base = self.read_arg();
                format!("{base}{}", script(SUP, &top))
            }
            "underset" => {
                let under = self.read_arg();
                let base = self.read_arg();
                format!("{base}{}", script(SUB, &under))
            }
            "xrightarrow" | "xleftarrow" => {
                let under = self.read_opt_arg().unwrap_or_default();
                let over = self.read_arg();
                let arrow = if cmd == "xrightarrow" { "⟶" } else { "⟵" };
                format!(" {arrow}{}{} ", script(SUB, &under), script(SUP, &over))
            }
            "pmod" => format!(" (mod {})", self.read_arg()),
            "bmod" | "mod" => " mod ".into(),
            "cancel" | "bcancel" | "xcancel" => combine_accent(&self.read_arg(), '\u{0338}'),
            "overleftarrow" => combine_accent(&self.read_arg(), '\u{20D6}'),
            "check" => combine_accent(&self.read_arg(), '\u{030C}'),
            "breve" => combine_accent(&self.read_arg(), '\u{0306}'),
            "acute" => combine_accent(&self.read_arg(), '\u{0301}'),
            "grave" => combine_accent(&self.read_arg(), '\u{0300}'),
            "mathring" => combine_accent(&self.read_arg(), '\u{030A}'),
            "ang" => format!("{}°", self.read_raw_group().unwrap_or_default()),
            "num" => self.read_raw_group().unwrap_or_default(),
            "si" | "unit" => units(&self.read_group_source().unwrap_or_default()),
            "SI" | "qty" => {
                let value = self.read_arg();
                format!("{value}\u{a0}{}", units(&self.read_group_source().unwrap_or_default()))
            }
            "mathbb" | "mathds" | "mathbbm" => {
                let inner = self.read_arg();
                to_blackboard(&inner)
            }
            "hat" | "widehat" => combine_accent(&self.read_arg(), '\u{0302}'),
            "bar" | "overline" => combine_accent(&self.read_arg(), '\u{0304}'),
            "vec" | "overrightarrow" => combine_accent(&self.read_arg(), '\u{20D7}'),
            "tilde" | "widetilde" => combine_accent(&self.read_arg(), '\u{0303}'),
            "dot" => combine_accent(&self.read_arg(), '\u{0307}'),
            "ddot" => combine_accent(&self.read_arg(), '\u{0308}'),
            "underline" => combine_accent(&self.read_arg(), '\u{0332}'),
            "left" | "right" | "middle" => {
                self.skip_ws();
                if self.peek() == Some('.') {
                    self.bump();
                    return String::new();
                }
                String::new()
            }
            "big" | "Big" | "bigg" | "Bigg" | "bigl" | "bigr" | "Bigl" | "Bigr" | "biggl" | "biggr" | "Biggl" | "Biggr" | "displaystyle" | "textstyle" | "scriptstyle" | "limits" | "nolimits" | "bigm" | "Bigm" | "biggm" | "Biggm" | "scriptscriptstyle" | "nonumber" | "notag" | "hline" | "protect" => {
                String::new()
            }
            "newline" | "cr" => "\n".into(),
            "thinspace" | "medspace" | "thickspace" | "enspace" => " ".into(),
            // Em spaces, which the cleanup of repeated spaces leaves alone.
            "quad" => "\u{2003}".into(),
            "qquad" => "\u{2003}\u{2003}".into(),
            "hspace" | "vspace" | "phantom" | "hphantom" | "vphantom" | "tag" | "label" => {
                let _ = self.read_raw_group();
                String::new()
            }
            "color" | "textcolor" => {
                let _ = self.read_raw_group();
                if cmd == "textcolor" { self.read_arg() } else { String::new() }
            }
            "begin" => {
                let env = self.read_raw_group().unwrap_or_default();
                self.parse_env(env.trim())
            }
            "end" => {
                let _ = self.read_raw_group();
                String::new()
            }
            "not" => {
                let next = self.read_arg();
                match next.as_str() {
                    "=" => "≠".into(),
                    "∈" => "∉".into(),
                    "⊂" => "⊄".into(),
                    "⊆" => "⊈".into(),
                    "≡" => "≢".into(),
                    "≈" => "≉".into(),
                    "∣" => "∤".into(),
                    _ => format!("¬{next}"),
                }
            }
            _ => {
                if let Some(sym) = symbol(cmd) {
                    sym.to_string()
                } else if is_math_func(cmd) {
                    cmd.to_string()
                } else {
                    format!("\\{cmd}")
                }
            }
        }
    }

    /// The source of one `{...}` group, commands and all.
    fn read_group_source(&mut self) -> Option<String> {
        self.skip_ws();
        if self.peek() != Some('{') {
            return None;
        }
        self.bump();
        let start = self.i;
        let mut depth = 1usize;
        while let Some(c) = self.bump() {
            match c {
                '\\' => {
                    self.bump();
                }
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(self.s[start..self.i - 1].to_string());
                    }
                }
                _ => {}
            }
        }
        Some(self.s[start..].to_string())
    }

    fn parse_env(&mut self, env: &str) -> String {
        // The column layout of an array, or the column count of `alignedat`.
        if matches!(env, "array" | "subarray" | "alignedat" | "alignat" | "alignat*") {
            let _ = self.read_group_source();
        }
        let end_tag = format!("\\end{{{env}}}");
        let start = self.i;
        let body = if let Some(rel) = self.s[start..].find(&end_tag) {
            let inner = &self.s[start..start + rel];
            self.i = start + rel + end_tag.len();
            let mut sub = Parser::new(inner.trim());
            sub.upright = self.upright;
            sub.parse_until(None)
        } else {
            self.parse_until(None)
        };
        let (l, r) = match env {
            "pmatrix" => ("(", ")"),
            "bmatrix" => ("[", "]"),
            "Bmatrix" => ("{", "}"),
            "vmatrix" => ("|", "|"),
            "Vmatrix" => ("‖", "‖"),
            "cases" => ("{ ", ""),
            _ => ("", ""),
        };
        if l.is_empty() && r.is_empty() {
            return body;
        }
        let lines: Vec<&str> = body.lines().map(str::trim).filter(|s| !s.is_empty()).collect();
        if lines.len() <= 1 {
            format!("{l}{}{r}", lines.first().copied().unwrap_or(""))
        } else {
            lines.iter().map(|ln| format!("{l}{ln}{r}")).collect::<Vec<_>>().join("\n")
        }
    }
}

/// Inserts a space between an alphanumeric identifier and a math function name when needed
/// (e.g. `\sin x` -> `sin x`).
fn push_token(out: &mut String, piece: &str) {
    if piece.is_empty() {
        return;
    }
    let last_alnum = out.chars().last().is_some_and(|c| c.is_alphanumeric());
    let first_alnum = piece.chars().next().is_some_and(|c| c.is_alphanumeric());
    if last_alnum && first_alnum && piece.chars().count() > 1 {
        out.push(' ');
    }
    out.push_str(piece);
}

fn is_atomic(s: &str) -> bool {
    let base = base_of(s);
    let t = base.trim();
    let count = t.chars().count();
    count == 1
        || (count > 0
            && t.chars().all(|c| {
                c.is_alphanumeric()
                    || matches!(c, '√' | '∛' | '∜' | '\u{0300}'..='\u{036F}' | '\u{20D7}')
            }))
}

fn format_frac(num: &str, den: &str) -> String {
    let n = num.trim();
    let d = den.trim();
    let n_simple = is_atomic(n);
    let d_simple = is_atomic(d);
    if n_simple && d_simple {
        format!("{n}/{d}")
    } else {
        let nf = if n_simple { n.to_string() } else { format!("({n})") };
        let df = if d_simple { d.to_string() } else { format!("({d})") };
        format!("{nf} / {df}")
    }
}

fn combine_accent(s: &str, comb: char) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    let mut depth = 0usize;
    for c in s.trim().chars() {
        out.push(c);
        match c {
            SUP | SUB => depth += 1,
            END => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(comb),
            _ => {}
        }
    }
    out
}

/// A `siunitx` unit, such as `\\kilo\\ohm` or `m/s^2`.
fn units(src: &str) -> String {
    let mut p = Parser::new(src.trim());
    let mut out = String::new();
    // `\per` divides by the unit after it.
    while let Some(c) = p.peek() {
        if c != '\\' {
            p.bump();
            match c {
                '^' => out.push_str(&script(SUP, &p.read_arg())),
                '.' | '~' => out.push('·'),
                '{' | '}' => {}
                _ => out.push(c),
            }
            continue;
        }
        p.bump();
        let start = p.i;
        while p.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            p.bump();
        }
        let name = &p.s[start..p.i];
        let unit = match name {
            "tera" => "T", "giga" => "G", "mega" => "M", "kilo" => "k", "centi" => "c", "milli" => "m", "micro" => "µ", "nano" => "n", "pico" => "p",
            "volt" => "V", "ampere" => "A", "ohm" => "Ω", "second" => "s", "meter" | "metre" => "m", "gram" => "g", "hertz" => "Hz", "farad" => "F",
            "henry" => "H", "watt" => "W", "joule" => "J", "newton" => "N", "pascal" => "Pa", "kelvin" => "K", "coulomb" => "C", "siemens" => "S",
            "tesla" => "T", "weber" => "Wb", "mole" => "mol", "radian" => "rad", "decibel" => "dB", "percent" => "%", "degree" => "°",
            "degreeCelsius" => "°C", "minute" => "min", "hour" => "h", "per" => "/", "squared" => "", "cubed" => "",
            _ => name,
        };
        match name {
            "squared" => out.push_str(&script(SUP, "2")),
            "cubed" => out.push_str(&script(SUP, "3")),
            _ => out.push_str(unit),
        }
    }
    out
}

fn to_blackboard(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'C' => 'ℂ',
            'H' => 'ℍ',
            'N' => 'ℕ',
            'P' => 'ℙ',
            'Q' => 'ℚ',
            'R' => 'ℝ',
            'Z' => 'ℤ',
            'A'..='Z' => char::from_u32(0x1D538 + (c as u32 - 'A' as u32)).unwrap_or(c),
            'a'..='z' => char::from_u32(0x1D552 + (c as u32 - 'a' as u32)).unwrap_or(c),
            '0'..='9' => char::from_u32(0x1D7D8 + (c as u32 - '0' as u32)).unwrap_or(c),
            _ => c,
        })
        .collect()
}

fn is_math_func(cmd: &str) -> bool {
    matches!(
        cmd,
        "sin" | "cos" | "tan" | "cot" | "sec" | "csc"
            | "arcsin" | "arccos" | "arctan"
            | "sinh" | "cosh" | "tanh" | "coth"
            | "log" | "ln" | "lg" | "exp"
            | "lim" | "limsup" | "liminf"
            | "sup" | "inf" | "max" | "min" | "argmax" | "argmin"
            | "arg" | "det" | "dim" | "gcd" | "lcm" | "ker" | "hom" | "deg" | "Pr"
    )
}

fn symbol(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        // Greek lowercase
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" => "ϵ",
        "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" => "θ",
        "vartheta" => "ϑ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "pi" => "π",
        "varpi" => "ϖ",
        "rho" => "ρ",
        "varrho" => "ϱ",
        "sigma" => "σ",
        "varsigma" => "ς",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" => "ϕ",
        "varphi" => "φ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        // Greek uppercase
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Theta" => "Θ",
        "Lambda" => "Λ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Upsilon" => "Υ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Omega" => "Ω",
        // Calculus & big operators
        "sum" => "∑",
        "prod" => "∏",
        "coprod" => "∐",
        "int" => "∫",
        "iint" => "∬",
        "iiint" => "∭",
        "oint" => "∮",
        "partial" => "∂",
        "nabla" => "∇",
        "infty" => "∞",
        "prime" => "′",
        // Binary operators
        "pm" => "±",
        "mp" => "∓",
        "times" => "×",
        "cdot" => "·",
        "div" => "÷",
        "ast" => "∗",
        "star" => "⋆",
        "circ" => "∘",
        "bullet" => "•",
        "oplus" => "⊕",
        "ominus" => "⊖",
        "otimes" => "⊗",
        "oslash" => "⊘",
        "odot" => "⊙",
        "dagger" => "†",
        "ddagger" => "‡",
        "setminus" => "∖",
        // Relations
        "le" | "leq" | "leqslant" => "≤",
        "ge" | "geq" | "geqslant" => "≥",
        "ne" | "neq" => "≠",
        "approx" => "≈",
        "equiv" => "≡",
        "sim" => "∼",
        "simeq" => "≃",
        "cong" => "≅",
        "propto" => "∝",
        "ll" => "≪",
        "gg" => "≫",
        "prec" => "≺",
        "succ" => "≻",
        "preceq" => "⪯",
        "succeq" => "⪰",
        "perp" => "⊥",
        "parallel" => "∥",
        "mid" => "∣",
        "nmid" => "∤",
        "asymp" => "≍",
        "doteq" => "≐",
        // Sets & logic
        "in" => "∈",
        "notin" => "∉",
        "ni" => "∋",
        "subset" => "⊂",
        "supset" => "⊃",
        "subseteq" => "⊆",
        "supseteq" => "⊇",
        "nsubseteq" => "⊈",
        "nsupseteq" => "⊉",
        "cup" | "bigcup" => "∪",
        "cap" | "bigcap" => "∩",
        "emptyset" | "varnothing" => "∅",
        "forall" => "∀",
        "exists" => "∃",
        "nexists" => "∄",
        "neg" | "lnot" => "¬",
        "land" | "wedge" => "∧",
        "lor" | "vee" => "∨",
        "top" => "⊤",
        "bot" => "⊥",
        "vdash" => "⊢",
        "dashv" => "⊣",
        "models" => "⊨",
        "therefore" => "∴",
        "because" => "∵",
        // Arrows
        "to" | "rightarrow" => "→",
        "gets" | "leftarrow" => "←",
        "leftrightarrow" => "↔",
        "Rightarrow" => "⇒",
        "Leftarrow" => "⇐",
        "Leftrightarrow" => "⇔",
        "implies" => "⟹",
        "impliedby" => "⟸",
        "iff" => "⟺",
        "longrightarrow" => "⟶",
        "longleftarrow" => "⟵",
        "longleftrightarrow" => "⟷",
        "mapsto" => "↦",
        "longmapsto" => "⟼",
        "uparrow" => "↑",
        "downarrow" => "↓",
        "updownarrow" => "↕",
        "Uparrow" => "⇑",
        "Downarrow" => "⇓",
        "nearrow" => "↗",
        "searrow" => "↘",
        "swarrow" => "↙",
        "nwarrow" => "↖",
        "hookrightarrow" => "↪",
        "hookleftarrow" => "↩",
        // Delimiters & dots
        "langle" => "⟨",
        "rangle" => "⟩",
        "lfloor" => "⌊",
        "rfloor" => "⌋",
        "lceil" => "⌈",
        "rceil" => "⌉",
        "lvert" | "rvert" => "|",
        "lVert" | "rVert" | "Vert" => "‖",
        "dots" | "ldots" => "…",
        "cdots" => "⋯",
        "vdots" => "⋮",
        "ddots" => "⋱",
        // More operators, relations and arrows
        "approxeq" => "≊",
        "triangleq" => "≜",
        "coloneqq" | "coloneq" => "≔",
        "eqqcolon" => "≕",
        "lesssim" => "≲",
        "gtrsim" => "≳",
        "lll" => "⋘",
        "ggg" => "⋙",
        "subsetneq" => "⊊",
        "supsetneq" => "⊋",
        "sqcup" => "⊔",
        "sqcap" => "⊓",
        "bigsqcup" => "⨆",
        "sqsubseteq" => "⊑",
        "sqsupseteq" => "⊒",
        "uplus" => "⊎",
        "bigoplus" => "⨁",
        "bigotimes" => "⨂",
        "bigodot" => "⨀",
        "bigvee" => "⋁",
        "bigwedge" => "⋀",
        "oiint" => "∯",
        "wr" => "≀",
        "amalg" => "⨿",
        "bowtie" => "⋈",
        "triangleleft" => "◁",
        "triangleright" => "▷",
        "smile" => "⌣",
        "frown" => "⌢",
        "multimap" => "⊸",
        "leadsto" | "rightsquigarrow" => "⇝",
        "rightleftharpoons" => "⇌",
        "rightharpoonup" => "⇀",
        "leftharpoonup" => "↼",
        "twoheadrightarrow" => "↠",
        "rightrightarrows" => "⇉",
        "Longrightarrow" => "⟹",
        "Longleftarrow" => "⟸",
        "Longleftrightarrow" => "⟺",
        "complement" => "∁",
        "imath" => "ı",
        "jmath" => "ȷ",
        "surd" => "√",
        "colon" => ":",
        "lbrace" => "{",
        "rbrace" => "}",
        "lbrack" => "[",
        "rbrack" => "]",
        "backslash" => "\\",
        "vert" => "|",
        "ohm" => "Ω",
        "micro" => "µ",
        // Misc math symbols
        "hbar" => "ℏ",
        "ell" => "ℓ",
        "Re" => "ℜ",
        "Im" => "ℑ",
        "wp" => "℘",
        "aleph" => "ℵ",
        "angle" => "∠",
        "measuredangle" => "∡",
        "triangle" => "△",
        "degree" => "°",
        "checkmark" => "✓",
        "square" | "Box" => "□",
        "blacksquare" => "■",
        "diamond" => "◇",
        "clubsuit" => "♣",
        "diamondsuit" => "♢",
        "heartsuit" => "♡",
        "spadesuit" => "♠",
        "flat" => "♭",
        "natural" => "♮",
        "sharp" => "♯",
        _ => return None,
    })
}

/// Collapses runs of spaces on each line while preserving intentional newlines.
fn clean_spaces(s: &str) -> String {
    let mut lines = Vec::new();
    for line in s.split('\n') {
        let mut out = String::with_capacity(line.len());
        let mut prev_space = false;
        for c in line.trim().chars() {
            if c == ' ' {
                if !prev_space {
                    out.push(' ');
                }
                prev_space = true;
            } else {
                out.push(c);
                prev_space = false;
            }
        }
        lines.push(out);
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rendered text with each script written out as `^{…}` or `_{…}`.
    fn shown(src: &str) -> String {
        let m = render(src);
        let mut out = String::new();
        for i in 0..=m.text.len() {
            for s in m.scripts.iter().rev().filter(|s| s.end == i) {
                let _ = s;
                out.push('}');
            }
            for s in m.scripts.iter().filter(|s| s.start == i) {
                out.push_str(if s.rise > 0.0 { "^{" } else { "_{" });
            }
            if let Some(c) = m.text.get(i..).and_then(|t| t.chars().next()) {
                out.push(c);
            }
        }
        out
    }

    #[test]
    fn renders_greek_operators_and_scripts() {
        assert_eq!(shown("E = mc^2"), "E = mc^{2}");
        assert_eq!(shown(r"\alpha + \beta \le \gamma"), "α + β ≤ γ");
        assert_eq!(shown(r"x_{i+1} = x_i + \Delta t"), "x_{i+1} = x_{i} + Δ t");
        assert_eq!(shown(r"\sum_{i=1}^{n} i = \frac{n(n+1)}{2}"), "∑_{i=1}^{n} i = (n(n+1)) / 2");
        assert_eq!(shown(r"\int_0^\infty e^{-x^2} dx = \frac{\sqrt{\pi}}{2}"), "∫_{0}^{∞} e^{−x^{2}} dx = √π/2");
        assert_eq!(shown(r"x \in \mathbb{R} \implies x^2 \ge 0"), "x ∈ ℝ ⟹ x^{2} ≥ 0");
        assert_eq!(shown(r"\sqrt[3]{27} = 3"), "∛27 = 3");
        assert_eq!(shown(r"90^\circ"), "90°");
        assert_eq!(shown(r"\vec{v} + \hat{x}"), "v\u{20D7} + x\u{0302}");
        assert_eq!(shown(r"\begin{pmatrix} 1 & 0 \\ 0 & 1 \end{pmatrix}"), "(1 0)\n(0 1)");
    }

    /// Any letter can be a script, with or without the backslash Markdown puts before `_`.
    #[test]
    fn subscripts_take_any_letter() {
        assert_eq!(shown(r"dx/dt = v\_L / L"), "dx/dt = v_{L} / L");
        assert_eq!(shown("v_L"), "v_{L}");
        assert_eq!(shown(r"V_{CC} - R_{eq} i\_{out}"), "V_{CC} − R_{eq} i_{out}");
        assert_eq!(shown(r"\omega\_0 + x^q"), "ω_{0} + x^{q}");
        assert_eq!(shown(r"\frac{di_L}{dt}"), "di_{L}/dt");
        assert_eq!(shown(r"\hat{x_k}"), "x\u{0302}_{k}");
        // Not between two symbols, or in upright text, it stays an underscore.
        assert_eq!(shown(r"\_ + a \_ b"), "_ + a _ b");
        assert_eq!(shown(r"\text{max\_val} + \mathrm{a\_b} + \mathtt{c\_d}"), "max_val + a_b + c_d");
    }

    #[test]
    fn common_commands_render() {
        assert_eq!(shown(r"\boxed{E} + \underbrace{a+b}_{n}"), "E + a+b_{n}");
        assert_eq!(shown(r"a \overset{!}{=} b \xrightarrow{f} c"), "a =^{!} b ⟶^{f} c");
        assert_eq!(shown(r"a \equiv b \pmod{n}"), "a ≡ b (mod n)");
        assert_eq!(shown(r"\begin{array}{cc} 1 & 2 \end{array}"), "1 2");
        assert_eq!(shown(r"\ang{30}, \SI{3}{\kilo\ohm}, \unit{\meter\per\second\squared}"), "30°, 3\u{a0}kΩ, m/s^{2}");
        assert_eq!(shown(r"x \coloneqq y \lesssim z \triangleq w"), "x ≔ y ≲ z ≜ w");
        assert_eq!(shown(r"a\quad b"), "a\u{2003} b");
        // A no-break space, as the preview puts between a paragraph's last words.
        assert_eq!(shown("\\frac\u{a0}{a}{b}"), "a/b");
    }

    #[test]
    fn nested_scripts_shrink_and_lines_keep_theirs() {
        let m = render(r"e^{x_i} \\ a_2");
        let lines = m.lines();
        assert_eq!(lines.len(), 2);
        let (outer, inner) = (lines[0].scripts[0], lines[0].scripts[1]);
        assert!(inner.scale < outer.scale && inner.rise < outer.rise && inner.rise > 0.0);
        assert_eq!(&lines[1].text[lines[1].scripts[0].start..lines[1].scripts[0].end], "2");
    }
}
