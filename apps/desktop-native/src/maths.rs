// Formulas in replies, as text you can read and copy: `\frac{a}{b}` → a/b,
// `x^{2}` → x², `\sum_{i=1}^{n}` → ∑ᵢ₌₁ⁿ. Models write them as LaTeX.

use std::borrow::Cow;

/// Groups inside groups; past this the rest stays as it was written.
const DEEPEST: usize = 24;

/// Replies also write formulas as `\( … \)` and `\[ … \]`, which Markdown would
/// take for brackets. Code stays as it is.
pub fn dollars(markdown: &str) -> Cow<'_, str> {
    if !markdown.contains("\\(") && !markdown.contains("\\[") { return markdown.into() }
    let (mut out, mut rest, mut fresh) = (String::with_capacity(markdown.len() + 16), markdown, true);
    while let Some(first) = rest.chars().next() {
        let line = rest.trim_start_matches([' ', '>']);
        let skip = if fresh && (line.starts_with("```") || line.starts_with("~~~")) {
            // To the line that closes it.
            let fence: String = line.chars().take_while(|c| *c == line.chars().next().unwrap_or('`')).collect();
            let start = rest.find('\n').map_or(rest.len(), |at| at + 1);
            let mut end = start;
            for body in rest[start..].split_inclusive('\n') {
                end += body.len();
                if body.trim_start_matches([' ', '>']).starts_with(&fence) { break }
            }
            end
        } else if first == '`' {
            let ticks = rest.len() - rest.trim_start_matches('`').len();
            let mut at = ticks;
            // The same number of ticks closes it; without them these are ticks.
            loop {
                let Some(next) = rest[at..].find('`').map(|next| at + next) else { break ticks };
                let run = rest[next..].len() - rest[next..].trim_start_matches('`').len();
                at = next + run;
                if run == ticks { break at }
            }
        } else if let Some((close, wide)) = [("\\(", ("\\)", false)), ("\\[", ("\\]", true))].into_iter().find(|(open, _)| rest.starts_with(open)).map(|(_, found)| found) {
            match rest[2..].find(close).map(|end| (&rest[2..2 + end], end + 4)).filter(|(inside, _)| wide || !inside.contains("\n\n")) {
                Some((inside, end)) => {
                    let mark = if wide { "$$" } else { "$" };
                    // The braces say that it is a formula for sure. An empty line would end it.
                    let inside = inside.trim().replace('$', "");
                    out.push_str(&format!("{mark}{{}}{}{mark}", inside.lines().filter(|line| !line.trim().is_empty()).collect::<Vec<_>>().join("\n")));
                    rest = &rest[end..];
                    fresh = false;
                    continue;
                }
                None => 2,
            }
        } else if first == '\\' { 1 + rest[1..].chars().next().map_or(0, char::len_utf8) } else { first.len_utf8() };
        out.push_str(&rest[..skip]);
        fresh = rest[..skip].ends_with('\n');
        rest = &rest[skip..];
    }
    out.into()
}

/// Whether what sits between two dollar signs is a formula, and not two prices.
pub fn is_formula(text: &str) -> bool {
    let text = text.trim();
    let plain = text.chars().all(|c| c.is_alphanumeric());
    !text.is_empty() && !text.ends_with(['+', '-', '/', '(', '=']) && (text.contains(['\\', '^', '=', '{', '<', '>', '+']) || (text.contains('_') && !text.contains(' ')) || (plain && text.chars().count() <= 3))
}

/// A formula as text. With `lines`, rows of a matrix or a derivation each get one.
pub fn plain(source: &str, lines: bool) -> String {
    let mut reader = Reader { left: source, deep: 0, lines };
    let mut out = String::new();
    while !reader.left.is_empty() {
        out.push_str(&reader.run(false, false));
    }
    let rows: Vec<String> = out.replace('\t', " ").split('\n').map(tidy).filter(|row| !row.is_empty()).collect();
    rows.join(if lines { "\n" } else { "; " })
}

