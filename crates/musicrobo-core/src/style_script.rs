use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyleDiagnostic {
    pub line: usize,
    pub message: String,
    pub severity: DiagnosticSeverity,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StyleValue {
    Number(f32),
    Bool(bool),
    Color([f32; 4]),
    Ident(String),
}

impl StyleValue {
    pub fn as_f32(&self) -> Option<f32> {
        match *self {
            Self::Number(v) => Some(v),
            Self::Bool(b) => Some(if b { 1.0 } else { 0.0 }),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Number(v) => *v != 0.0,
            Self::Color(c) => c[3] > 0.0,
            Self::Ident(s) => !s.is_empty() && s != "none" && s != "false",
        }
    }

    pub fn as_color(&self) -> Option<[f32; 4]> {
        match self {
            Self::Color(c) => Some(*c),
            Self::Ident(s) => parse_named_color(s),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Ident(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EvalContext {
    pub seed_a: u64,
    pub seed_b: u64,
    pub connector: bool,
    pub emphasis: bool,
    pub normal: bool,
    pub active: bool,
    pub past: bool,
    pub upcoming: bool,
    pub first: bool,
    pub last: bool,
    pub word_idx: usize,
    pub word_count: usize,
    pub char_idx: usize,
    pub char_count: usize,
    pub line_idx: usize,
    pub bar_idx: usize,
    pub bar_count: usize,
    pub freq: f32,
    pub rms: f32,
    pub bass: f32,
    pub mid: f32,
    pub high: f32,
    pub beat: f32,
    pub time: f32,
    pub album_primary: [f32; 4],
    pub album_secondary: [f32; 4],
    pub wallpaper_primary: [f32; 4],
}

impl Default for EvalContext {
    fn default() -> Self {
        Self {
            seed_a: 0,
            seed_b: 0,
            connector: false,
            emphasis: false,
            normal: true,
            active: true,
            past: false,
            upcoming: false,
            first: false,
            last: false,
            word_idx: 0,
            word_count: 1,
            char_idx: 0,
            char_count: 1,
            line_idx: 0,
            bar_idx: 0,
            bar_count: 64,
            freq: 0.0,
            rms: 0.0,
            bass: 0.0,
            mid: 0.0,
            high: 0.0,
            beat: 0.0,
            time: 0.0,
            album_primary: [0.24, 0.84, 0.96, 1.0],
            album_secondary: [0.78, 0.98, 0.92, 1.0],
            wallpaper_primary: [22.0 / 255.0, 66.0 / 255.0, 208.0 / 255.0, 1.0],
        }
    }
}

impl EvalContext {
    fn lookup(&self, name: &str) -> Option<StyleValue> {
        match name {
            "connector" => Some(StyleValue::Bool(self.connector)),
            "emphasis" => Some(StyleValue::Bool(self.emphasis)),
            "normal" => Some(StyleValue::Bool(self.normal)),
            "active" => Some(StyleValue::Bool(self.active)),
            "past" => Some(StyleValue::Bool(self.past)),
            "upcoming" => Some(StyleValue::Bool(self.upcoming)),
            "first" => Some(StyleValue::Bool(self.first)),
            "last" => Some(StyleValue::Bool(self.last)),
            "word_idx" => Some(StyleValue::Number(self.word_idx as f32)),
            "word_count" => Some(StyleValue::Number(self.word_count as f32)),
            "word_t" => Some(StyleValue::Number(
                self.word_idx as f32 / self.word_count.max(1) as f32,
            )),
            "char_idx" => Some(StyleValue::Number(self.char_idx as f32)),
            "char_count" => Some(StyleValue::Number(self.char_count as f32)),
            "char_t" => Some(StyleValue::Number(
                self.char_idx as f32 / self.char_count.max(1) as f32,
            )),
            "line_idx" => Some(StyleValue::Number(self.line_idx as f32)),
            "bar_idx" => Some(StyleValue::Number(self.bar_idx as f32)),
            "bar_count" => Some(StyleValue::Number(self.bar_count as f32)),
            "bar_t" => Some(StyleValue::Number(
                self.bar_idx as f32 / self.bar_count.max(1) as f32,
            )),
            "freq" => Some(StyleValue::Number(self.freq)),
            "rms" => Some(StyleValue::Number(self.rms)),
            "bass" => Some(StyleValue::Number(self.bass)),
            "mid" => Some(StyleValue::Number(self.mid)),
            "high" => Some(StyleValue::Number(self.high)),
            "beat" => Some(StyleValue::Number(self.beat)),
            "time" => Some(StyleValue::Number(self.time)),
            "album_primary" => Some(StyleValue::Color(self.album_primary)),
            "album_secondary" => Some(StyleValue::Color(self.album_secondary)),
            "wallpaper_primary" => Some(StyleValue::Color(self.wallpaper_primary)),
            "true" => Some(StyleValue::Bool(true)),
            "false" => Some(StyleValue::Bool(false)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct EvaluatedStyle {
    pub values: HashMap<String, StyleValue>,
}

impl EvaluatedStyle {
    pub fn get_f32(&self, key: &str) -> Option<f32> {
        self.values.get(key).and_then(StyleValue::as_f32)
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.values.get(key).map(StyleValue::as_bool)
    }

    pub fn get_color(&self, key: &str) -> Option<[f32; 4]> {
        self.values.get(key).and_then(StyleValue::as_color)
    }

    pub fn get_ident(&self, key: &str) -> Option<&str> {
        self.values.get(key).and_then(StyleValue::as_str)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug, Clone)]
enum Expr {
    Literal(StyleValue),
    VarOrIdent(String),
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

#[derive(Debug, Clone)]
struct StyleBranch {
    value: Expr,
    condition: Option<Expr>,
}

#[derive(Debug, Clone)]
struct StyleRule {
    property: String,
    branches: Vec<StyleBranch>,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedStyleScript {
    rules: Vec<StyleRule>,
    pub diagnostics: Vec<StyleDiagnostic>,
}

impl ParsedStyleScript {
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}

const KNOWN_PROPERTIES: &[&str] = &[
    // Lyrics rendering & typography
    "type",
    "color",
    "outline_color",
    "outline_width",
    "transparency",
    "opacity",
    "glow",
    "glow_color",
    "shadow",
    "shadow_blur",
    "shadow_color",
    "shadow_offset_x",
    "shadow_offset_y",
    "blur",
    "rotation",
    "skew",
    "mirrored",
    "scale_x",
    "scale_y",
    "stretch_x",
    "stretch_y",
    "offset_x",
    "offset_y",
    "position",
    "start",
    "size",
    "font_family",
    "weight",
    "italic",
    "letter_spacing",
    "text_case",
    "text_decoration",
    "direction",
    "background_color",
    "background_transparency",
    "border",
    "border_color",
    "border_radius",
    "padding",
    "anim",
    // Visualizer bar properties
    "tip_color",
    "height",
    "scale",
    "width",
    "shape",
];

fn normalize_prop_name(raw: &str) -> String {
    raw.trim().to_ascii_lowercase().replace('-', "_")
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f32),
    Color([f32; 4]),
    Str(String),
    Ident(String),
    Comma,
    LParen,
    RParen,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Bang,
    EqEq,
    BangEq,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
    KwIf,
    KwElse,
    KwAnd,
    KwOr,
    KwNot,
}

pub fn parse_named_color(name: &str) -> Option<[f32; 4]> {
    let hex_rgb = |r: u8, g: u8, b: u8| -> [f32; 4] {
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
    };
    match name.trim().to_ascii_lowercase().as_str() {
        "white" => Some(hex_rgb(255, 255, 255)),
        "black" => Some(hex_rgb(0, 0, 0)),
        "transparent" => Some([0.0, 0.0, 0.0, 0.0]),
        "red" => Some(hex_rgb(255, 0, 0)),
        "green" => Some(hex_rgb(0, 128, 0)),
        "lime" => Some(hex_rgb(0, 255, 0)),
        "blue" => Some(hex_rgb(0, 0, 255)),
        "yellow" => Some(hex_rgb(255, 255, 0)),
        "cyan" | "aqua" => Some(hex_rgb(0, 255, 255)),
        "magenta" | "fuchsia" => Some(hex_rgb(255, 0, 255)),
        "orange" => Some(hex_rgb(255, 165, 0)),
        "purple" => Some(hex_rgb(128, 0, 128)),
        "violet" => Some(hex_rgb(238, 130, 238)),
        "pink" => Some(hex_rgb(255, 192, 203)),
        "hotpink" => Some(hex_rgb(255, 105, 180)),
        "gold" => Some(hex_rgb(255, 215, 0)),
        "amber" => Some(hex_rgb(255, 191, 0)),
        "coral" => Some(hex_rgb(255, 127, 80)),
        "crimson" => Some(hex_rgb(220, 20, 60)),
        "teal" => Some(hex_rgb(0, 128, 128)),
        "indigo" => Some(hex_rgb(75, 0, 130)),
        "navy" => Some(hex_rgb(0, 0, 128)),
        "sky" | "skyblue" => Some(hex_rgb(135, 206, 235)),
        "mint" => Some(hex_rgb(152, 255, 152)),
        "lavender" => Some(hex_rgb(230, 230, 250)),
        "silver" => Some(hex_rgb(192, 192, 192)),
        "gray" | "grey" => Some(hex_rgb(128, 128, 128)),
        "darkgray" | "darkgrey" => Some(hex_rgb(169, 169, 169)),
        "lightgray" | "lightgrey" => Some(hex_rgb(211, 211, 211)),
        _ => None,
    }
}

fn parse_hex_color(hex: &str) -> Result<[f32; 4], String> {
    let digits = hex.strip_prefix('#').unwrap_or(hex);
    let parse_byte = |s: &str| {
        u8::from_str_radix(s, 16)
            .map(|v| v as f32 / 255.0)
            .map_err(|_| format!("Invalid hex color '#{digits}'"))
    };
    match digits.len() {
        3 => {
            let r = u8::from_str_radix(&digits[0..1], 16)
                .map_err(|_| format!("Invalid hex color '#{digits}'"))?;
            let g = u8::from_str_radix(&digits[1..2], 16)
                .map_err(|_| format!("Invalid hex color '#{digits}'"))?;
            let b = u8::from_str_radix(&digits[2..3], 16)
                .map_err(|_| format!("Invalid hex color '#{digits}'"))?;
            Ok([
                (r * 17) as f32 / 255.0,
                (g * 17) as f32 / 255.0,
                (b * 17) as f32 / 255.0,
                1.0,
            ])
        }
        6 => Ok([
            parse_byte(&digits[0..2])?,
            parse_byte(&digits[2..4])?,
            parse_byte(&digits[4..6])?,
            1.0,
        ]),
        8 => Ok([
            parse_byte(&digits[0..2])?,
            parse_byte(&digits[2..4])?,
            parse_byte(&digits[4..6])?,
            parse_byte(&digits[6..8])?,
        ]),
        _ => Err(format!(
            "Hex color '#{digits}' must have 3, 6, or 8 hex digits"
        )),
    }
}

fn tokenize_branch(src: &str) -> Result<Vec<Token>, String> {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut tokens = Vec::new();

    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match ch {
            ',' => {
                tokens.push(Token::Comma);
                i += 1;
            }
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            '+' => {
                tokens.push(Token::Plus);
                i += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            '*' => {
                tokens.push(Token::Star);
                i += 1;
            }
            '/' => {
                tokens.push(Token::Slash);
                i += 1;
            }
            '%' => {
                tokens.push(Token::Percent);
                i += 1;
            }
            '=' if i + 1 < bytes.len() && bytes[i + 1] == b'=' => {
                tokens.push(Token::EqEq);
                i += 2;
            }
            '!' if i + 1 < bytes.len() && bytes[i + 1] == b'=' => {
                tokens.push(Token::BangEq);
                i += 2;
            }
            '!' => {
                tokens.push(Token::Bang);
                i += 1;
            }
            '<' if i + 1 < bytes.len() && bytes[i + 1] == b'=' => {
                tokens.push(Token::Le);
                i += 2;
            }
            '<' => {
                tokens.push(Token::Lt);
                i += 1;
            }
            '>' if i + 1 < bytes.len() && bytes[i + 1] == b'=' => {
                tokens.push(Token::Ge);
                i += 2;
            }
            '>' => {
                tokens.push(Token::Gt);
                i += 1;
            }
            '&' if i + 1 < bytes.len() && bytes[i + 1] == b'&' => {
                tokens.push(Token::AndAnd);
                i += 2;
            }
            '|' if i + 1 < bytes.len() && bytes[i + 1] == b'|' => {
                tokens.push(Token::OrOr);
                i += 2;
            }
            '#' => {
                let start = i;
                i += 1;
                while i < bytes.len() && (bytes[i] as char).is_ascii_hexdigit() {
                    i += 1;
                }
                tokens.push(Token::Color(parse_hex_color(&src[start..i])?));
            }
            '"' | '\'' => {
                let quote = ch;
                i += 1;
                let start = i;
                while i < bytes.len() && (bytes[i] as char) != quote {
                    i += 1;
                }
                if i >= bytes.len() {
                    return Err("Unterminated string literal".to_string());
                }
                tokens.push(Token::Str(src[start..i].to_string()));
                i += 1;
            }
            c if c.is_ascii_digit() || (c == '.' && i + 1 < bytes.len() && (bytes[i + 1] as char).is_ascii_digit()) => {
                let start = i;
                let mut seen_dot = c == '.';
                i += 1;
                while i < bytes.len() {
                    let nc = bytes[i] as char;
                    if nc.is_ascii_digit() {
                        i += 1;
                    } else if nc == '.' && !seen_dot {
                        seen_dot = true;
                        i += 1;
                    } else {
                        break;
                    }
                }
                let val: f32 = src[start..i]
                    .parse()
                    .map_err(|_| format!("Invalid number '{}'", &src[start..i]))?;
                tokens.push(Token::Number(val));
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let start = i;
                i += 1;
                while i < bytes.len() {
                    let nc = bytes[i] as char;
                    if nc.is_ascii_alphanumeric() || nc == '_' || nc == '-' {
                        i += 1;
                    } else {
                        break;
                    }
                }
                let raw = &src[start..i];
                let lower = raw.to_ascii_lowercase();
                match lower.as_str() {
                    "if" => tokens.push(Token::KwIf),
                    "else" => tokens.push(Token::KwElse),
                    "and" => tokens.push(Token::KwAnd),
                    "or" => tokens.push(Token::KwOr),
                    "not" => tokens.push(Token::KwNot),
                    _ => tokens.push(Token::Ident(raw.to_string())),
                }
            }
            other => {
                return Err(format!("Unexpected character '{other}'"));
            }
        }
    }

    Ok(tokens)
}

struct TokenParser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> TokenParser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&Token> {
        let t = self.tokens.get(self.pos);
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_and()?;
        while matches!(self.peek(), Some(Token::OrOr | Token::KwOr)) {
            self.next();
            let rhs = self.parse_and()?;
            lhs = Expr::Binary(BinaryOp::Or, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_eq()?;
        while matches!(self.peek(), Some(Token::AndAnd | Token::KwAnd)) {
            self.next();
            let rhs = self.parse_eq()?;
            lhs = Expr::Binary(BinaryOp::And, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_eq(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_cmp()?;
        loop {
            let op = match self.peek() {
                Some(Token::EqEq) => BinaryOp::Eq,
                Some(Token::BangEq) => BinaryOp::Ne,
                _ => break,
            };
            self.next();
            let rhs = self.parse_cmp()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_cmp(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_add()?;
        loop {
            let op = match self.peek() {
                Some(Token::Lt) => BinaryOp::Lt,
                Some(Token::Le) => BinaryOp::Le,
                Some(Token::Gt) => BinaryOp::Gt,
                Some(Token::Ge) => BinaryOp::Ge,
                _ => break,
            };
            self.next();
            let rhs = self.parse_add()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_mul()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinaryOp::Add,
                Some(Token::Minus) => BinaryOp::Sub,
                _ => break,
            };
            self.next();
            let rhs = self.parse_mul()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => BinaryOp::Mul,
                Some(Token::Slash) => BinaryOp::Div,
                Some(Token::Percent) => BinaryOp::Mod,
                _ => break,
            };
            self.next();
            let rhs = self.parse_unary()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Some(Token::Minus) => {
                self.next();
                Ok(Expr::Unary(UnaryOp::Neg, Box::new(self.parse_unary()?)))
            }
            Some(Token::Bang | Token::KwNot) => {
                self.next();
                Ok(Expr::Unary(UnaryOp::Not, Box::new(self.parse_unary()?)))
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.next().cloned() {
            Some(Token::Number(n)) => Ok(Expr::Literal(StyleValue::Number(n))),
            Some(Token::Color(c)) => Ok(Expr::Literal(StyleValue::Color(c))),
            Some(Token::Str(s)) => Ok(Expr::Literal(StyleValue::Ident(s))),
            Some(Token::Ident(name)) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.next();
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            args.push(self.parse_expr()?);
                            if matches!(self.peek(), Some(Token::Comma)) {
                                self.next();
                            } else {
                                break;
                            }
                        }
                    }
                    if !matches!(self.next(), Some(Token::RParen)) {
                        return Err(format!("Expected ')' after arguments to '{name}(...)'"));
                    }
                    Ok(Expr::Call(name.to_ascii_lowercase(), args))
                } else {
                    Ok(Expr::VarOrIdent(name))
                }
            }
            Some(Token::LParen) => {
                let inner = self.parse_expr()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return Err("Expected closing ')'".to_string());
                }
                Ok(inner)
            }
            Some(other) => Err(format!("Unexpected token {other:?} in expression")),
            None => Err("Unexpected end of expression".to_string()),
        }
    }
}

fn split_branches_preserving_quotes(rhs: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = rhs.as_bytes();
    let mut start = 0usize;
    let mut quote: Option<u8> = None;

    for (idx, &b) in bytes.iter().enumerate() {
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            continue;
        }
        if b == b';' {
            parts.push(rhs[start..idx].trim());
            start = idx + 1;
        }
    }
    let tail = rhs[start..].trim();
    if !tail.is_empty() || parts.is_empty() {
        parts.push(tail);
    }
    parts
}

fn strip_inline_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut quote: Option<u8> = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

fn parse_value_expr(tokens: &[Token]) -> Result<Expr, String> {
    match tokens {
        [Token::Ident(a), Token::Comma, Token::Ident(b)]
        | [Token::Ident(a), Token::Ident(b)] => {
            return Ok(Expr::Literal(StyleValue::Ident(format!("{a}, {b}"))));
        }
        _ => {}
    }
    let mut parser = TokenParser::new(tokens);
    let value = parser.parse_expr()?;
    if parser.pos != tokens.len() {
        return Err("Unexpected trailing tokens in rule branch".to_string());
    }
    Ok(value)
}

fn split_assignment(line: &str) -> Option<(&str, &str)> {
    let bytes = line.as_bytes();
    let mut quote: Option<u8> = None;
    for (i, &b) in bytes.iter().enumerate() {
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            continue;
        }
        if b == b'(' || b == b';' {
            break;
        }
        if b == b':' {
            return Some((&line[..i], &line[i + 1..]));
        }
        if b == b'=' {
            let prev = i.checked_sub(1).and_then(|k| bytes.get(k)).copied();
            let next = bytes.get(i + 1).copied();
            if matches!(prev, Some(b'!' | b'<' | b'>' | b'=')) || next == Some(b'=') {
                continue;
            }
            return Some((&line[..i], &line[i + 1..]));
        }
    }
    None
}

fn parse_branch(branch_src: &str) -> Result<StyleBranch, String> {
    let tokens = tokenize_branch(branch_src)?;
    if tokens.is_empty() {
        return Err("Empty branch expression".to_string());
    }

    if let Some(if_idx) = tokens.iter().position(|t| matches!(t, Token::KwIf)) {
        if if_idx == 0 {
            return Err("Missing value before 'if'".to_string());
        }
        let value = parse_value_expr(&tokens[..if_idx])?;
        let mut cond_parser = TokenParser::new(&tokens[if_idx + 1..]);
        let condition = cond_parser.parse_expr()?;
        if cond_parser.pos != tokens.len() - (if_idx + 1) {
            return Err("Unexpected extra tokens in 'if' condition".to_string());
        }
        return Ok(StyleBranch {
            value,
            condition: Some(condition),
        });
    }

    // Support both `1.0 else` and `else 1.0`.
    let expr_tokens = if matches!(tokens.first(), Some(Token::KwElse)) {
        &tokens[1..]
    } else if matches!(tokens.last(), Some(Token::KwElse)) {
        &tokens[..tokens.len() - 1]
    } else {
        &tokens[..]
    };

    if expr_tokens.is_empty() {
        return Err("Missing fallback value around 'else'".to_string());
    }

    let value = parse_value_expr(expr_tokens)?;
    Ok(StyleBranch {
        value,
        condition: None,
    })
}

pub fn parse_style_script(src: &str) -> ParsedStyleScript {
    let mut parsed = ParsedStyleScript::default();

    for (line_idx, raw_line) in src.lines().enumerate() {
        let line_no = line_idx + 1;
        let trimmed_start = raw_line.trim_start();
        if trimmed_start.is_empty()
            || trimmed_start.starts_with('#')
            || trimmed_start.starts_with("//")
        {
            continue;
        }
        let line = strip_inline_comment(trimmed_start).trim();
        if line.is_empty() {
            continue;
        }

        let Some((lhs, rhs)) = split_assignment(line) else {
            parsed.diagnostics.push(StyleDiagnostic {
                line: line_no,
                message: "Expected `property = value` assignment".to_string(),
                severity: DiagnosticSeverity::Error,
            });
            continue;
        };

        let prop = normalize_prop_name(lhs);
        if prop.is_empty() || !prop.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            parsed.diagnostics.push(StyleDiagnostic {
                line: line_no,
                message: format!("Invalid property name '{}'", lhs.trim()),
                severity: DiagnosticSeverity::Error,
            });
            continue;
        }

        if !KNOWN_PROPERTIES.contains(&prop.as_str()) {
            parsed.diagnostics.push(StyleDiagnostic {
                line: line_no,
                message: format!("Unknown style property '{}'", lhs.trim()),
                severity: DiagnosticSeverity::Warning,
            });
        }

        let rhs = rhs.trim();
        if rhs.is_empty() {
            parsed.diagnostics.push(StyleDiagnostic {
                line: line_no,
                message: format!("Missing value for property '{prop}'"),
                severity: DiagnosticSeverity::Error,
            });
            continue;
        }

        let mut branches = Vec::new();
        let mut had_error = false;
        for branch_src in split_branches_preserving_quotes(rhs) {
            if branch_src.is_empty() {
                continue;
            }
            match parse_branch(branch_src) {
                Ok(b) => branches.push(b),
                Err(msg) => {
                    had_error = true;
                    parsed.diagnostics.push(StyleDiagnostic {
                        line: line_no,
                        message: msg,
                        severity: DiagnosticSeverity::Error,
                    });
                }
            }
        }

        if !had_error && !branches.is_empty() {
            parsed.rules.push(StyleRule {
                property: prop,
                branches,
            });
        }
    }

    parsed
}

pub fn validate_style_script(src: &str) -> Vec<StyleDiagnostic> {
    parse_style_script(src).diagnostics
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn deterministic_unit_f32(seed_a: u64, seed_b: u64, counter: &mut u64) -> f32 {
    let idx = *counter;
    *counter = counter.wrapping_add(1);
    let mixed = splitmix64(
        seed_a
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ splitmix64(seed_b.wrapping_add(idx.wrapping_mul(0x517c_c1b7_2722_0a95))),
    );
    ((mixed >> 40) as f32) / ((1u32 << 24) as f32)
}

fn eval_expr(expr: &Expr, ctx: &EvalContext, rng_counter: &mut u64) -> StyleValue {
    match expr {
        Expr::Literal(v) => v.clone(),
        Expr::VarOrIdent(raw) => {
            let norm = normalize_prop_name(raw);
            ctx.lookup(&norm)
                .unwrap_or_else(|| StyleValue::Ident(raw.to_string()))
        }
        Expr::Unary(op, inner) => {
            let val = eval_expr(inner, ctx, rng_counter);
            match op {
                UnaryOp::Neg => StyleValue::Number(-val.as_f32().unwrap_or(0.0)),
                UnaryOp::Not => StyleValue::Bool(!val.as_bool()),
            }
        }
        Expr::Binary(op, lhs_expr, rhs_expr) => match op {
            BinaryOp::And => {
                let l = eval_expr(lhs_expr, ctx, rng_counter).as_bool();
                if !l {
                    StyleValue::Bool(false)
                } else {
                    StyleValue::Bool(eval_expr(rhs_expr, ctx, rng_counter).as_bool())
                }
            }
            BinaryOp::Or => {
                let l = eval_expr(lhs_expr, ctx, rng_counter).as_bool();
                if l {
                    StyleValue::Bool(true)
                } else {
                    StyleValue::Bool(eval_expr(rhs_expr, ctx, rng_counter).as_bool())
                }
            }
            _ => {
                let l = eval_expr(lhs_expr, ctx, rng_counter);
                let r = eval_expr(rhs_expr, ctx, rng_counter);
                match op {
                    BinaryOp::Add => {
                        StyleValue::Number(l.as_f32().unwrap_or(0.0) + r.as_f32().unwrap_or(0.0))
                    }
                    BinaryOp::Sub => {
                        StyleValue::Number(l.as_f32().unwrap_or(0.0) - r.as_f32().unwrap_or(0.0))
                    }
                    BinaryOp::Mul => {
                        StyleValue::Number(l.as_f32().unwrap_or(0.0) * r.as_f32().unwrap_or(0.0))
                    }
                    BinaryOp::Div => {
                        let d = r.as_f32().unwrap_or(1.0);
                        let num = l.as_f32().unwrap_or(0.0);
                        StyleValue::Number(if d.abs() < 1e-6 { 0.0 } else { num / d })
                    }
                    BinaryOp::Mod => {
                        let d = r.as_f32().unwrap_or(1.0);
                        let num = l.as_f32().unwrap_or(0.0);
                        StyleValue::Number(if d.abs() < 1e-6 {
                            0.0
                        } else {
                            num.rem_euclid(d.abs())
                        })
                    }
                    BinaryOp::Eq => StyleValue::Bool(values_equal(&l, &r)),
                    BinaryOp::Ne => StyleValue::Bool(!values_equal(&l, &r)),
                    BinaryOp::Lt => {
                        StyleValue::Bool(l.as_f32().unwrap_or(0.0) < r.as_f32().unwrap_or(0.0))
                    }
                    BinaryOp::Le => {
                        StyleValue::Bool(l.as_f32().unwrap_or(0.0) <= r.as_f32().unwrap_or(0.0))
                    }
                    BinaryOp::Gt => {
                        StyleValue::Bool(l.as_f32().unwrap_or(0.0) > r.as_f32().unwrap_or(0.0))
                    }
                    BinaryOp::Ge => {
                        StyleValue::Bool(l.as_f32().unwrap_or(0.0) >= r.as_f32().unwrap_or(0.0))
                    }
                    BinaryOp::And | BinaryOp::Or => unreachable!(),
                }
            }
        },
        Expr::Call(name, args) => {
            let vals: Vec<StyleValue> = args
                .iter()
                .map(|a| eval_expr(a, ctx, rng_counter))
                .collect();
            eval_builtin_call(name, &vals, ctx, rng_counter)
        }
    }
}

fn values_equal(a: &StyleValue, b: &StyleValue) -> bool {
    match (a, b) {
        (StyleValue::Number(x), StyleValue::Number(y)) => (x - y).abs() < 1e-4,
        (StyleValue::Bool(x), StyleValue::Bool(y)) => x == y,
        (StyleValue::Ident(x), StyleValue::Ident(y)) => x.eq_ignore_ascii_case(y),
        _ => {
            if let (Some(ca), Some(cb)) = (a.as_color(), b.as_color()) {
                ca.iter().zip(cb.iter()).all(|(cx, cy)| (cx - cy).abs() < 1e-3)
            } else {
                false
            }
        }
    }
}

fn hsl_to_rgb(h_deg: f32, s_raw: f32, l_raw: f32) -> [f32; 3] {
    let h = h_deg.rem_euclid(360.0);
    let s = if s_raw > 1.0 {
        (s_raw / 100.0).clamp(0.0, 1.0)
    } else {
        s_raw.clamp(0.0, 1.0)
    };
    let l = if l_raw > 1.0 {
        (l_raw / 100.0).clamp(0.0, 1.0)
    } else {
        l_raw.clamp(0.0, 1.0)
    };
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r1, g1, b1) = match h as i32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        (r1 + m).clamp(0.0, 1.0),
        (g1 + m).clamp(0.0, 1.0),
        (b1 + m).clamp(0.0, 1.0),
    ]
}

fn eval_builtin_call(
    name: &str,
    args: &[StyleValue],
    ctx: &EvalContext,
    rng_counter: &mut u64,
) -> StyleValue {
    let arg_f = |idx: usize, default: f32| -> f32 {
        args.get(idx).and_then(StyleValue::as_f32).unwrap_or(default)
    };
    match name {
        "randint" => {
            let a = arg_f(0, 0.0).round() as i64;
            let b = arg_f(1, 255.0).round() as i64;
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            let span = (hi - lo).saturating_add(1).max(1) as u64;
            let u = deterministic_unit_f32(ctx.seed_a, ctx.seed_b, rng_counter);
            let chosen = lo + (((u * span as f32).floor() as u64).min(span - 1)) as i64;
            StyleValue::Number(chosen as f32)
        }
        "randfloat" => {
            let a = arg_f(0, 0.0);
            let b = arg_f(1, 1.0);
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            let u = deterministic_unit_f32(ctx.seed_a, ctx.seed_b, rng_counter);
            StyleValue::Number(lo + (hi - lo) * u)
        }
        "rgb" | "rgba" => {
            let r = arg_f(0, 255.0);
            let g = arg_f(1, 255.0);
            let b = arg_f(2, 255.0);
            let a = arg_f(3, 255.0);
            let any_gt_one = r > 1.0 || g > 1.0 || b > 1.0 || a > 1.0;
            let scale = if any_gt_one { 1.0 / 255.0 } else { 1.0 };
            let alpha = if name == "rgb" {
                1.0
            } else {
                (a * scale).clamp(0.0, 1.0)
            };
            StyleValue::Color([
                (r * scale).clamp(0.0, 1.0),
                (g * scale).clamp(0.0, 1.0),
                (b * scale).clamp(0.0, 1.0),
                alpha,
            ])
        }
        "hsl" | "hsla" => {
            let h = arg_f(0, 0.0);
            let s = arg_f(1, 100.0);
            let l = arg_f(2, 50.0);
            let rgb = hsl_to_rgb(h, s, l);
            let alpha = if name == "hsl" {
                1.0
            } else {
                let a = arg_f(3, 1.0);
                if a > 1.0 {
                    (a / 255.0).clamp(0.0, 1.0)
                } else {
                    a.clamp(0.0, 1.0)
                }
            };
            StyleValue::Color([rgb[0], rgb[1], rgb[2], alpha])
        }
        "rainbow" => {
            let t = arg_f(0, 0.0).rem_euclid(1.0);
            let s = arg_f(1, 95.0);
            let l = arg_f(2, 58.0);
            let rgb = hsl_to_rgb(t * 360.0, s, l);
            StyleValue::Color([rgb[0], rgb[1], rgb[2], 1.0])
        }
        "palette" => {
            let t = arg_f(0, 0.0).rem_euclid(1.0);
            let stops: Vec<[f32; 4]> = args.iter().skip(1).filter_map(StyleValue::as_color).collect();
            if stops.is_empty() {
                StyleValue::Color([1.0, 1.0, 1.0, 1.0])
            } else if stops.len() == 1 {
                StyleValue::Color(stops[0])
            } else {
                let n = stops.len();
                let scaled = t * n as f32;
                let i0 = (scaled.floor() as usize) % n;
                let i1 = (i0 + 1) % n;
                let frac = scaled.fract();
                let a = stops[i0];
                let b = stops[i1];
                StyleValue::Color([
                    a[0] + (b[0] - a[0]) * frac,
                    a[1] + (b[1] - a[1]) * frac,
                    a[2] + (b[2] - a[2]) * frac,
                    a[3] + (b[3] - a[3]) * frac,
                ])
            }
        }
        "reverse" | "invert" => {
            if let Some(c) = args.first().and_then(StyleValue::as_color) {
                StyleValue::Color([
                    (1.0 - c[0]).clamp(0.0, 1.0),
                    (1.0 - c[1]).clamp(0.0, 1.0),
                    (1.0 - c[2]).clamp(0.0, 1.0),
                    c[3],
                ])
            } else {
                StyleValue::Color([1.0, 1.0, 1.0, 1.0])
            }
        }
        "clamp" => {
            let v = arg_f(0, 0.0);
            let lo = arg_f(1, 0.0);
            let hi = arg_f(2, 1.0);
            let (min_v, max_v) = if lo <= hi { (lo, hi) } else { (hi, lo) };
            StyleValue::Number(v.clamp(min_v, max_v))
        }
        "lerp" => {
            if let (Some(ca), Some(cb)) = (
                args.first().and_then(StyleValue::as_color),
                args.get(1).and_then(StyleValue::as_color),
            ) {
                let t = arg_f(2, 0.5).clamp(0.0, 1.0);
                StyleValue::Color([
                    ca[0] + (cb[0] - ca[0]) * t,
                    ca[1] + (cb[1] - ca[1]) * t,
                    ca[2] + (cb[2] - ca[2]) * t,
                    ca[3] + (cb[3] - ca[3]) * t,
                ])
            } else {
                let a = arg_f(0, 0.0);
                let b = arg_f(1, 1.0);
                let t = arg_f(2, 0.5).clamp(0.0, 1.0);
                StyleValue::Number(a + (b - a) * t)
            }
        }
        "min" => StyleValue::Number(arg_f(0, 0.0).min(arg_f(1, 0.0))),
        "max" => StyleValue::Number(arg_f(0, 0.0).max(arg_f(1, 0.0))),
        "sin" => StyleValue::Number(arg_f(0, 0.0).sin()),
        "cos" => StyleValue::Number(arg_f(0, 0.0).cos()),
        "abs" => StyleValue::Number(arg_f(0, 0.0).abs()),
        _ => StyleValue::Number(0.0),
    }
}

pub fn evaluate_script(script: &ParsedStyleScript, ctx: &EvalContext) -> EvaluatedStyle {
    let mut out = EvaluatedStyle::default();
    if script.rules.is_empty() {
        return out;
    }

    let mut rng_counter = 0u64;
    for rule in &script.rules {
        for branch in &rule.branches {
            let matched = match branch.condition {
                Some(ref cond) => eval_expr(cond, ctx, &mut rng_counter).as_bool(),
                None => true,
            };
            if matched {
                let val = eval_expr(&branch.value, ctx, &mut rng_counter);
                out.values.insert(rule.property.clone(), val);
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_user_conditional_example_deterministically() {
        let src = r#"
            type = hollow
            color = rgba(255, 255, 255, 255)
            size = randfloat(0.1, 0.25) if connector; randfloat(1.1, 1.2) if emphasis; randfloat(0.9, 1.1) if normal; 1.0 else
        "#;
        let parsed = parse_style_script(src);
        assert!(parsed.diagnostics.is_empty(), "got diagnostics: {:?}", parsed.diagnostics);

        let conn_ctx = EvalContext {
            seed_a: 3,
            seed_b: 2,
            connector: true,
            normal: false,
            ..Default::default()
        };
        let a = evaluate_script(&parsed, &conn_ctx);
        let b = evaluate_script(&parsed, &conn_ctx);
        assert_eq!(a.get_ident("type"), Some("hollow"));
        assert_eq!(a.get_color("color"), Some([1.0, 1.0, 1.0, 1.0]));
        let sa = a.get_f32("size").unwrap();
        let sb = b.get_f32("size").unwrap();
        assert!((0.1..=0.25).contains(&sa), "connector size out of range: {sa}");
        assert!((sa - sb).abs() < 1e-6, "PRNG must be deterministic per seed");

        let emph_ctx = EvalContext {
            seed_a: 3,
            seed_b: 4,
            emphasis: true,
            normal: false,
            ..Default::default()
        };
        let se = evaluate_script(&parsed, &emph_ctx).get_f32("size").unwrap();
        assert!((1.1..=1.2).contains(&se), "emphasis size out of range: {se}");
    }

    #[test]
    fn evaluates_colors_math_and_boolean_operators() {
        let src = r#"
            color = #61dafb if active and not past; rgb(255, 0, 128) else
            glow = clamp(0.4 + rms * 1.5, 0.2, 2.0)
            background-color = rgba(10, 20, 30, 128)
            font-family = "Montserrat"
            direction = rtl
        "#;
        let parsed = parse_style_script(src);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let ctx = EvalContext {
            active: true,
            past: false,
            rms: 0.6,
            ..Default::default()
        };
        let eval = evaluate_script(&parsed, &ctx);
        let c = eval.get_color("color").unwrap();
        assert!((c[0] - 97.0 / 255.0).abs() < 0.01);
        assert!((c[2] - 251.0 / 255.0).abs() < 0.01);
        assert!((eval.get_f32("glow").unwrap() - 1.3).abs() < 1e-4);
        assert_eq!(eval.get_ident("font_family"), Some("Montserrat"));
        assert_eq!(eval.get_ident("direction"), Some("rtl"));
    }

    #[test]
    fn reports_syntax_and_unknown_property_diagnostics() {
        let src = r#"
            mystery-prop = 42
            broken line without equals
            color = rgb(10, 20, 30
        "#;
        let diags = validate_style_script(src);
        assert_eq!(diags.len(), 3);
        assert_eq!(diags[0].severity, DiagnosticSeverity::Warning);
        assert_eq!(diags[1].severity, DiagnosticSeverity::Error);
        assert_eq!(diags[2].severity, DiagnosticSeverity::Error);
    }

    #[test]
    fn evaluates_rainbow_hsl_palette_named_colors_and_modulo() {
        let src = r#"
            color = rainbow(bar_t)
            tip-color = hsl(120, 100, 50)
            border-color = black
            outline-color = hsla(240, 100, 50, 0.5)
            background-color = palette(0.25, red, blue)
            weight = black
            width = 1.5 if bar_idx % 2 == 0; 0.75 else
            offset-x = word_t
            offset-y = char_t
            scale-x = 0.85
            scale-y = 1.6
        "#;
        let parsed = parse_style_script(src);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);

        let ctx = EvalContext {
            bar_idx: 0,
            bar_count: 64,
            word_idx: 2,
            word_count: 4,
            char_idx: 3,
            char_count: 12,
            ..Default::default()
        };
        let eval = evaluate_script(&parsed, &ctx);

        // rainbow(0.0) == pure red-ish at 95% sat, 58% lightness (R dominant over G/B)
        let r0 = eval.get_color("color").unwrap();
        assert!(r0[0] > 0.9 && r0[1] < 0.25 && r0[2] < 0.25, "r0={r0:?}");

        // hsl(120, 100, 50) == pure green
        let g = eval.get_color("tip_color").unwrap();
        assert!(g[1] > 0.99 && g[0] < 0.01 && g[2] < 0.01, "g={g:?}");

        // named color `black` resolves via get_color while `weight = black` stays ident
        assert_eq!(eval.get_color("border_color"), Some([0.0, 0.0, 0.0, 1.0]));
        assert_eq!(eval.get_ident("weight"), Some("black"));

        // hsla(240, 100, 50, 0.5) == 50% blue
        let b = eval.get_color("outline_color").unwrap();
        assert!(b[2] > 0.99 && (b[3] - 0.5).abs() < 1e-3, "b={b:?}");

        // cyclic palette(0.25, red, blue) == halfway between red and blue -> [0.5, 0, 0.5, 1]
        let p = eval.get_color("background_color").unwrap();
        assert!((p[0] - 0.5).abs() < 1e-3 && (p[2] - 0.5).abs() < 1e-3, "p={p:?}");

        // bar_idx % 2 == 0 -> width = 1.5
        assert_eq!(eval.get_f32("width"), Some(1.5));
        assert!((eval.get_f32("offset_x").unwrap() - 0.5).abs() < 1e-4);
        assert!((eval.get_f32("offset_y").unwrap() - 0.25).abs() < 1e-4);
        assert!((eval.get_f32("scale_x").unwrap() - 0.85).abs() < 1e-4);
        assert!((eval.get_f32("scale_y").unwrap() - 1.6).abs() < 1e-4);
    }

    #[test]
    fn evaluates_shadow_properties_without_diagnostics() {
        let src = r#"
            shadow = 1.2
            shadow-blur = 10
            shadow-color = rgba(20, 40, 80, 204)
            shadow-offset-x = -4
            shadow-offset-y = 6
        "#;
        let parsed = parse_style_script(src);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);

        let eval = evaluate_script(&parsed, &EvalContext::default());
        assert!((eval.get_f32("shadow").unwrap() - 1.2).abs() < 1e-4);
        assert!((eval.get_f32("shadow_blur").unwrap() - 10.0).abs() < 1e-4);
        assert!((eval.get_f32("shadow_offset_x").unwrap() + 4.0).abs() < 1e-4);
        assert!((eval.get_f32("shadow_offset_y").unwrap() - 6.0).abs() < 1e-4);

        let c = eval.get_color("shadow_color").unwrap();
        assert!((c[0] - 20.0 / 255.0).abs() < 1e-3);
        assert!((c[1] - 40.0 / 255.0).abs() < 1e-3);
        assert!((c[2] - 80.0 / 255.0).abs() < 1e-3);
        assert!((c[3] - 204.0 / 255.0).abs() < 1e-3);
    }

    #[test]
    fn evaluates_reverse_and_wallpaper_primary() {
        let ctx = EvalContext {
            album_primary: [0.2, 0.4, 0.8, 1.0],
            wallpaper_primary: [0.1, 0.75, 0.3, 1.0],
            ..Default::default()
        };
        let src = r#"
            color = reverse(rgb(10, 50, 200))
            border-color = reverse(rgba(10, 50, 200, 128))
            glow-color = reverse(rainbow(0.0))
            shadow-color = reverse(album-primary)
            background-color = wallpaper-primary
            tip-color = reverse(wallpaper-primary)
        "#;
        let parsed = parse_style_script(src);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);

        let eval = evaluate_script(&parsed, &ctx);

        let c = eval.get_color("color").unwrap();
        assert!((c[0] - 245.0 / 255.0).abs() < 1e-3);
        assert!((c[1] - 205.0 / 255.0).abs() < 1e-3);
        assert!((c[2] - 55.0 / 255.0).abs() < 1e-3);
        assert!((c[3] - 1.0).abs() < 1e-4);

        let bc = eval.get_color("border_color").unwrap();
        assert!((bc[0] - 245.0 / 255.0).abs() < 1e-3);
        assert!((bc[3] - 128.0 / 255.0).abs() < 1e-3);

        let rb = evaluate_script(&parse_style_script("color = rainbow(0.0)"), &ctx)
            .get_color("color")
            .unwrap();
        let gc = eval.get_color("glow_color").unwrap();
        assert!((gc[0] - (1.0 - rb[0])).abs() < 1e-4);
        assert!((gc[1] - (1.0 - rb[1])).abs() < 1e-4);
        assert!((gc[2] - (1.0 - rb[2])).abs() < 1e-4);
        assert!((gc[3] - 1.0).abs() < 1e-4);

        let sc = eval.get_color("shadow_color").unwrap();
        assert!((sc[0] - 0.8).abs() < 1e-4);
        assert!((sc[1] - 0.6).abs() < 1e-4);
        assert!((sc[2] - 0.2).abs() < 1e-4);

        let wp = eval.get_color("background_color").unwrap();
        assert!((wp[0] - 0.1).abs() < 1e-4);
        assert!((wp[1] - 0.75).abs() < 1e-4);
        assert!((wp[2] - 0.3).abs() < 1e-4);

        let twp = eval.get_color("tip_color").unwrap();
        assert!((twp[0] - 0.9).abs() < 1e-4);
        assert!((twp[1] - 0.25).abs() < 1e-4);
        assert!((twp[2] - 0.7).abs() < 1e-4);
    }

    #[test]
    fn parses_colon_assignments_and_start_alignment_pairs() {
        let p_mid = parse_style_script("start: middle, middle");
        assert!(p_mid.diagnostics.is_empty(), "{:?}", p_mid.diagnostics);
        assert_eq!(
            evaluate_script(&p_mid, &EvalContext::default()).get_ident("start"),
            Some("middle, middle")
        );

        let p_tl = parse_style_script("start: top, left");
        assert!(p_tl.diagnostics.is_empty(), "{:?}", p_tl.diagnostics);
        assert_eq!(
            evaluate_script(&p_tl, &EvalContext::default()).get_ident("start"),
            Some("top, left")
        );

        let p_br = parse_style_script("start: bottom, right");
        assert!(p_br.diagnostics.is_empty(), "{:?}", p_br.diagnostics);
        assert_eq!(
            evaluate_script(&p_br, &EvalContext::default()).get_ident("start"),
            Some("bottom, right")
        );

        let p_cond = parse_style_script("start = top, left if emphasis; bottom, right else");
        assert!(p_cond.diagnostics.is_empty(), "{:?}", p_cond.diagnostics);
        let ctx_e = EvalContext {
            emphasis: true,
            ..Default::default()
        };
        assert_eq!(
            evaluate_script(&p_cond, &ctx_e).get_ident("start"),
            Some("top, left")
        );
        let ctx_n = EvalContext {
            emphasis: false,
            ..Default::default()
        };
        assert_eq!(
            evaluate_script(&p_cond, &ctx_n).get_ident("start"),
            Some("bottom, right")
        );
    }
}
