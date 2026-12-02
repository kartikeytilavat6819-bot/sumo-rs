//! Typed parser and deterministic interpreter skeleton for PTV Vissim VAP
//! signal-control programs (`*.vap`) and their interstage files (`*.pua`).
//!
//! Syntax follows "VAP - Manual.pdf" (PTV Vissim 2025), chapter 3 (language)
//! and chapter 5 (PUA file). Constructs the manual documents but this module
//! does not implement yet fail with [`VapError::Unsupported`]; anything the
//! manual does not document fails with [`VapError::Syntax`] / [`VapError::Pua`].
//!
//! Identifiers are case-insensitive in VAP, so every name is stored lowercase.
//! Interpreter state lives in `BTreeMap`s so a [`Machine::step`] is fully
//! deterministic for a deterministic [`VapEnv`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Manual chapter 4: maximum program commands per interpreter call.
const MAX_COMMANDS: u32 = 1_000_000;
// shortcut: VAP documents no nesting limit; this guards the Rust stack, raise if real logics need more.
const MAX_GOSUB_DEPTH: u32 = 1_000;

#[derive(Debug, Clone, PartialEq)]
pub enum VapError {
    Syntax {
        line: usize,
        msg: String,
    },
    /// Documented VAP/PUA construct this skeleton does not implement.
    Unsupported {
        line: usize,
        construct: String,
    },
    Pua {
        line: usize,
        msg: String,
    },
    /// Compile-time check failure (e.g. assignment to a timer variable).
    Semantic(String),
    Runtime(String),
}

impl fmt::Display for VapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VapError::Syntax { line, msg } => write!(f, "VAP line {line}: {msg}"),
            VapError::Unsupported { line, construct } => {
                write!(f, "line {line}: unsupported construct: {construct}")
            }
            VapError::Pua { line, msg } => write!(f, "PUA line {line}: {msg}"),
            VapError::Semantic(msg) => write!(f, "VAP: {msg}"),
            VapError::Runtime(msg) => write!(f, "VAP runtime error: {msg}"),
        }
    }
}

impl std::error::Error for VapError {}

fn syntax<T>(line: usize, msg: impl Into<String>) -> Result<T, VapError> {
    Err(VapError::Syntax {
        line,
        msg: msg.into(),
    })
}

fn unsupported<T>(line: usize, construct: impl Into<String>) -> Result<T, VapError> {
    Err(VapError::Unsupported {
        line,
        construct: construct.into(),
    })
}

fn runtime<T>(msg: impl Into<String>) -> Result<T, VapError> {
    Err(VapError::Runtime(msg.into()))
}

// ---------------------------------------------------------------- typed model

/// Signal display names accepted by `Current_state`, `Desired_state`,
/// `Set_sg` and `Set_sg_direct` (manual 3.6, English names only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalDisplay {
    Amber,
    AmberFlashing,
    GreenAmber,
    Green,
    GreenFlashing,
    RedGreenFlashing,
    Red,
    RedFlashing,
    RedAmber,
    OffRed,
    Off,
}