fn tidy(row: &str) -> String {
    let mut out = String::with_capacity(row.len());
    for c in row.chars() {
        let after = out.chars().last();
        if c == ' ' && after.is_none_or(|after| " ([".contains(after)) { continue }
        if ")],;".contains(c) && after == Some(' ') { out.pop(); }
        // A space that may not go: between the columns of a matrix.
        out.push(c);
    }
    out.replace('\u{2003}', "  ").trim().to_string()
}

struct Reader<'a> { left: &'a str, deep: usize, lines: bool }

impl<'a> Reader<'a> {
    fn next(&mut self) -> Option<char> {
        let c = self.left.chars().next()?;
        self.left = &self.left[c.len_utf8()..];
        Some(c)
    }

    fn eat(&mut self, what: &str) -> bool {
        let Some(rest) = self.left.strip_prefix(what) else { return false };
        self.left = rest;
        true
    }

    /// Up to the brace that closes a group, or to the end. `tight` in an index
    /// or a power, where nothing stands apart.
    fn run(&mut self, group: bool, tight: bool) -> String {
        let mut out = String::new();
        while let Some(c) = self.next() {
            match c {
                '}' => if group { break },
                '{' => { let inside = self.group(tight); out.push_str(&inside) }
                '\\' => self.command(&mut out, tight),
                '^' | '_' => { let of = self.arg(true); script(&mut out, c, &of) }
                '&' => out.push(if self.lines { ' ' } else { '\t' }),
                '~' | '\n' | '\t' => if !tight { out.push(' ') },
                ' ' => if !tight { out.push(' ') },
                '\'' => out.push('′'),
                '*' => out.push('∗'),
                '=' | '<' | '>' => between(&mut out, &c.to_string(), tight),
                '+' => sign(&mut out, "+", tight),
                '-' => sign(&mut out, "−", tight),
                _ => out.push(c),
            }
        }
        out
    }

    /// Its opening brace is read.
    fn group(&mut self, tight: bool) -> String {
        if self.deep >= DEEPEST { return std::mem::take(&mut self.left).into() }
        self.deep += 1;
        let out = self.run(true, tight);
        self.deep -= 1;
        out
    }

    /// A group, a command or one character.
    fn arg(&mut self, tight: bool) -> String {
        self.left = self.left.trim_start();
        match self.next() {
            Some('{') => self.group(tight),
            Some('\\') if self.deep < DEEPEST => {
                self.deep += 1;
                let mut out = String::new();
                self.command(&mut out, true);
                self.deep -= 1;
                out.trim().into()
            }
            Some('-') => "−".into(),
            Some('\'') => "′".into(),
            Some('*') => "∗".into(),
            Some(c) => c.into(),
            None => String::new(),
        }
    }

    /// A group exactly as it is written.
    fn words(&mut self) -> String {
        self.left = self.left.trim_start();
        if !self.eat("{") { return self.next().map(String::from).unwrap_or_default() }
        let mut deep = 1;
        let end = self.left.char_indices().find(|(_, c)| { match c { '{' => deep += 1, '}' => deep -= 1, _ => {} } deep == 0 }).map_or(self.left.len(), |(at, _)| at);
        let words = self.left[..end].replace(['$', '{', '}'], "").replace("\\ ", " ").replace("\\_", "_").replace("\\%", "%").replace("\\&", "&");
        self.left = self.left.get(end + 1..).unwrap_or_default();
        words
    }

    /// `[…]` right after a command.
    fn option(&mut self) -> Option<&'a str> {
        let inside = self.left.strip_prefix('[')?;
        let end = inside.find(']')?;
        self.left = &inside[end + 1..];
        Some(&inside[..end])
    }

    fn command(&mut self, out: &mut String, tight: bool) {
        let end = self.left.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(self.left.len());
        let (name, rest) = self.left.split_at(end);
        if name.is_empty() {
            match self.next() {
                Some('\\') => { self.option(); out.push(if tight { ' ' } else { '\n' }) }
                Some(' ' | ',' | ';' | ':' | '>') => if !tight { out.push(' ') },
                Some('!') | None => {}
                Some('|') => out.push('‖'),
                Some(c) => out.push(c),
            }
            return;
        }
        self.left = rest.strip_prefix('*').unwrap_or(rest);
        let spaced = self.left.starts_with(' ');
        if let Some(letter) = letter(name) {
            // LaTeX needs that space, you don't.
            if !tight { self.left = self.left.trim_start_matches(' '); }
            return out.push_str(letter);
        }
        if let Some(symbol) = relation(name) { return between(out, symbol, tight) }
        match name {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let (top, bottom) = (self.arg(tight), self.arg(tight));
                out.push_str(&format!("{}/{}", held(&top, false), held(&bottom, true)));
            }
            "sqrt" => {
                let root = match self.option() { None | Some("2") => "√".into(), Some("3") => "∛".into(), Some("4") => "∜".into(), Some(root) => { let mut index = String::new(); script(&mut index, '^', &plain(root, false)); format!("{index}√") } };
                let of = self.arg(tight);
                out.push_str(&format!("{root}{}", held(&of, true)));
            }
            "binom" | "dbinom" | "tbinom" => { let (n, k) = (self.arg(tight), self.arg(tight)); out.push_str(&format!("C({}, {})", n.trim(), k.trim())) }
            "text" | "textrm" | "textbf" | "textit" | "texttt" | "textsf" | "mbox" | "operatorname" | "mathrm" => out.push_str(&self.words()),
            "mathbf" | "mathit" | "mathsf" | "mathtt" | "mathcal" | "mathfrak" | "mathscr" | "boldsymbol" | "bm" | "pmb" | "boxed" | "underbrace" | "overbrace" | "underline" | "mathop" | "mathrel" | "mathbin" | "smash" | "cancel" | "substack" => out.push_str(&self.arg(tight)),
            "mathbb" => out.extend(self.arg(tight).chars().map(|c| match c { 'R' => 'ℝ', 'N' => 'ℕ', 'Z' => 'ℤ', 'Q' => 'ℚ', 'C' => 'ℂ', 'P' => 'ℙ', 'E' => '𝔼', 'H' => 'ℍ', 'F' => '𝔽', '1' => '𝟙', c => c })),
            "hat" | "widehat" | "bar" | "overline" | "vec" | "overrightarrow" | "dot" | "ddot" | "tilde" | "widetilde" => {
                let mark = match name { "hat" | "widehat" => '\u{302}', "bar" | "overline" => '\u{304}', "dot" => '\u{307}', "ddot" => '\u{308}', "tilde" | "widetilde" => '\u{303}', _ => '\u{20d7}' };
                let of = self.arg(tight);
                for (at, c) in of.trim().chars().enumerate() {
                    out.push(c);
                    if at == 0 || name == "overline" { out.push(mark) }
                }
            }
            "overset" | "stackrel" | "underset" => { let (over, of) = (self.arg(true), self.arg(tight)); out.push_str(&of); script(out, if name == "underset" { '_' } else { '^' }, &over) }
            "xrightarrow" | "xleftarrow" => {
                self.option();
                between(out, if name == "xrightarrow" { "→" } else { "←" }, true);
                let over = self.arg(true);
                script(out, '^', &over);
                if !tight { out.push(' ') }
            }
            "not" => {
                let what = self.arg(true);
                between(out, &match what.as_str() { "=" => "≠".into(), "∈" => "∉".into(), "⊂" => "⊄".into(), "⊆" => "⊈".into(), "≡" => "≢".into(), "∃" => "∄".into(), "∣" | "|" => "∤".into(), other => format!("{other}\u{338}") }, tight);
            }
            "pmod" => { let of = self.arg(tight); out.push_str(&format!(" (mod {of})")) }
            "bmod" | "mod" => out.push_str(" mod "),
            "tag" => { let of = self.words(); out.push_str(&format!(" ({of})")) }
            "quad" | "qquad" => if !tight { out.push('\u{2003}') },
            "color" | "label" | "phantom" | "hspace" | "vspace" | "hphantom" | "vphantom" => drop(self.words()),
            "textcolor" => { self.words(); out.push_str(&self.arg(tight)) }
            // How big a bracket is doesn't matter here; "." is one you don't see.
            "left" | "right" | "middle" | "big" | "Big" | "bigg" | "Bigg" | "bigl" | "bigr" | "Bigl" | "Bigr" | "biggl" | "biggr" | "Biggl" | "Biggr" => { self.left = self.left.trim_start(); self.eat("."); }
            "limits" | "nolimits" | "displaystyle" | "textstyle" | "scriptstyle" | "nonumber" | "notag" | "hline" | "centering" => {}
            "begin" => { let name = self.words(); out.push_str(&self.table(name.trim_end_matches('*'))) }
            "end" => drop(self.words()),
            "sin" | "cos" | "tan" | "cot" | "sec" | "csc" | "arcsin" | "arccos" | "arctan" | "sinh" | "cosh" | "tanh" | "log" | "ln" | "lg" | "exp" | "lim" | "limsup" | "liminf" | "max" | "min" | "sup" | "inf" | "arg" | "argmax" | "argmin" | "det" | "dim" | "ker" | "gcd" | "deg" | "Pr" | "hom" => {
                if out.chars().last().is_some_and(char::is_alphanumeric) { out.push(' ') }
                out.push_str(name);
                if !spaced && self.left.starts_with(|c: char| c.is_alphanumeric() || c == '\\') { out.push(' ') }
            }
            _ => { out.push('\\'); out.push_str(name) }
        }
    }

    /// Everything up to its `\end`. A matrix gets its brackets on each row.
    fn table(&mut self, name: &str) -> String {
        let close = format!("\\end{{{name}");
        let end = self.left.find(&close).unwrap_or(self.left.len());
        let mut inside = &self.left[..end];
        let after = &self.left[end..];
        self.left = after.find('}').map_or("", |at| &after[at + 1..]);
        if name == "array" && inside.starts_with('{') { inside = inside.find('}').map_or("", |at| &inside[at + 1..]); }
        if self.deep >= DEEPEST { return inside.into() }
        let brackets = match name { "pmatrix" => Some(("(", ")")), "bmatrix" | "matrix" | "array" | "smallmatrix" => Some(("[", "]")), "Bmatrix" => Some(("{", "}")), "vmatrix" => Some(("|", "|")), "Vmatrix" => Some(("‖", "‖")), "cases" => Some(("{ ", "")), _ => None };
        let mut reader = Reader { left: inside, deep: self.deep + 1, lines: brackets.is_none() };
        let mut out = String::new();
        while !reader.left.is_empty() { out.push_str(&reader.run(false, false)); }
        let Some((open, shut)) = brackets else { return format!("\n{}\n", out.trim_matches('\n')) };
        let rows: Vec<String> = out.split('\n').map(|row| row.split('\t').map(tidy).collect::<Vec<_>>().join("\u{2003}")).filter(|row| !row.trim().is_empty()).collect();
        if rows.len() < 2 || !self.lines { return format!("{open}{}{shut}", rows.join("; ")) }
        format!("\n{}", rows.iter().map(|row| format!("{open}{row}{shut}")).collect::<Vec<_>>().join("\n"))
    }
}