impl SignalDisplay {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "amber" => Self::Amber,
            "amber_f" => Self::AmberFlashing,
            "greenamber" => Self::GreenAmber,
            "green" => Self::Green,
            "green_f" => Self::GreenFlashing,
            "redgreen_f" => Self::RedGreenFlashing,
            "red" => Self::Red,
            "red_f" => Self::RedFlashing,
            "redamber" => Self::RedAmber,
            "off_red" => Self::OffRed,
            "off" => Self::Off,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Or,
    Mul,
    Div,
    Mod,
    IntDiv,
    And,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Num(f64),
    /// Variable, constant or timer.
    Var(String),
    /// One- or two-dimensional array element (1-based indices).
    Elem(String, Vec<Expr>),
    Call(Call),
    Not(Box<Expr>),
    /// Unary minus; lowest precedence, only allowed directly after `(`.
    Neg(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Expr(Expr),
    Display(SignalDisplay),
}

/// Call of a Vissim-side function/command; `func` is the lowercase English long name.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub func: &'static str,
    pub args: Vec<Arg>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub name: String,
    pub indices: Vec<Expr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerOp {
    Start,
    StartAt,
    Stop,
    Reset,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Assign {
        target: Target,
        value: Expr,
    },
    If {
        cond: Expr,
        then: Vec<Stmt>,
        otherwise: Vec<Stmt>,
    },
    /// Index into [`VapProgram::subroutines`].
    Gosub(usize),
    Timer {
        op: TimerOp,
        timer: String,
        start: Option<Expr>,
    },
    Call(Call),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArrayDecl {
    pub name: String,
    pub dims: Vec<usize>,
    /// Row-major initial values, missing ones are 0.0.
    pub init: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Subroutine {
    pub name: String,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VapProgram {
    pub name: String,
    /// Passes through the logic per simulation second (1..=10, default 1).
    pub frequency: u32,
    pub constants: Vec<(String, f64)>,
    pub arrays: Vec<ArrayDecl>,
    pub subroutines: Vec<Subroutine>,
    pub main: Vec<Stmt>,
}

// ---------------------------------------------------------------- builtins

/// (English long name, short name, parameter count) from manual 3.9.
/// Timer commands, TRACE and NOTRACE are handled by the parser.
const BUILTINS: &[(&str, &str, usize)] = &[
    ("presence", "call", 1),
    ("detection", "det", 1),
    ("occup_rate", "occr", 1),
    ("occupancy", "occt", 1),
    ("occupancy10", "occt10", 1),
    ("any_interstage_active", "aia", 0),
    ("veh_length", "v_l", 1),
    ("velocity", "v", 1),
    ("rear_ends", "r_e", 1),
    ("front_ends", "f_e", 1),
    ("headway", "hdw", 1),
    ("headway10", "hdw10", 1),
    ("in_frame", "infr", 1),
    ("clear_rear_ends", "cre", 1),
    ("clear_front_ends", "cfe", 1),
    ("marker_get", "mget", 1),
    ("marker_put", "mput", 2),
    ("parameter", "par", 1),
    ("stage_active", "stga", 1),
    ("stage_duration", "stgt", 1),
    ("prog_active", "pact", 0),
    ("record_value", "recval", 2),
    ("interstage", "ist", 2),
    ("interstage_length", "isl", 2),
    ("interstage_active", "isa", 2),
    ("interstage_duration", "isd", 2),
    ("remaining_intergreen", "rig", 1),
    ("set_sg", "ssg", 2),
    ("set_sg_direct", "ssgd", 2),
    ("set_prog", "sprg", 1),
    ("set_route", "srou", 3),
    ("set_stop_time_dist", "sst", 3),
    ("set_cycle_second", "sett", 1),
    ("set_des_speed", "sdsp", 3),
    ("sg_green", "setg", 1),
    ("sg_red", "setr", 1),
    ("current_state", "cst", 2),
    ("desired_state", "dst", 2),
    ("sqrt", "", 1),
    ("t_free", "tf", 1),
    ("t_green", "tg", 1),
    ("t_green_min", "tgmin", 1),
    ("t_red", "tr", 1),
    ("t_red_min", "trmin", 1),
    ("t_stop", "ts", 1),
    ("tele_count", "tecnt", 0),
    ("tele_delay", "tedel", 1),
    ("tele_course", "tecrs", 1),
    ("tele_line", "telin", 1),
    ("tele_calling_point", "tecpt", 1),
    ("tele_passengers", "tepas", 1),
    ("tele_prio", "tepri", 1),
    ("tele_route", "terou", 1),
    ("tele_man_direction", "tedir", 1),
    ("tele_tram_length", "telng", 1),
    ("p_interstage", "pis", 2),
    ("p_interstage_length", "pisl", 1),
    ("p_interstage_active", "pisa", 1),
    ("p_interstage_duration", "pist", 1),
    ("cycle_second", "t", 0),
    ("cycle_second_between", "csb", 3),
    ("cycle_time", "tc", 0),
    ("v2i_blinker", "", 1),
    ("v2i_count", "", 0),
    ("v2i_destmaplane", "", 1),
    ("v2i_distance", "", 1),
    ("v2i_latitude_wgs84", "", 1),
    ("v2i_longitude_wgs84", "", 1),
    ("v2i_maplane", "", 1),
    ("v2i_off", "", 0),
    ("v2i_on", "", 0),
    ("v2i_prio", "", 1),
    ("v2i_pt_line", "", 1),
    ("v2i_pt_part_route", "", 1),
    ("v2i_pt_rout_dec", "", 1),
    ("v2i_speed", "", 1),
    ("v2i_traveltime", "", 1),
    ("v2i_type", "", 1),
    ("v2i_vehicle", "", 1),
    ("intergreen", "intg", 2),
    ("test_intergreen", "tig", 1),
];

/// Functions whose second parameter is a [`SignalDisplay`] name.
const DISPLAY_FUNCS: &[&str] = &["current_state", "desired_state", "set_sg", "set_sg_direct"];

const KEYWORDS: &[&str] = &[
    "program",
    "vap_frequency",
    "const",
    "array",
    "subroutine",
    "if",
    "then",
    "else",
    "end",
    "gosub",
    "goto",
    "wait_at",
    "until",
    "trace",
    "notrace",
    "and",
    "or",
    "not",
];

fn builtin(name: &str) -> Option<(&'static str, usize)> {
    BUILTINS
        .iter()
        .find(|(long, short, _)| *long == name || (!short.is_empty() && *short == name))
        .map(|(long, _, arity)| (*long, *arity))
}

// ---------------------------------------------------------------- lexer

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Num(f64),
    Assign,
    Colon,
    Semi,
    Comma,
    Dot,
    LParen,
    RParen,
    LBrack,
    RBrack,
    Op(&'static str),
    Eof,
}

fn desc(t: &Tok) -> String {
    match t {
        Tok::Ident(s) => format!("'{s}'"),
        Tok::Num(v) => format!("'{v}'"),
        Tok::Op(o) => format!("'{o}'"),
        Tok::Assign => "':='".into(),
        Tok::Colon => "':'".into(),
        Tok::Semi => "';'".into(),
        Tok::Comma => "','".into(),
        Tok::Dot => "'.'".into(),
        Tok::LParen => "'('".into(),
        Tok::RParen => "')'".into(),
        Tok::LBrack => "'['".into(),
        Tok::RBrack => "']'".into(),
        Tok::Eof => "end of file".into(),
    }
}

fn lex(src: &str) -> Result<Vec<(Tok, usize)>, VapError> {
    let b = src.as_bytes();
    let (mut i, mut line) = (0, 1);
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if c == b'/' && b.get(i + 1) == Some(&b'*') {
            let start = line;
            i += 2;
            loop {
                if i + 1 >= b.len() {
                    return syntax(start, "unterminated comment");
                }
                if b[i] == b'*' && b[i + 1] == b'/' {
                    i += 2;
                    break;
                }
                if b[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            continue;
        }
        if c.is_ascii_alphabetic() {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let id = &src[s..i];
            if id.len() > 32 {
                return syntax(line, format!("identifier longer than 32 characters: {id}"));
            }
            out.push((Tok::Ident(id.to_ascii_lowercase()), line));
            continue;
        }
        if c.is_ascii_digit() {
            let s = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            let mut real = false;
            if i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() {
                real = true;
                i += 1;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let text = &src[s..i];
            let v: f64 = text.parse().map_err(|_| VapError::Syntax {
                line,
                msg: format!("invalid number {text}"),
            })?;
            if !real && v > i32::MAX as f64 {
                return syntax(
                    line,
                    format!("integer {text} out of range (append '.0' for a real)"),
                );
            }
            out.push((Tok::Num(v), line));
            continue;
        }
        let (tok, len) = match (c, b.get(i + 1).copied()) {
            (b':', Some(b'=')) => (Tok::Assign, 2),
            (b'<', Some(b'=')) => (Tok::Op("<="), 2),
            (b'<', Some(b'>')) => (Tok::Op("<>"), 2),
            (b'>', Some(b'=')) => (Tok::Op(">="), 2),
            (b':', _) => (Tok::Colon, 1),
            (b';', _) => (Tok::Semi, 1),
            (b',', _) => (Tok::Comma, 1),
            (b'.', _) => (Tok::Dot, 1),
            (b'(', _) => (Tok::LParen, 1),
            (b')', _) => (Tok::RParen, 1),
            (b'[', _) => (Tok::LBrack, 1),
            (b']', _) => (Tok::RBrack, 1),
            (b'<', _) => (Tok::Op("<"), 1),
            (b'>', _) => (Tok::Op(">"), 1),
            (b'=', _) => (Tok::Op("="), 1),
            (b'+', _) => (Tok::Op("+"), 1),
            (b'-', _) => (Tok::Op("-"), 1),
            (b'*', _) => (Tok::Op("*"), 1),
            (b'/', _) => (Tok::Op("/"), 1),
            (b'%', _) => (Tok::Op("%"), 1),
            (b'\\', _) => (Tok::Op("\\"), 1),
            _ => {
                let ch = src[i..].chars().next().unwrap_or('?');
                return syntax(line, format!("unexpected character '{ch}'"));
            }
        };
        out.push((tok, line));
        i += len;
    }
    out.push((Tok::Eof, line));
    Ok(out)
}

// ---------------------------------------------------------------- VAP parser

/// Parses a VAP program text into the typed model.
pub fn parse_vap(src: &str) -> Result<VapProgram, VapError> {
    let mut p = Parser {
        toks: lex(src)?,
        pos: 0,
        subs: Vec::new(),
    };
    p.program()
}

struct Parser {
    toks: Vec<(Tok, usize)>,
    pos: usize,
    /// Subroutine names defined so far (GOSUB may only call these).
    subs: Vec<String>,
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].0
    }

    fn line(&self) -> usize {
        self.toks[self.pos].1
    }

    fn bump(&mut self) -> Tok {
        let t = self.toks[self.pos].0.clone();
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        t
    }

    fn is_kw(&self, kw: &str) -> bool {
        matches!(self.peek(), Tok::Ident(s) if s == kw)
    }

    fn expect(&mut self, t: Tok, what: &str) -> Result<(), VapError> {
        if *self.peek() == t {
            self.bump();
            Ok(())
        } else {
            syntax(
                self.line(),
                format!("expected {what}, found {}", desc(self.peek())),
            )
        }
    }

    fn expect_kw(&mut self, kw: &str) -> Result<(), VapError> {
        if self.is_kw(kw) {
            self.bump();
            Ok(())
        } else {
            syntax(
                self.line(),
                format!(
                    "expected {}, found {}",
                    kw.to_ascii_uppercase(),
                    desc(self.peek())
                ),
            )
        }
    }

    fn ident(&mut self, what: &str) -> Result<String, VapError> {
        let line = self.line();
        match self.peek().clone() {
            Tok::Ident(s) if !KEYWORDS.contains(&s.as_str()) => {
                self.bump();
                Ok(s)
            }
            t => syntax(line, format!("expected {what}, found {}", desc(&t))),
        }
    }

    fn number(&mut self) -> Result<f64, VapError> {
        let line = self.line();
        match self.bump() {
            Tok::Num(v) => Ok(v),
            t => syntax(line, format!("expected a number, found {}", desc(&t))),
        }
    }

    fn program(&mut self) -> Result<VapProgram, VapError> {
        self.expect_kw("program")?;
        let name = self.ident("program name")?;
        self.expect(Tok::Semi, "';'")?;

        let mut frequency = 1;
        if self.is_kw("vap_frequency") {
            self.bump();
            let line = self.line();
            match self.bump() {
                Tok::Num(v) if v.fract() == 0.0 && (1.0..=10.0).contains(&v) => {
                    frequency = v as u32
                }
                _ => return syntax(line, "VAP_Frequency must be an integer between 1 and 10"),
            }
            self.expect(Tok::Semi, "';'")?;
        }

        let mut declared: Vec<String> = Vec::new();
        let mut check_new = |line: usize, name: &str| {
            if declared.iter().any(|d| d == name) {
                return syntax(line, format!("{name} declared twice"));
            }
            declared.push(name.to_string());
            Ok(())
        };

        let mut constants = Vec::new();
        if self.is_kw("const") {
            self.bump();
            loop {
                let line = self.line();
                let n = self.ident("constant name")?;
                check_new(line, &n)?;
                self.expect(Tok::Op("="), "'='")?;
                constants.push((n, self.number()?));
                if *self.peek() == Tok::Comma {
                    self.bump();
                    continue;
                }
                self.expect(Tok::Semi, "',' or ';'")?;
                break;
            }
        }

        let mut arrays = Vec::new();
        if self.is_kw("array") {
            self.bump();
            loop {
                let line = self.line();
                let name = self.ident("array name")?;
                check_new(line, &name)?;
                self.expect(Tok::LBrack, "'['")?;
                let mut dims = vec![self.dim()?];
                if *self.peek() == Tok::Comma {
                    self.bump();
                    dims.push(self.dim()?);
                }
                self.expect(Tok::RBrack, "']' (arrays have one or two dimensions)")?;
                let mut init = vec![0.0; dims.iter().product()];
                if *self.peek() == Tok::Op("=") {
                    self.bump();
                    if dims.len() == 1 {
                        self.number_list(&mut init)?;
                    } else {
                        let cols = dims[1];
                        self.expect(Tok::LBrack, "'['")?;
                        let mut r = 0;
                        loop {
                            if r >= dims[0] {
                                return syntax(self.line(), format!("too many rows for {name}"));
                            }
                            self.number_list(&mut init[r * cols..(r + 1) * cols])?;
                            r += 1;
                            if *self.peek() == Tok::Comma {
                                self.bump();
                            } else {
                                break;
                            }
                        }
                        self.expect(Tok::RBrack, "']'")?;
                    }
                }
                arrays.push(ArrayDecl { name, dims, init });
                if *self.peek() == Tok::Comma {
                    self.bump();
                    continue;
                }
                self.expect(Tok::Semi, "',' or ';'")?;
                break;
            }
        }

        let mut subroutines = Vec::new();
        while self.is_kw("subroutine") {
            self.bump();
            let line = self.line();
            let name = self.ident("subroutine name")?;
            if self.subs.contains(&name) {
                return syntax(line, format!("subroutine {name} defined twice"));
            }
            self.expect(Tok::Semi, "';'")?;
            self.subs.push(name.clone()); // pushed before the body: recursion is allowed
            let body = self.stmt_list()?;
            self.expect(Tok::Dot, "'.' (end of subroutine)")?;
            subroutines.push(Subroutine { name, body });
        }

        let main = self.stmt_list()?;
        self.expect(Tok::Dot, "'.' (end of program)")?;
        if *self.peek() != Tok::Eof {
            return syntax(
                self.line(),
                format!("text after program end: {}", desc(self.peek())),
            );
        }
        Ok(VapProgram {
            name,
            frequency,
            constants,
            arrays,
            subroutines,
            main,
        })
    }

    fn dim(&mut self) -> Result<usize, VapError> {
        let line = self.line();
        match self.bump() {
            Tok::Num(v) if v.fract() == 0.0 && v >= 1.0 => Ok(v as usize),
            t => syntax(line, format!("expected an array size, found {}", desc(&t))),
        }
    }

    /// `[n, n, ...]` into `out`; fewer values than `out.len()` leave zeros.
    fn number_list(&mut self, out: &mut [f64]) -> Result<(), VapError> {
        self.expect(Tok::LBrack, "'['")?;
        let mut k = 0;
        loop {
            let line = self.line();
            let v = self.number()?;
            if k >= out.len() {
                return syntax(line, "too many initial values for array");
            }
            out[k] = v;
            k += 1;
            if *self.peek() == Tok::Comma {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(Tok::RBrack, "',' or ']'")
    }

    /// Statements separated by `;`, ended by END, ELSE or `.` (not consumed).
    fn stmt_list(&mut self) -> Result<Vec<Stmt>, VapError> {
        let mut out = Vec::new();
        loop {
            while *self.peek() == Tok::Semi {
                self.bump();
            }
            if self.at_list_end() {
                return Ok(out);
            }
            out.push(self.stmt()?);
            if !(*self.peek() == Tok::Semi || self.at_list_end()) {
                return syntax(
                    self.line(),
                    format!("expected ';', found {}", desc(self.peek())),
                );
            }
        }
    }

    fn at_list_end(&self) -> bool {
        self.is_kw("end") || self.is_kw("else") || matches!(self.peek(), Tok::Dot | Tok::Eof)
    }

    fn stmt(&mut self) -> Result<Stmt, VapError> {
        let line = self.line();
        let name = match self.peek() {
            Tok::Ident(s) => s.clone(),
            t => return syntax(line, format!("expected a statement, found {}", desc(t))),
        };
        match name.as_str() {
            "if" => {
                self.bump();
                let cond = self.expr()?;
                self.expect_kw("then")?;
                let then = self.stmt_list()?;
                let otherwise = if self.is_kw("else") {
                    self.bump();
                    self.stmt_list()?
                } else {
                    Vec::new()
                };
                self.expect_kw("end")?;
                Ok(Stmt::If {
                    cond,
                    then,
                    otherwise,
                })
            }
            "gosub" => {
                self.bump();
                let n = self.ident("subroutine name")?;
                match self.subs.iter().position(|s| *s == n) {
                    Some(i) => Ok(Stmt::Gosub(i)),
                    None => syntax(line, format!("GOSUB to undefined subroutine {n}")),
                }
            }
            "goto" | "wait_at" | "trace" | "notrace" => {
                unsupported(line, name.to_ascii_uppercase())
            }
            "start" | "start_at" | "stop" | "reset" | "rst" => {
                self.bump();
                let op = match name.as_str() {
                    "start" => TimerOp::Start,
                    "start_at" => TimerOp::StartAt,
                    "stop" => TimerOp::Stop,
                    _ => TimerOp::Reset,
                };
                self.expect(Tok::LParen, "'('")?;
                let timer = self.ident("timer variable")?;
                let start = if op == TimerOp::StartAt {
                    self.expect(Tok::Comma, "','")?;
                    Some(self.arg()?)
                } else {
                    None
                };
                self.expect(Tok::RParen, "')'")?;
                Ok(Stmt::Timer { op, timer, start })
            }
            _ if KEYWORDS.contains(&name.as_str()) => syntax(
                line,
                format!("unexpected keyword {}", name.to_ascii_uppercase()),
            ),
            _ => {
                self.bump();
                match self.peek() {
                    Tok::Colon => unsupported(line, "jump label"),
                    Tok::Assign | Tok::LBrack => {
                        if builtin(&name).is_some() {
                            return syntax(line, format!("cannot assign to function {name}"));
                        }
                        let indices = if *self.peek() == Tok::LBrack {
                            self.index_list()?
                        } else {
                            Vec::new()
                        };
                        self.expect(Tok::Assign, "':='")?;
                        let value = self.expr()?;
                        Ok(Stmt::Assign {
                            target: Target { name, indices },
                            value,
                        })
                    }
                    _ => Ok(Stmt::Call(self.call_after_name(line, &name)?)),
                }
            }
        }
    }

    fn index_list(&mut self) -> Result<Vec<Expr>, VapError> {
        self.expect(Tok::LBrack, "'['")?;
        let mut idx = vec![self.expr()?];
        if *self.peek() == Tok::Comma {
            self.bump();
            idx.push(self.expr()?);
        }
        self.expect(Tok::RBrack, "']'")?;
        Ok(idx)
    }

    /// The function name is already consumed.
    fn call_after_name(&mut self, line: usize, name: &str) -> Result<Call, VapError> {
        let Some((func, arity)) = builtin(name) else {
            return syntax(line, format!("unknown function or command {name}"));
        };
        let mut args = Vec::new();
        if arity > 0 {
            self.expect(Tok::LParen, "'('")?;
            loop {
                if DISPLAY_FUNCS.contains(&func) && args.len() == 1 {
                    let l = self.line();
                    let d = self.ident("signal display")?;
                    let Some(disp) = SignalDisplay::from_name(&d) else {
                        return syntax(l, format!("unknown signal display {d}"));
                    };
                    args.push(Arg::Display(disp));
                } else {
                    args.push(Arg::Expr(self.arg()?));
                }
                if *self.peek() == Tok::Comma {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect(
                Tok::RParen,
                "',' or ')' (function parameters must be numbers, constants, variables or functions)",
            )?;
        }
        if args.len() != arity {
            return syntax(
                line,
                format!("{name} expects {arity} parameter(s), got {}", args.len()),
            );
        }
        Ok(Call { func, args })
    }

    /// Manual 3.1: function parameters are numbers, constants or variables,
    /// not composite expressions (3.8 `Record_value` also shows a function).
    fn arg(&mut self) -> Result<Expr, VapError> {
        match self.peek() {
            Tok::Num(_) | Tok::Ident(_) => self.primary(),
            t => syntax(
                self.line(),
                format!(
                    "function parameters must be numbers, constants, variables or functions, found {}",
                    desc(t)
                ),
            ),
        }
    }

    fn expr(&mut self) -> Result<Expr, VapError> {
        self.binary(2)
    }

    /// Operator levels from manual 3.2: 2 comparison, 3 OR + -, 4 AND * / % \.
    fn binop(&self, level: u8) -> Option<BinOp> {
        use BinOp::*;
        Some(match self.peek() {
            Tok::Op(o) => match (*o, level) {
                ("=", 2) => Eq,
                ("<>", 2) => Ne,
                ("<", 2) => Lt,
                ("<=", 2) => Le,
                (">", 2) => Gt,
                (">=", 2) => Ge,
                ("+", 3) => Add,
                ("-", 3) => Sub,
                ("*", 4) => Mul,
                ("/", 4) => Div,
                ("%", 4) => Mod,
                ("\\", 4) => IntDiv,
                _ => return None,
            },
            Tok::Ident(s) => match (s.as_str(), level) {
                ("or", 3) => Or,
                ("and", 4) => And,
                _ => return None,
            },
            _ => return None,
        })
    }

    fn binary(&mut self, level: u8) -> Result<Expr, VapError> {
        let mut l = if level == 4 {
            self.unary()?
        } else {
            self.binary(level + 1)?
        };
        while let Some(op) = self.binop(level) {
            self.bump();
            let r = if level == 4 {
                self.unary()?
            } else {
                self.binary(level + 1)?
            };
            l = Expr::Bin(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn unary(&mut self) -> Result<Expr, VapError> {
        if self.is_kw("not") {
            self.bump();
            return Ok(Expr::Not(Box::new(self.unary()?)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, VapError> {
        let line = self.line();
        match self.bump() {
            Tok::Num(v) => Ok(Expr::Num(v)),
            Tok::LParen => {
                // Unary minus has the lowest precedence and needs parentheses: (-a + b) = -(a + b).
                let e = if *self.peek() == Tok::Op("-") {
                    self.bump();
                    Expr::Neg(Box::new(self.expr()?))
                } else {
                    self.expr()?
                };
                self.expect(Tok::RParen, "')'")?;
                Ok(e)
            }
            Tok::Ident(name) => {
                if KEYWORDS.contains(&name.as_str()) {
                    return syntax(
                        line,
                        format!("unexpected keyword {}", name.to_ascii_uppercase()),
                    );
                }
                if *self.peek() == Tok::LBrack {
                    return Ok(Expr::Elem(name, self.index_list()?));
                }
                if builtin(&name).is_some() || *self.peek() == Tok::LParen {
                    return Ok(Expr::Call(self.call_after_name(line, &name)?));
                }
                Ok(Expr::Var(name))
            }
            t => syntax(line, format!("expected an expression, found {}", desc(&t))),
        }
    }
}

// ---------------------------------------------------------------- PUA file

#[derive(Debug, Clone, PartialEq)]
pub struct SignalGroup {
    /// VAP label (lowercase), e.g. `k1`; a system constant in the VAP program.
    pub label: String,
    /// Vissim signal group number.
    pub number: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    pub number: u32,
    /// Signal group labels showing green.
    pub green: Vec<String>,
    /// Signal group labels showing red (optional in the PUA file).
    pub red: Vec<String>,
}

/// One signal-group row of an interstage: red end and green end relative to
/// the interstage start; -127 / 127 mean minus / plus infinity.
#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    pub signal_group: String,
    pub red_end: i32,
    pub green_end: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Interstage {
    /// `interstage_number`, used for partial interstages.
    pub number: Option<u32>,
    pub length: u32,
    /// 0 means "not relevant" (partial interstage).
    pub from_stage: u32,
    pub to_stage: u32,
    pub transitions: Vec<Transition>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pua {
    pub signal_groups: Vec<SignalGroup>,
    /// `$IGM` rows in `signal_groups` order; -127 marks compatible groups.
    pub intergreen: Option<Vec<Vec<i32>>>,
    pub stages: Vec<Stage>,
    pub starting_stages: Vec<u32>,
    pub interstages: Vec<Interstage>,
}

fn pua_err<T>(line: usize, msg: impl Into<String>) -> Result<T, VapError> {
    Err(VapError::Pua {
        line,
        msg: msg.into(),
    })
}

fn pua_num<T: std::str::FromStr>(line: usize, s: &str) -> Result<T, VapError> {
    s.parse().map_err(|_| VapError::Pua {
        line,
        msg: format!("expected a number, found '{s}'"),
    })
}

fn stage_no(line: usize, tok: &str) -> Result<u32, VapError> {
    match tok.to_ascii_lowercase().strip_prefix("stage_") {
        Some(d) => pua_num(line, d),
        None => pua_err(line, format!("expected stage_<no>, found '{tok}'")),
    }
}

impl Pua {
    fn sg(&self, line: usize, label: &str) -> Result<String, VapError> {
        let l = label.to_ascii_lowercase();
        if self.signal_groups.iter().any(|g| g.label == l) {
            Ok(l)
        } else {
            pua_err(line, format!("unknown signal group {label}"))
        }
    }
}

/// Parses an interstage description (`*.pua`). Each `$SECTION` line is
/// followed by comment lines up to a line starting with `$`, then data lines
/// up to the next `$` line. `$FRAME_PLAN` and `$PARAMETER` are not implemented.
pub fn parse_pua(src: &str) -> Result<Pua, VapError> {
    let lines: Vec<(usize, &str)> = src
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.trim()))
        .collect();
    let mut pua = Pua::default();
    let mut k = 0;
    while k < lines.len() {
        let (ln, l) = lines[k];
        k += 1;
        if l.is_empty() {
            continue;
        }
        let Some(head) = l.strip_prefix('$') else {
            return pua_err(ln, format!("expected a $SECTION keyword, found '{l}'"));
        };
        let kw = head
            .split(|c: char| c.is_whitespace() || c == '-')
            .next()
            .unwrap_or("")
            .to_ascii_uppercase();
        match kw.as_str() {
            "END" => return Ok(pua),
            "SIGNAL_GROUPS" | "IGM" | "STAGES" | "STARTING_STAGE" | "INTERSTAGE" => {}
            "FRAME_PLAN" | "PARAMETER" => {
                return Err(VapError::Unsupported {
                    line: ln,
                    construct: format!("PUA section ${kw}"),
                });
            }
            _ => return pua_err(ln, format!("unknown PUA section '${kw}'")),
        }
        let header_start = k;
        while k < lines.len() && !lines[k].1.starts_with('$') {
            k += 1;
        }
        if k == lines.len() {
            return pua_err(ln, format!("section ${kw} has no '$' line before its data"));
        }
        let header = &lines[header_start..k];
        k += 1;
        let data_start = k;
        while k < lines.len() && !lines[k].1.starts_with('$') {
            k += 1;
        }
        let data: Vec<(usize, Vec<&str>)> = lines[data_start..k]
            .iter()
            .filter(|(_, l)| !l.is_empty())
            .map(|&(n, l)| (n, l.split_whitespace().collect()))
            .collect();

        match kw.as_str() {
            "SIGNAL_GROUPS" => {
                for (n, t) in &data {
                    let [label, number] = t[..] else {
                        return pua_err(*n, "expected '<label> <signal group number>'");
                    };
                    if !label.starts_with(|c: char| c.is_ascii_alphabetic()) {
                        return pua_err(
                            *n,
                            format!("signal group label must start with a letter: {label}"),
                        );
                    }
                    let label = label.to_ascii_lowercase();
                    if pua.signal_groups.iter().any(|g| g.label == label) {
                        return pua_err(*n, format!("signal group {label} defined twice"));
                    }
                    pua.signal_groups.push(SignalGroup {
                        label,
                        number: pua_num(*n, number)?,
                    });
                }
            }
            "IGM" => {
                let count = pua.signal_groups.len();
                if count == 0 {
                    return pua_err(ln, "$IGM requires $SIGNAL_GROUPS first");
                }
                let rows = data.get(1..).unwrap_or(&[]); // first data line holds ignored column headers
                if rows.len() != count {
                    return pua_err(ln, format!("$IGM needs {count} rows, found {}", rows.len()));
                }
                let mut matrix = Vec::with_capacity(count);
                for (r, (n, t)) in rows.iter().enumerate() {
                    let expected = &pua.signal_groups[r].label;
                    if t[0].to_ascii_lowercase() != *expected || t.len() != count + 1 {
                        return pua_err(
                            *n,
                            format!("$IGM row must be '{expected}' and {count} values"),
                        );
                    }
                    let row = t[1..]
                        .iter()
                        .map(|v| pua_num(*n, v))
                        .collect::<Result<Vec<i32>, _>>()?;
                    matrix.push(row);
                }
                pua.intergreen = Some(matrix);
            }
            "STAGES" => {
                for (n, t) in &data {
                    let mut groups = Vec::new();
                    for g in &t[1..] {
                        groups.push(pua.sg(*n, g)?);
                    }
                    if t[0].eq_ignore_ascii_case("red") {
                        match pua.stages.last_mut() {
                            Some(s) if s.red.is_empty() => s.red = groups,
                            _ => return pua_err(*n, "'red' line must follow a stage line"),
                        }
                    } else {
                        let number = stage_no(*n, t[0])?;
                        if pua.stages.iter().any(|s| s.number == number) {
                            return pua_err(*n, format!("stage {number} defined twice"));
                        }
                        pua.stages.push(Stage {
                            number,
                            green: groups,
                            red: Vec::new(),
                        });
                    }
                }
            }
            "STARTING_STAGE" => {
                for (n, t) in &data {
                    let [tok] = t[..] else {
                        return pua_err(*n, "expected one stage_<no> per line");
                    };
                    let number = stage_no(*n, tok)?;
                    if !pua.stages.iter().any(|s| s.number == number) {
                        return pua_err(*n, format!("starting stage {number} is not defined"));
                    }
                    pua.starting_stages.push(number);
                }
            }
            _ => {
                // INTERSTAGE: keyword lines before the `$` line; after 'to stage' it is commentary.
                let (mut number, mut length, mut from, mut to) = (None, None, None, None);
                for &(hl, h) in header {
                    if to.is_some() {
                        break;
                    }
                    if h.is_empty() {
                        continue;
                    }
                    let Some((key, val)) = h.split_once(':') else {
                        return pua_err(hl, format!("expected '<keyword> : <value>', found '{h}'"));
                    };
                    let key = key.trim().to_ascii_lowercase();
                    let v: u32 = pua_num(hl, val.trim())?;
                    if key.starts_with("length") {
                        length = Some(v);
                    } else if key == "from stage" {
                        from = Some(v);
                    } else if key == "to stage" {
                        to = Some(v);
                    } else if key == "interstage_number" {
                        number = Some(v);
                    } else {
                        return pua_err(hl, format!("unknown interstage keyword '{key}'"));
                    }
                }
                let (Some(length), Some(from_stage), Some(to_stage)) = (length, from, to) else {
                    return pua_err(ln, "$INTERSTAGE needs length, from stage and to stage");
                };
                let mut transitions = Vec::new();
                for (n, t) in &data {
                    let [g, red_end, green_end] = t[..] else {
                        return pua_err(*n, "expected '<signal group> <red end> <green end>'");
                    };
                    transitions.push(Transition {
                        signal_group: pua.sg(*n, g)?,
                        red_end: pua_num(*n, red_end)?,
                        green_end: pua_num(*n, green_end)?,
                    });
                }
                pua.interstages.push(Interstage {
                    number,
                    length,
                    from_stage,
                    to_stage,
                    transitions,
                });
            }
        }
    }
    pua_err(lines.len(), "missing $END")
}

// ---------------------------------------------------------------- interpreter

/// Evaluated parameter passed to the simulation side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ArgValue {
    Num(f64),
    Display(SignalDisplay),
}

/// The Vissim side of a controller: detectors, signal groups, stages, ...
pub trait VapEnv {
    /// `func` is the lowercase English long name from manual 3.9
    /// (e.g. `"current_state"`, `"sg_green"`); commands return 0.
    fn call(&mut self, func: &'static str, args: &[ArgValue]) -> Result<f64, VapError>;
}

/// Timer value = `base + ticks / frequency`; counting ticks keeps
/// `timer = 4` comparisons exact at frequency 10.
// shortcut: Vissim's internal timer accumulation is undocumented, compare against real traces when available.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Timer {
    base: f64,
    ticks: u64,
    running: bool,
}

impl Timer {
    fn value(&self, frequency: u32) -> f64 {
        self.base + self.ticks as f64 / frequency as f64
    }
}

/// Runtime state of one controller executing a [`VapProgram`].
pub struct Machine<'p> {
    program: &'p VapProgram,
    constants: BTreeMap<String, f64>,
    vars: BTreeMap<String, f64>,
    arrays: BTreeMap<String, (Vec<usize>, Vec<f64>)>,
    timers: BTreeMap<String, Timer>,
    budget: u32,
    depth: u32,
}

fn walk<'a>(stmts: &'a [Stmt], timers: &mut BTreeSet<&'a str>, assigned: &mut BTreeSet<&'a str>) {
    for s in stmts {
        match s {
            Stmt::Assign { target, .. } => {
                assigned.insert(target.name.as_str());
            }
            Stmt::If {
                then, otherwise, ..
            } => {
                walk(then, timers, assigned);
                walk(otherwise, timers, assigned);
            }
            Stmt::Timer { timer, .. } => {
                timers.insert(timer.as_str());
            }
            Stmt::Gosub(_) | Stmt::Call(_) => {}
        }
    }
}

fn truth(b: bool) -> f64 {
    if b { 1.0 } else { 0.0 }
}

impl<'p> Machine<'p> {
    /// All variables start at zero (manual 3.1). Signal group labels from
    /// `pua` become system constants.
    pub fn new(program: &'p VapProgram, pua: Option<&Pua>) -> Result<Self, VapError> {
        let mut constants: BTreeMap<String, f64> = program.constants.iter().cloned().collect();
        for g in pua.map(|p| p.signal_groups.as_slice()).unwrap_or(&[]) {
            if constants.insert(g.label.clone(), g.number as f64).is_some() {
                return Err(VapError::Semantic(format!(
                    "constant {} clashes with a PUA signal group",
                    g.label
                )));
            }
        }
        let (mut timer_names, mut assigned) = (BTreeSet::new(), BTreeSet::new());
        walk(&program.main, &mut timer_names, &mut assigned);
        for sub in &program.subroutines {
            walk(&sub.body, &mut timer_names, &mut assigned);
        }
        if let Some(n) = timer_names.intersection(&assigned).next() {
            return Err(VapError::Semantic(format!(
                "timer variable {n} is assigned a value"
            )));
        }
        if let Some(n) = assigned
            .iter()
            .chain(&timer_names)
            .find(|n| constants.contains_key(**n))
        {
            return Err(VapError::Semantic(format!(
                "constant {n} cannot be changed"
            )));
        }
        Ok(Machine {
            program,
            constants,
            vars: BTreeMap::new(),
            arrays: program
                .arrays
                .iter()
                .map(|a| (a.name.clone(), (a.dims.clone(), a.init.clone())))
                .collect(),
            timers: timer_names
                .into_iter()
                .map(|n| (n.to_string(), Timer::default()))
                .collect(),
            budget: 0,
            depth: 0,
        })
    }

    /// One controller time step (1 / frequency seconds): advance running
    /// timers, then run the main program from its start.
    pub fn step(&mut self, env: &mut dyn VapEnv) -> Result<(), VapError> {
        for t in self.timers.values_mut() {
            if t.running {
                t.ticks += 1;
            }
        }
        self.budget = MAX_COMMANDS;
        self.depth = 0;
        let program = self.program;
        self.exec(&program.main, env)
    }

    /// Current value of a variable, constant or timer (0 if never assigned).
    pub fn var(&self, name: &str) -> f64 {
        self.read_var(&name.to_ascii_lowercase()).unwrap_or(0.0)
    }

    /// Array element with 1-based indices.
    pub fn element(&self, name: &str, idx: &[usize]) -> Option<f64> {
        let (dims, data) = self.arrays.get(&name.to_ascii_lowercase())?;
        if idx.len() != dims.len() || idx.iter().zip(dims).any(|(&i, &d)| i == 0 || i > d) {
            return None;
        }
        let off = idx
            .iter()
            .zip(dims)
            .fold(0, |acc, (&i, &d)| acc * d + (i - 1));
        data.get(off).copied()
    }

    fn exec(&mut self, stmts: &'p [Stmt], env: &mut dyn VapEnv) -> Result<(), VapError> {
        for s in stmts {
            if self.budget == 0 {
                return runtime(format!(
                    "more than {MAX_COMMANDS} commands in one controller time step"
                ));
            }
            self.budget -= 1;
            match s {
                Stmt::Assign { target, value } => {
                    let v = self.eval(value, env)?;
                    self.store(target, v, env)?;
                }
                Stmt::If {
                    cond,
                    then,
                    otherwise,
                } => {
                    let c = self.eval(cond, env)?;
                    self.exec(if c != 0.0 { then } else { otherwise }, env)?;
                }
                Stmt::Gosub(i) => {
                    if self.depth >= MAX_GOSUB_DEPTH {
                        return runtime(format!(
                            "subroutines nested deeper than {MAX_GOSUB_DEPTH}"
                        ));
                    }
                    self.depth += 1;
                    let program = self.program;
                    self.exec(&program.subroutines[*i].body, env)?;
                    self.depth -= 1;
                }
                Stmt::Timer { op, timer, start } => {
                    let v = match start {
                        Some(e) => self.eval(e, env)?,
                        None => 0.0,
                    };
                    let frequency = self.program.frequency;
                    let t = self
                        .timers
                        .get_mut(timer)
                        .expect("timers are collected in Machine::new");
                    match op {
                        TimerOp::Start => t.running = true,
                        TimerOp::StartAt => {
                            *t = Timer {
                                base: v,
                                ticks: 0,
                                running: true,
                            }
                        }
                        TimerOp::Stop => {
                            *t = Timer {
                                base: t.value(frequency),
                                ticks: 0,
                                running: false,
                            }
                        }
                        TimerOp::Reset => {
                            *t = Timer {
                                base: 0.0,
                                ticks: 0,
                                running: t.running,
                            }
                        }
                    }
                }
                Stmt::Call(c) => {
                    self.call(c, env)?;
                }
            }
        }
        Ok(())
    }

    fn read_var(&self, name: &str) -> Result<f64, VapError> {
        if let Some(v) = self.constants.get(name) {
            return Ok(*v);
        }
        if let Some(n) = name
            .strip_prefix("stage_")
            .and_then(|d| d.parse::<u32>().ok())
        {
            if (1..=999).contains(&n) {
                return Ok(n as f64);
            }
        }
        if let Some(t) = self.timers.get(name) {
            return Ok(t.value(self.program.frequency));
        }
        if self.arrays.contains_key(name) {
            return runtime(format!("array {name} used without index"));
        }
        Ok(self.vars.get(name).copied().unwrap_or(0.0))
    }

    fn offset(
        &mut self,
        name: &str,
        idx: &[Expr],
        env: &mut dyn VapEnv,
    ) -> Result<usize, VapError> {
        let Some((dims, _)) = self.arrays.get(name) else {
            return runtime(format!("{name} is not an array"));
        };
        let dims = dims.clone();
        if dims.len() != idx.len() {
            return runtime(format!("{name} has {} dimension(s)", dims.len()));
        }
        let mut off = 0;
        for (e, d) in idx.iter().zip(&dims) {
            let i = self.eval(e, env)?;
            if i.fract() != 0.0 || i < 1.0 || i > *d as f64 {
                return runtime(format!("index {i} out of range 1..{d} for {name}"));
            }
            off = off * d + (i as usize - 1);
        }
        Ok(off)
    }

    fn store(&mut self, target: &Target, v: f64, env: &mut dyn VapEnv) -> Result<(), VapError> {
        if target.indices.is_empty() {
            if self.arrays.contains_key(&target.name) {
                return runtime(format!("array {} assigned without index", target.name));
            }
            self.vars.insert(target.name.clone(), v);
            return Ok(());
        }
        let off = self.offset(&target.name, &target.indices, env)?;
        if let Some((_, data)) = self.arrays.get_mut(&target.name) {
            data[off] = v;
        }
        Ok(())
    }

    fn eval(&mut self, e: &Expr, env: &mut dyn VapEnv) -> Result<f64, VapError> {
        use BinOp::*;
        Ok(match e {
            Expr::Num(v) => *v,
            Expr::Var(n) => self.read_var(n)?,
            Expr::Elem(n, idx) => {
                let off = self.offset(n, idx, env)?;
                self.arrays[n].1[off]
            }
            Expr::Call(c) => self.call(c, env)?,
            Expr::Not(x) => truth(self.eval(x, env)? == 0.0),
            Expr::Neg(x) => -self.eval(x, env)?,
            Expr::Bin(op, l, r) => {
                // Manual 3.1: both operands are always evaluated (no short-circuit).
                let a = self.eval(l, env)?;
                let b = self.eval(r, env)?;
                match op {
                    Eq => truth(a == b),
                    Ne => truth(a != b),
                    Lt => truth(a < b),
                    Le => truth(a <= b),
                    Gt => truth(a > b),
                    Ge => truth(a >= b),
                    Add => a + b,
                    Sub => a - b,
                    Mul => a * b,
                    Or => truth(a != 0.0 || b != 0.0),
                    And => truth(a != 0.0 && b != 0.0),
                    Div | Mod | IntDiv if b == 0.0 => return runtime("division by zero"),
                    Div => a / b,
                    // shortcut: the manual does not define % and \ on reals; truncating f64 ops assumed.
                    Mod => a % b,
                    IntDiv => (a / b).trunc(),
                }
            }
        })
    }

    fn call(&mut self, c: &Call, env: &mut dyn VapEnv) -> Result<f64, VapError> {
        let mut args = Vec::with_capacity(c.args.len());
        for a in &c.args {
            args.push(match a {
                Arg::Expr(e) => ArgValue::Num(self.eval(e, env)?),
                Arg::Display(d) => ArgValue::Display(*d),
            });
        }
        if c.func == "sqrt" {
            if let [ArgValue::Num(v)] = &args[..] {
                return if *v < 0.0 {
                    runtime("Sqrt of a negative value")
                } else {
                    Ok(v.sqrt())
                };
            }
        }
        env.call(c.func, &args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Signal groups in `green` show green, all others red.
    #[derive(Default)]
    struct Mock {
        green: Vec<u32>,
        t_green: f64,
        headway10: f64,
        log: Vec<String>,
    }

    impl VapEnv for Mock {
        fn call(&mut self, func: &'static str, args: &[ArgValue]) -> Result<f64, VapError> {
            let n = match args.first() {
                Some(ArgValue::Num(v)) => *v,
                _ => 0.0,
            };
            let is_green = self.green.contains(&(n as u32));
            Ok(match func {
                "current_state" => {
                    let shown = if is_green {
                        SignalDisplay::Green
                    } else {
                        SignalDisplay::Red
                    };
                    truth(args[1] == ArgValue::Display(shown))
                }
                "occupancy" | "remaining_intergreen" => 0.0,
                "t_green" => {
                    if is_green {
                        self.t_green
                    } else {
                        0.0
                    }
                }
                "t_green_min" => 5.0,
                "headway10" => self.headway10,
                "sg_green" | "sg_red" => {
                    self.log.push(format!("{func}({n})"));
                    0.0
                }
                _ => return Err(VapError::Runtime(format!("mock: unexpected {func}"))),
            })
        }
    }

    struct NoEnv;
    impl VapEnv for NoEnv {
        fn call(&mut self, func: &'static str, _: &[ArgValue]) -> Result<f64, VapError> {
            Err(VapError::Runtime(format!("unexpected {func}")))
        }
    }

    #[test]
    fn parses_sample_program() {
        let p = parse_vap(fixtures::PROJ1_VAP).unwrap();
        assert_eq!(p.name, "actuated_8_3inc");
        assert_eq!(p.frequency, 10);
        assert_eq!(p.constants, vec![("calldelay".to_string(), 4.0)]);
        assert_eq!(p.arrays.len(), 10);
        assert_eq!(p.arrays[0].name, "maxgreen");
        assert_eq!(p.arrays[0].dims, vec![8]);
        assert_eq!(
            p.arrays[0].init,
            vec![8.0, 26.0, 10.0, 32.0, 8.0, 26.0, 10.0, 32.0]
        );
        assert_eq!(p.arrays[9].name, "rest_green");
        assert_eq!(p.arrays[9].init, vec![0.0; 8]);
        let subs: Vec<&str> = p.subroutines.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            subs,
            [
                "locking_call",
                "nonlocking_call",
                "imminent_to_ext",
                "imminent_to_extlpi",
                "initialize_early_green"
            ]
        );
        // Imminent_to_extLPI starts timer LPI.
        assert!(matches!(
            &p.subroutines[3].body[0],
            Stmt::If { then, .. } if matches!(&then[0], Stmt::Timer { op: TimerOp::Start, timer, .. } if timer == "lpi")
        ));
        assert!(matches!(&p.main[0], Stmt::If { .. }));
    }

    #[test]
    fn parses_sample_pua() {
        let pua = parse_pua(fixtures::PROJ1_PUA).unwrap();
        assert_eq!(pua.signal_groups.len(), 8);
        assert_eq!(
            pua.signal_groups[7],
            SignalGroup {
                label: "k8".into(),
                number: 8
            }
        );
        let igm = pua.intergreen.as_ref().unwrap();
        assert_eq!(igm[0], vec![-127, 6, 6, 5, -127, -127, 6, 5]);
        assert_eq!(igm[7][6], 5);
        assert_eq!(pua.stages.len(), 8);
        assert_eq!(
            pua.stages[1],
            Stage {
                number: 2,
                green: vec!["k2".into()],
                red: vec![]
            }
        );
        assert_eq!(pua.starting_stages, vec![2, 6]);
        assert!(pua.interstages.is_empty());
    }

    #[test]
    fn parses_manual_interstages() {
        let src = "$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n\
                   $STARTING_STAGE\n$\nstage_1\n\
                   $INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n< comment >\n$- - -\n K1 -127 0\n K2 3 127\n\
                   $INTERSTAGE ----\nInterstage_number : 12\nlength : 10\nfrom stage : 2\nto stage : 1\n$- - -\n K1 5 127\n K2 -127 0\n\
                   $END\n";
        let pua = parse_pua(src).unwrap();
        assert_eq!(pua.stages[0].red, vec!["k2".to_string()]);
        assert_eq!(pua.interstages.len(), 2);
        let a = &pua.interstages[0];
        assert_eq!(
            (a.number, a.length, a.from_stage, a.to_stage),
            (None, 3, 1, 2)
        );
        assert_eq!(
            a.transitions[1],
            Transition {
                signal_group: "k2".into(),
                red_end: 3,
                green_end: 127
            }
        );
        assert_eq!(pua.interstages[1].number, Some(12));
    }

    #[test]
    fn sample_steps_deterministically() {
        let p = parse_vap(fixtures::PROJ1_VAP).unwrap();
        let pua = parse_pua(fixtures::PROJ1_PUA).unwrap();
        let mut m = Machine::new(&p, Some(&pua)).unwrap();
        let mut env = Mock {
            green: vec![2, 6],
            headway10: 40.0,
            ..Mock::default()
        };

        // Step 1: initial greens become early_green, recall phases 4/8 get a call.
        m.step(&mut env).unwrap();
        assert_eq!(m.element("early_green", &[2]), Some(1.0));
        assert_eq!(m.element("early_green", &[6]), Some(1.0));
        assert_eq!(m.element("has_call", &[4]), Some(1.0));
        assert_eq!(m.element("has_call", &[8]), Some(1.0));
        assert_eq!(m.element("has_call", &[1]), Some(0.0));
        assert_eq!(m.element("no_conflict", &[2]), Some(1.0));
        assert_eq!(m.element("no_conflict", &[1]), Some(0.0));
        assert_eq!(m.element("confl_call", &[2]), Some(1.0));
        assert_eq!(m.var("sim_timer"), 0.0);
        assert!(env.log.is_empty());

        // Step 2: min green reached, gap out on 2 and 6 -> red, 4 and 8 imminent.
        env.t_green = 30.0;
        m.step(&mut env).unwrap();
        assert_eq!(m.var("sim_timer"), 0.1);
        assert_eq!(env.log, ["sg_red(2)", "sg_red(6)"]);
        assert_eq!(m.element("ext_green", &[2]), Some(0.0));
        assert_eq!(m.element("early_green", &[2]), Some(0.0));
        assert_eq!(m.element("imminent", &[4]), Some(1.0));
        assert_eq!(m.element("imminent", &[8]), Some(1.0));
        assert_eq!(m.element("imminent", &[1]), Some(0.0));

        // Same inputs, same results.
        let mut m2 = Machine::new(&p, Some(&pua)).unwrap();
        let mut env2 = Mock {
            green: vec![2, 6],
            headway10: 40.0,
            ..Mock::default()
        };
        m2.step(&mut env2).unwrap();
        env2.t_green = 30.0;
        m2.step(&mut env2).unwrap();
        assert_eq!(m.arrays, m2.arrays);
        assert_eq!(m.vars, m2.vars);
        assert_eq!(env.log, env2.log);
    }

    #[test]
    fn operator_precedence_follows_manual() {
        let p = parse_vap(
            "PROGRAM p; a := 1 + 2 * 3 = 7; b := (-2 + 3); c := 7 \\ 2; d := 7 % 4; \
             e := NOT 0 AND 1; f := 1 OR 0 = 1; g := Sqrt(16); h := 2 * stage_3.",
        )
        .unwrap();
        let mut m = Machine::new(&p, None).unwrap();
        m.step(&mut NoEnv).unwrap();
        assert_eq!(m.var("a"), 1.0);
        assert_eq!(m.var("b"), -5.0);
        assert_eq!(m.var("c"), 3.0);
        assert_eq!(m.var("d"), 3.0);
        assert_eq!(m.var("e"), 1.0);
        assert_eq!(m.var("f"), 1.0);
        assert_eq!(m.var("g"), 4.0);
        assert_eq!(m.var("h"), 6.0);
    }

    #[test]
    fn timers_count_controller_steps() {
        let p = parse_vap(
            "PROGRAM p; VAP_Frequency 2; IF NOT init THEN Start_at(tm, 1); init := 1 END.",
        )
        .unwrap();
        let mut m = Machine::new(&p, None).unwrap();
        for _ in 0..3 {
            m.step(&mut NoEnv).unwrap();
        }
        assert_eq!(m.var("tm"), 2.0);
    }

    #[test]
    fn rejects_unknown_and_unsupported_constructs() {
        let err = |src: &str| parse_vap(src).unwrap_err();
        assert!(matches!(
            err("PROGRAM p; GOTO x."),
            VapError::Unsupported { .. }
        ));
        assert!(matches!(
            err("PROGRAM p; lbl: x := 1."),
            VapError::Unsupported { .. }
        ));
        assert!(matches!(
            err("PROGRAM p; TRACE(all)."),
            VapError::Unsupported { .. }
        ));
        assert!(matches!(
            err("PROGRAM p; x := Foo(1)."),
            VapError::Syntax { .. }
        ));
        assert!(matches!(
            err("PROGRAM p; x := T_green(i + 1)."),
            VapError::Syntax { .. }
        ));
        assert!(matches!(
            err("PROGRAM p; x := Current_state(1, blue)."),
            VapError::Syntax { .. }
        ));
        assert!(matches!(
            err("PROGRAM p; GOSUB later."),
            VapError::Syntax { .. }
        ));
        assert!(matches!(err("PROGRAM p; x := 1"), VapError::Syntax { .. }));
        assert!(matches!(
            err("PROGRAM p; x := -1."),
            VapError::Syntax { .. }
        ));

        let p = parse_vap("PROGRAM p; Start(t1); t1 := 2.").unwrap();
        assert!(matches!(Machine::new(&p, None), Err(VapError::Semantic(_))));

        let frame = "$SIGNAL_GROUPS\n$\nK1 1\n$FRAME_PLAN\nprogram_number: 1\n$\n9 44 4\n$END\n";
        assert!(matches!(
            parse_pua(frame),
            Err(VapError::Unsupported { .. })
        ));
        assert!(matches!(
            parse_pua("$SIGNAL_GROUPS\n$\nK1 1\n"),
            Err(VapError::Pua { .. })
        ));
        assert!(matches!(
            parse_pua("$STAGES\n$\nstage_1 K9\n$END"),
            Err(VapError::Pua { .. })
        ));
    }
}

/// Verbatim copies (CRLF -> LF) of D:/PROJECT1VISSIM/Proj1.VAP and its PUA file.
#[cfg(test)]
mod fixtures {
    pub const PROJ1_VAP: &str = r##"PROGRAM actuated_8_3inc; /* Actuated control for 8 phases. As distributed, the program is incomplete */
			 /* Version 3a, 2011.11.01, with comment updates 2014.09.13. Uses intergreen to create visible red clearance, 
				uses confl_call[] as condition for leaving early green */

VAP_Frequency 10;	/* Signal control logic to be executed 10 times per s */

/*******************************************************/
/* CONSTANTS */
CONST 
CALLDELAY = 4;	/* in seconds; call will register 1 second AFTER value of CALLDELAY */ 

       /* Note: VAP doesn't distinguish between UPPER CASE and lower case.
          Our convention: UPPER CASE for constants, lower case for variables,
          and First_letter_cap for functions and subroutines */


/*******************************************************/
/* ARRRAYS*/
/* The dimension has to be big enough for all the phases (no penalty for too big) */
/* Note: no need for an array for minGreen, yellow, or intergreen. MinGreen and yellow are entered in VISSIM 
   (Edit controllers), and intergreen is speicified in PUA file. All are accessed by VAP functions */

ARRAY
MAXGREEN[8] = [8, 26, 10, 32, 8, 26, 10, 32],

MINGAP10[8] = [30, 30, 30, 30, 30, 30, 30, 30],
   /* Min gaps are entered in tenths of secs; e.g. 22 means 2.2 seconds */

RECALL[8] = [0,0,0,1,0,0,0,1],  /* Switching logic in this code assumes recall on thru (even) phases, so they 
				   must have recall. Left turn phases (odd) phases can have it or not */

has_call[8],  /* state variables that are our creation */
no_conflict[8],           
confl_call[8],
imminent [8],           
early_green [8],	
ext_green[8],
rest_green[8];

/********************************************************************/

/* SUBROUTINES */

SUBROUTINE Locking_call;
	/* Sets a locking call with a delay of CALLDELAY seconds */
    	/* Implicit inputs: i (signal group), dk (call detector), RECALL[] */ 

IF Current_state(i, red)  THEN      			/* Current state() is a VAP function  */
   IF (RECALL[i] OR Occupancy(dk)) THEN  	/* if RECALL is true, dk's value won't matter */
      has_call[i] := 1;
   END

END.   /* The period ends the subroutine */

/*************************************************************/

/********************************************************************/

/* SUBROUTINES */

SUBROUTINE NONLocking_call;
	/* Sets a locking call with a delay of CALLDELAY seconds */
    	/* Implicit inputs: i (signal group), dk (call detector), RECALL[] */ 

IF Current_state(i, red)  THEN      			/* Current state() is a VAP function  */
   IF RECALL[i] OR Occupancy(dk)  THEN  	/* if RECALL is true, dk's value won't matter */
      has_call[i] := 1;
   ELSE 
      has_call[i] :=0;
   END
END.   /* The period ends the subroutine */


/**********************************************/

SUBROUTINE Imminent_to_ext;
	/* Sets a locking call with a delay of CALLDELAY seconds */
    	/* Implicit inputs: i (signal group), dk (call detector), RECALL[] */ 

IF (imminent[i] AND no_conflict[i]) THEN
   Sg_green(i);  
   early_green[i] := 1;
   imminent[i] := 0;
   has_call[i] := 0;
END;

IF (early_green[i] AND confl_call[i] AND (T_green(i) >= T_green_min(i))) THEN
   early_green[i] := 0;
   ext_green[i] := 1;

END.   /* The period ends the subroutine */


/**********************************************/
/**********************************************/

SUBROUTINE Imminent_to_extLPI;
	/* Sets a locking call with a delay of CALLDELAY seconds */
    	/* Implicit inputs: i (signal group), dk (call detector), RECALL[] */ 

IF (imminent[i] AND no_conflict[i]) THEN
   Start (LPI);
   IF (LPI=4) THEN
   	Sg_green(i);  
   	early_green[i] := 1;
   	imminent[i] := 0;
   	has_call[i] := 0;
   	Stop (LPI);
   	Reset (LPI);
   END
END;

IF (early_green[i] AND confl_call[i] AND (T_green(i) >= T_green_min(i))) THEN
   early_green[i] := 0;
   ext_green[i] := 1;

END.   /* The period ends the subroutine */


/**********************************************/

SUBROUTINE Initialize_early_green;  
	/* Implicit input:  i. Meant to be executed at initialization only */
IF Current_state(i,green) THEN early_green[i] := 1; END.

/**********************************************************************************/

/**********************************************************************************/

/* Execution begins here */

/* Initialize: Any phase initially set to green (specified in pua file) goes into state "early_green." */
/* This block of code is executed for the first 5 seconds of simulation only */

IF sim_timer = 0 THEN START (sim_timer); END; /* VAP knows sim_timer is a timer because START is a timer operator */
IF sim_timer <= 5 THEN
	i := 1; GOSUB Initialize_early_green;   
	i := 2; GOSUB Initialize_early_green;
	i := 3; GOSUB Initialize_early_green;   
	i := 4; GOSUB Initialize_early_green;
	i := 5; GOSUB Initialize_early_green;   
	i := 6; GOSUB Initialize_early_green;
	i := 7; GOSUB Initialize_early_green;   
	i := 8; GOSUB Initialize_early_green;

   
END;
   
/***********************************************************************/
/* The "normal start" for execution is here */ 

/* A. Update calls. Caution: Skip signal groups that have no call detector to avoid a Vissim error */ 
   
   i := 1;   dk := 11;   GOSUB NONLocking_call;    /* dk is the call detector for signal group i */  
   i := 2;   dk := 21;   GOSUB NONLocking_call;
   i := 3;   dk := 31;   GOSUB NONLocking_call;
   i := 4;   dk := 41;   GOSUB Locking_call;
   i := 5;   dk := 51;   GOSUB NONLocking_call;
   i := 6;   dk := 61;   GOSUB NONLocking_call;
   i := 7;   dk := 71;   GOSUB NONLocking_call;
   i := 8;   dk := 81;   GOSUB Locking_call;

/********/
/* B. Update conflict status.  */

no_conflict[1] := 
		Current_state(2,red) * 
		Current_state(3,red) * 
		Current_state(4,red) * 
		Current_state(7,red) * 
		Current_state(8,red) * 
		(Remaining_Intergreen(1) = 0);  /* Intergreen remaining until 1's green may begin */
 
no_conflict[2] :=
		Current_state(1,red) *
		Current_state(3,red) *
		Current_state(4,red) *
		Current_state(7,red) *
		Current_state(8,red) * 
		(Remaining_Intergreen(2) = 0);

no_conflict[3] :=
		Current_state(1,red) *
		Current_state(2,red) *
		Current_state(4,red) *
		Current_state(5,red) *
		Current_state(6,red) * 
		(Remaining_Intergreen(3) = 0);

no_conflict[4] :=
		Current_state(1,red) *
		Current_state(2,red) *
		Current_state(3,red) *
		Current_state(5,red) *
		Current_state(6,red) * 
		(Remaining_Intergreen(4) = 0);

no_conflict[5] :=
		Current_state(3,red) *
		Current_state(4,red) *
		Current_state(6,red) *
		Current_state(7,red) *
		Current_state(8,red) * 
		(Remaining_Intergreen(5) = 0);

no_conflict[6] :=
		Current_state(3,red) *
		Current_state(4,red) *
		Current_state(5,red) *
		Current_state(7,red) *
		Current_state(8,red) * 
		(Remaining_Intergreen(6) = 0);

no_conflict[7] :=
		Current_state(1,red) *
		Current_state(2,red) *
		Current_state(5,red) *
		Current_state(6,red) *
		Current_state(8,red) * 
		(Remaining_Intergreen(7) = 0);

no_conflict[8] :=
		Current_state(1,red) *
		Current_state(2,red) *
		Current_state(5,red) *
		Current_state(6,red) *
		Current_state(7,red) * 
		(Remaining_Intergreen(8) = 0);



confl_call[1] := has_call[2] OR 
		 has_call[3] OR 
		 has_call[4] OR 
		 has_call[7] OR 
		 has_call[8];

confl_call[2] := has_call[1] OR 
		 has_call[3] OR 
		 has_call[4] OR 
		 has_call[7] OR 
		 has_call[8];

confl_call[3] := has_call[1] OR 
		 has_call[2] OR 
		 has_call[4] OR 
		 has_call[5] OR 
		 has_call[6];

confl_call[4] := has_call[1] OR 
		 has_call[2] OR 
		 has_call[3] OR 
		 has_call[5] OR 
		 has_call[6];

confl_call[5] := has_call[3] OR 
		 has_call[4] OR 
		 has_call[6] OR 
		 has_call[7] OR 
		 has_call[8];

confl_call[6] := has_call[3] OR 
		 has_call[4] OR 
		 has_call[5] OR 
		 has_call[7] OR 
		 has_call[8];

confl_call[7] := has_call[1] OR 
		 has_call[2] OR 
		 has_call[5] OR 
		 has_call[6] OR 
		 has_call[8];

confl_call[8] := has_call[1] OR 
		 has_call[2] OR 
		 has_call[5] OR 
		 has_call[6] OR 
		 has_call[7];

/***********************************************************************/
/* The "normal start" for execution is here */ 

/* C. Imminent_toExt. Caution: Skip signal groups that have no call detector to avoid a Vissim error */ 
   
   i := 1;   dk := 11;   GOSUB Imminent_to_ext;    /* dk is the call detector for signal group i */  
   i := 2;   dk := 21;   GOSUB Imminent_to_ext;
   i := 3;   dk := 31;   GOSUB Imminent_to_ext;
   i := 4;   dk := 41;   GOSUB Imminent_to_extLPI;
   i := 5;   dk := 51;   GOSUB Imminent_to_ext;
   i := 6;   dk := 61;   GOSUB Imminent_to_ext;
   i := 7;   dk := 71;   GOSUB Imminent_to_ext;
   i := 8;   dk := 81;   GOSUB Imminent_to_extLPI;

/********/

/**********/


/* D. Switching */
/* Basic rule: end green (start red) if a stream and barrier-ending partners are in rest_green */
/* With green end, make the succeeding stream(s) "imminent."  */
/* VISSIM automatically inserts yellow when you invoke the Sg_red() function */



/* Streams 2 & 6: end together at a barrier, yielding to streams 3 and 7.
But if 3 or 7 doesn't have a call, 3 will be skipped in favor of 4 (has recall), and 
7 will be skipped in favor of 8 (has recall). */

IF ((ext_green[2] AND (Headway10(21) > MINGAP10[2])) OR (T_green(2) >= MAXGREEN[2])) AND
     ((ext_green[6] AND (Headway10(61) > MINGAP10[6])) OR (T_green(6) >= MAXGREEN[6]))  THEN

     ext_green[2] := 0;      ext_green[6] := 0;	
         Sg_red(2);	          Sg_red(6);

   IF (has_call[1] OR has_call[5]) THEN 
      imminent[1] := 1; 
      imminent[5] := 1;
   ELSE
      imminent[4] := 1; 
      imminent[8] := 1;              
   END

END;

IF ((ext_green[1] AND (Headway10(11) > MINGAP10[2])) OR (T_green(1) >= MAXGREEN[1])) AND
     ((ext_green[5] AND (Headway10(51) > MINGAP10[5])) OR (T_green(5) >= MAXGREEN[5]))  THEN

     ext_green[1] := 0;      ext_green[5] := 0;	
         Sg_red(1);	          Sg_red(5);
      imminent[4] := 1; 
      imminent[8] := 1;
        
END;

IF ((ext_green[4] AND (Headway10(41) > MINGAP10[4])) OR (T_green(4) >= MAXGREEN[4])) AND
     ((ext_green[8] AND (Headway10(81) > MINGAP10[8])) OR (T_green(8) >= MAXGREEN[8]))  THEN

     ext_green[4] := 0;      ext_green[8] := 0;	
         Sg_red(4);	          Sg_red(8);

   IF (has_call[3] OR has_call[7]) THEN 
      imminent[3] := 1; 
      imminent[7] := 1;
   ELSE
      imminent[2] := 1; 
      imminent[6] := 1;        
   END
END;

/* Stream 5: no barrier, followed by stream 2=6 (which has recall). */

IF ((ext_green[3] AND (Headway10(31) > MINGAP10[3])) OR (T_green(3) >= MAXGREEN[3])) AND
     ((ext_green[7] AND (Headway10(71) > MINGAP10[7])) OR (T_green(7) >= MAXGREEN[7]))  THEN

     ext_green[3] := 0;      ext_green[7] := 0;	
         Sg_red(3);	          Sg_red(7);
      imminent[2] := 1; 
      imminent[6] := 1;
              

END.
"##;

    pub const PROJ1_PUA: &str = r##"$SIGNAL_GROUPS
VAP     VISSIM
$
K1           1
K2           2
K3           3
K4           4
K5           5
K6           6
K7           7
K8           8

$IGM
Intergreen matrix. (Note: in a PUA file, anything between the keyword (in this case,
IGM) and the following $ is considered a comment.) IGM is a way to get red clearance 
to be displayed. Intergreen from i to j should equal i's (yellow + red clearance), if i 
and j are in conflict. If there is no conflict, use -127. Must be integer.
$
	K1	K2	K3	K4	K5	K6	K7	K8
K1 	-127	6	6	5	-127	-127	6	5	
K2	6	-127	6	5	-127	-127	6	5
K3	6	6	-127	5	6	6	-127	-127
K4	5	5	5	-127	5	5	-127	-127	
K5 	-127	-127	6	5	-127	6	6	5	
K6	-127	-127	6	5	6	-127	6	5	
K7	6	6	-127	-127	6	6	-127	5
K8	5	5	-127	-127	5	5	5	-127


$STAGES
$
Stage_1      K1 
Stage_2      K2
Stage_3      K3
Stage_4      K4
Stage_5      K5
Stage_6      K6
Stage_7      K7
Stage_8      K8

$STARTING_STAGE
$ 
Stage_2
Stage_6
$END"##;
}