/// With air around it, unless it is in an index.
fn between(out: &mut String, symbol: &str, tight: bool) {
    if tight { return out.push_str(symbol) }
    if !out.is_empty() && !out.ends_with(char::is_whitespace) { out.push(' ') }
    out.push_str(symbol);
    out.push(' ');
}

/// Plus and minus: between two things, or right before one.
fn sign(out: &mut String, symbol: &str, tight: bool) {
    let before = out.trim_end_matches([' ', '\u{2003}']).chars().last();
    if before.is_none_or(|c| "([{|=<>≤≥≠≈≡∈→⇒∼+−±×·/,;:^\n\t".contains(c)) { out.push_str(symbol) } else { between(out, symbol, tight) }
}

/// Brackets around what would read as something else in a fraction or a root.
fn held(text: &str, below: bool) -> Cow<'_, str> {
    let text = text.trim();
    let mut letters = text.chars().filter(|c| c.is_alphanumeric() && !is_script(*c));
    let whole = text.starts_with('(') && text.ends_with(')') && !text[1..text.len() - 1].contains(['(', ')']);
    let number = text.chars().all(|c| c.is_ascii_digit() || c == '.');
    let joined = text.contains([' ', '/', '+', '−', '=', ',']);
    if whole || number || (!joined && (!below || letters.nth(1).is_none())) { text.into() } else { format!("({text})").into() }
}

const ABOVE: &str = "0⁰1¹2²3³4⁴5⁵6⁶7⁷8⁸9⁹+⁺−⁻=⁼(⁽)⁾aᵃbᵇcᶜdᵈeᵉfᶠgᵍhʰiⁱjʲkᵏlˡmᵐnⁿoᵒpᵖrʳsˢtᵗuᵘvᵛwʷxˣyʸzᶻAᴬBᴮDᴰEᴱGᴳHᴴIᴵJᴶKᴷLᴸMᴹNᴺOᴼPᴾRᴿTᵀUᵁVⱽWᵂβᵝγᵞδᵟθᶿφᵠχᵡ′′″″∘°∗*††,,";
const BELOW: &str = "0₀1₁2₂3₃4₄5₅6₆7₇8₈9₉+₊−₋=₌(₍)₎aₐeₑhₕiᵢjⱼkₖlₗmₘnₙoₒpₚrᵣsₛtₜuᵤvᵥxₓβᵦγᵧρᵨφᵩχᵪ,,";

fn is_script(c: char) -> bool { "⁰¹²³⁴⁵⁶⁷⁸⁹₀₁₂₃₄₅₆₇₈₉ᵃᵇᶜᵈᵉᶠᵍʰⁱʲᵏˡᵐⁿᵒᵖʳˢᵗᵘᵛʷˣʸᶻᴬᴮᴰᴱᴳᴴᴵᴶᴷᴸᴹᴺᴼᴾᴿᵀᵁⱽᵂᵝᵞᵟᶿᵠᵡₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓᵦᵧᵨᵩᵪ".contains(c) }

/// A power or an index: small where every sign of it has a small form.
fn script(out: &mut String, which: char, of: &str) {
    let of = of.trim();
    let table: Vec<char> = if which == '^' { ABOVE } else { BELOW }.chars().collect();
    let small: Option<String> = of.chars().map(|c| table.chunks(2).find(|pair| pair[0] == c).map(|pair| pair[1])).collect();
    // `f(x) ^2` belongs to what is before it.
    out.truncate(out.trim_end_matches(' ').len());
    match small {
        Some(small) => out.push_str(&small),
        None if of.chars().count() == 1 || of.chars().all(char::is_alphanumeric) => { out.push(which); out.push_str(of) }
        None => out.push_str(&format!("{which}({of})")),
    }
}

/// Signs that stand on their own, without air around them.
fn letter(name: &str) -> Option<&'static str> {
    Some(match name {
        "alpha" => "α", "beta" => "β", "gamma" => "γ", "delta" => "δ", "epsilon" | "varepsilon" => "ε", "zeta" => "ζ", "eta" => "η", "theta" => "θ", "vartheta" => "ϑ", "iota" => "ι", "kappa" => "κ",
        "lambda" => "λ", "mu" => "μ", "nu" => "ν", "xi" => "ξ", "pi" => "π", "varpi" => "ϖ", "rho" | "varrho" => "ρ", "sigma" => "σ", "varsigma" => "ς", "tau" => "τ", "upsilon" => "υ", "phi" | "varphi" => "φ", "chi" => "χ", "psi" => "ψ", "omega" => "ω",
        "Gamma" => "Γ", "Delta" => "Δ", "Theta" => "Θ", "Lambda" => "Λ", "Xi" => "Ξ", "Pi" => "Π", "Sigma" => "Σ", "Upsilon" => "Υ", "Phi" => "Φ", "Psi" => "Ψ", "Omega" => "Ω",
        "sum" => "∑", "prod" => "∏", "coprod" => "∐", "int" => "∫", "iint" => "∬", "iiint" => "∭", "oint" => "∮", "bigcup" => "⋃", "bigcap" => "⋂", "bigoplus" => "⨁", "bigotimes" => "⨂", "bigvee" => "⋁", "bigwedge" => "⋀",
        "infty" => "∞", "partial" => "∂", "nabla" => "∇", "forall" => "∀", "exists" => "∃", "nexists" => "∄", "emptyset" | "varnothing" => "∅", "neg" | "lnot" => "¬", "hbar" => "ℏ", "ell" => "ℓ", "Re" => "ℜ", "Im" => "ℑ", "aleph" => "ℵ", "angle" => "∠", "degree" => "°", "circ" => "∘", "prime" => "′", "dagger" => "†", "top" => "⊤", "bot" => "⊥",
        "ldots" | "dots" | "dotsc" => "…", "cdots" | "dotsb" => "⋯", "vdots" => "⋮", "ddots" => "⋱", "langle" => "⟨", "rangle" => "⟩", "lfloor" => "⌊", "rfloor" => "⌋", "lceil" => "⌈", "rceil" => "⌉", "vert" | "lvert" | "rvert" => "|", "Vert" | "lVert" | "rVert" => "‖", "lbrace" => "{", "rbrace" => "}", "checkmark" => "✓", "square" | "Box" => "□", "blacksquare" | "qed" => "■", "triangle" => "△", "star" => "⋆", "backslash" => "\\", "colon" => ":",
        _ => return None,
    })
}

/// Signs between two things.
fn relation(name: &str) -> Option<&'static str> {
    Some(match name {
        "times" => "×", "cdot" => "·", "div" => "÷", "pm" => "±", "mp" => "∓", "ast" => "∗", "bullet" => "•", "oplus" => "⊕", "ominus" => "⊖", "otimes" => "⊗", "odot" => "⊙", "cup" => "∪", "cap" => "∩", "setminus" => "∖", "wedge" | "land" => "∧", "vee" | "lor" => "∨",
        "leq" | "le" | "leqslant" => "≤", "geq" | "ge" | "geqslant" => "≥", "neq" | "ne" => "≠", "approx" => "≈", "equiv" => "≡", "sim" => "∼", "simeq" => "≃", "cong" => "≅", "propto" => "∝", "ll" => "≪", "gg" => "≫", "lt" => "<", "gt" => ">", "coloneqq" => "≔", "triangleq" => "≜",
        "in" => "∈", "notin" => "∉", "ni" => "∋", "subset" => "⊂", "supset" => "⊃", "subseteq" => "⊆", "supseteq" => "⊇", "subsetneq" => "⊊", "mid" => "∣", "nmid" => "∤", "parallel" => "∥", "perp" => "⊥", "models" => "⊨", "vdash" => "⊢",
        "to" | "rightarrow" | "longrightarrow" => "→", "leftarrow" | "gets" | "longleftarrow" => "←", "leftrightarrow" => "↔", "Rightarrow" | "implies" | "Longrightarrow" => "⇒", "Leftarrow" | "impliedby" => "⇐", "Leftrightarrow" | "iff" | "Longleftrightarrow" => "⇔", "mapsto" => "↦", "hookrightarrow" => "↪", "uparrow" => "↑", "downarrow" => "↓", "rightleftharpoons" => "⇌", "therefore" => "∴", "because" => "∵",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_read_like_formulas() {
        for (from, to) in [
            (r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}", "x = (−b ± √(b² − 4ac))/(2a)"),
            (r"E=mc^2", "E = mc²"),
            (r"\sum_{i=1}^{n} i = \frac{n(n+1)}{2}", "∑ᵢ₌₁ⁿ i = (n(n + 1))/2"),
            (r"\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}", "∫₀^∞ e^(−x²) dx = √π/2"),
            (r"\lim_{x \to 0} \frac{\sin x}{x} = 1", "lim_(x→0) (sin x)/x = 1"),
            (r"A = \{ x \in \mathbb{R} \mid x \geq 0 \}", "A = { x ∈ ℝ ∣ x ≥ 0 }"),
            (r"\text{speed} = v_{\text{max}} \cdot t", "speed = vₘₐₓ · t"),
            (r"\left( \frac{1}{2} \right)^{10}", "(1/2)¹⁰"),
            (r"\vec{v} \not= \hat{x}, 2\pi r, \alpha_1", "v\u{20d7} ≠ x\u{302}, 2πr, α₁"),
            (r"O(n \log n) \Rightarrow f'(x) \le 5\%", "O(n log n) ⇒ f′(x) ≤ 5%"),
            (r"a \equiv b \pmod{n}", "a ≡ b (mod n)"),
            (r"\sqrt[3]{8} = 2, \binom{n}{k}", "∛8 = 2, C(n, k)"),
            (r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}", "(1  2; 3  4)"),
            (r"\unknown{x} \frac{1", r"\unknownx 1/"),
        ] {
            assert_eq!(plain(from, false), to, "{from}");
        }
    }

    #[test]
    fn rows_get_a_line_each() {
        assert_eq!(plain(r"A = \begin{bmatrix} 1 & 0 \\ 0 & -1 \end{bmatrix}", true), "A =\n[1  0]\n[0  −1]");
        assert_eq!(plain(r"\begin{pmatrix} 1 \\ 2 \end{pmatrix}, \quad x > 0", true), "(1)\n(2),    x > 0");
        assert_eq!(plain(r"\begin{aligned} a &= b + c \\ &= d \end{aligned}", true), "a = b + c\n= d");
        assert_eq!(plain(r"f(x) = \begin{cases} x & \text{if } x > 0 \\ 0 & \text{otherwise} \end{cases}", true), "f(x) =\n{ x  if x > 0\n{ 0  otherwise");
    }

    #[test]
    fn prices_and_code_are_not_formulas() {
        assert!(["5-", "HOME/", "10 and more", "", "PATH"].iter().all(|text| !is_formula(text)));
        assert!(["x", "n", "x^2", "a_1", r"\pi", "2n", "a = b"].iter().all(|text| is_formula(text)));
        let said = "Use `\\(x\\)` or \\(x^2\\)\n```\n\\[ y \\]\n```\n\\[\n\na\n\nb\\]";
        assert_eq!(dollars(said), "Use `\\(x\\)` or ${}x^2$\n```\n\\[ y \\]\n```\n$${}a\nb$$");
        assert_eq!(dollars("a \\\\(b\\) \\(open"), "a \\\\(b\\) \\(open");
    }

    #[test]
    fn nothing_written_halfway_or_wrong_breaks_it() {
        let whole = r"\begin{cases} \frac{\sqrt[3]{x_{i}}}{\left.\vec{ä}\right|} & \text{if é} \\[2pt] {{a}^{b}}' \end{cases} \not\in \overset{?}{=} \xrightarrow[a]{b}";
        for at in (0..=whole.len()).filter(|at| whole.is_char_boundary(*at)) {
            for lines in [true, false] { let _ = (plain(&whole[..at], lines), plain(&whole[at..], lines), dollars(&whole[..at])); }
        }
        let _ = plain(&"{".repeat(5_000), true);
        let _ = plain(&r"\frac".repeat(5_000), true);
        let _ = plain(&"^".repeat(5_000), true);
        let _ = plain(&r"\begin{pmatrix}".repeat(500), true);
    }
}
