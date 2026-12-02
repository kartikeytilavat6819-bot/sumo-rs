#!/usr/bin/env python3
"""Deterministic signalized runner for the VISSIM Project1 controller.

Reads Proj1.VAP and its PUA file (and, if present, Project1.inpx for the Vissim
signal-group timings and detector ports), runs the controller logic tick by tick
and writes the signal-group displays over time to CSV.

Behavioural reference (formulas and evaluation order are kept identical):
  crates/vissim_w74/src/vap.rs           parse_vap, parse_pua, Machine
  crates/vissim_w74/src/vap_runtime.rs   Controller, VapRuntime
  crates/vissim_w74/src/rbc_runtime.rs   RbcRuntime
  crates/vissim_w74/src/signal_engine.rs SignalEngine (time grid, RBC display mapping)

The crate exposes no Python bindings (no pyo3, no binary), so this file is a pure
standard-library port. If a module ``vissim_w74`` with ``run_signalized`` ever
becomes importable, ``--backend auto`` uses it instead.

Usage:
  python run_signalized.py --out states.csv                  # 3600 s, empty approaches
  python run_signalized.py --demand periodic:11=20,21=3 --out s.csv
  python run_signalized.py --detectors det.csv --out s.csv   # recorded detector inputs
  python run_signalized.py --engine rbc --out s.csv          # ring-barrier engine
  python run_signalized.py --self-test                       # replays the Rust unit tests
"""

import argparse
import csv
import math
import os
import sys
import xml.etree.ElementTree as ET

PROJECT_DIR = r"D:\PROJECT1VISSIM"
DEFAULT_VAP = os.path.join(PROJECT_DIR, "Proj1.VAP")
DEFAULT_PUA = os.path.join(PROJECT_DIR, "8_phases_2_puafile (1).pua")
DEFAULT_INPX = os.path.join(PROJECT_DIR, "Project1.inpx")

# Project1.inpx signal controller 1 (used when the .inpx is not available):
# sg -> (amber, red_amber, min_green, min_red) in seconds.
PROJECT1_TIMINGS = {
    1: (3.0, 0.0, 6.0, 0.0),
    2: (3.5, 0.0, 8.0, 0.0),
    3: (3.0, 0.0, 6.0, 0.0),
    4: (3.5, 0.0, 8.0, 0.0),
    5: (3.0, 0.0, 6.0, 0.0),
    6: (3.5, 0.0, 8.0, 0.0),
    7: (3.0, 0.0, 6.0, 0.0),
    8: (3.5, 0.0, 8.0, 0.0),
}
PROJECT1_PORTS = [11, 21, 31, 41, 51, 61, 71, 81]
# Call detector of each signal group, as wired by the GOSUB lines of Proj1.VAP (dk := 10*i + 1).
PROJECT1_DETECTOR_GROUPS = {10 * i + 1: i for i in range(1, 9)}
# Headway reported by an approach that has not seen a vehicle (the Rust test's empty-approach input).
EMPTY_HEADWAY = 10.0

MAX_COMMANDS = 1_000_000
MAX_GOSUB_DEPTH = 1_000


class VapError(Exception):
    pass


def rust_round(x):
    """f64::round: half away from zero."""
    a = abs(x)
    f = math.floor(a)
    r = f + 1.0 if a - f >= 0.5 else f
    return math.copysign(r, x)


def truth(b):
    return 1.0 if b else 0.0


def fmt_num(v):
    """Rust `{}` formatting of an f64 (no trailing `.0`)."""
    if v == math.floor(v) and abs(v) < 1e16:
        return str(int(v))
    return repr(v)


# ---------------------------------------------------------------- signal displays (vap.rs)

AMBER, AMBER_F, GREEN_AMBER, GREEN, GREEN_F, RED_GREEN_F, RED, RED_F, RED_AMBER, OFF_RED, OFF = (
    "Amber", "AmberFlashing", "GreenAmber", "Green", "GreenFlashing", "RedGreenFlashing",
    "Red", "RedFlashing", "RedAmber", "OffRed", "Off",
)
DISPLAY_NAMES = {
    "amber": AMBER, "amber_f": AMBER_F, "greenamber": GREEN_AMBER, "green": GREEN,
    "green_f": GREEN_F, "redgreen_f": RED_GREEN_F, "red": RED, "red_f": RED_F,
    "redamber": RED_AMBER, "off_red": OFF_RED, "off": OFF,
}

# (English long name, short name, parameter count), manual 3.9.
BUILTINS = [
    ("presence", "call", 1), ("detection", "det", 1), ("occup_rate", "occr", 1),
    ("occupancy", "occt", 1), ("occupancy10", "occt10", 1), ("any_interstage_active", "aia", 0),
    ("veh_length", "v_l", 1), ("velocity", "v", 1), ("rear_ends", "r_e", 1),
    ("front_ends", "f_e", 1), ("headway", "hdw", 1), ("headway10", "hdw10", 1),
    ("in_frame", "infr", 1), ("clear_rear_ends", "cre", 1), ("clear_front_ends", "cfe", 1),
    ("marker_get", "mget", 1), ("marker_put", "mput", 2), ("parameter", "par", 1),
    ("stage_active", "stga", 1), ("stage_duration", "stgt", 1), ("prog_active", "pact", 0),
    ("record_value", "recval", 2), ("interstage", "ist", 2), ("interstage_length", "isl", 2),
    ("interstage_active", "isa", 2), ("interstage_duration", "isd", 2),
    ("remaining_intergreen", "rig", 1), ("set_sg", "ssg", 2), ("set_sg_direct", "ssgd", 2),
    ("set_prog", "sprg", 1), ("set_route", "srou", 3), ("set_stop_time_dist", "sst", 3),
    ("set_cycle_second", "sett", 1), ("set_des_speed", "sdsp", 3), ("sg_green", "setg", 1),
    ("sg_red", "setr", 1), ("current_state", "cst", 2), ("desired_state", "dst", 2),
    ("sqrt", "", 1), ("t_free", "tf", 1), ("t_green", "tg", 1), ("t_green_min", "tgmin", 1),
    ("t_red", "tr", 1), ("t_red_min", "trmin", 1), ("t_stop", "ts", 1), ("tele_count", "tecnt", 0),
    ("tele_delay", "tedel", 1), ("tele_course", "tecrs", 1), ("tele_line", "telin", 1),
    ("tele_calling_point", "tecpt", 1), ("tele_passengers", "tepas", 1), ("tele_prio", "tepri", 1),
    ("tele_route", "terou", 1), ("tele_man_direction", "tedir", 1), ("tele_tram_length", "telng", 1),
    ("p_interstage", "pis", 2), ("p_interstage_length", "pisl", 1), ("p_interstage_active", "pisa", 1),
    ("p_interstage_duration", "pist", 1), ("cycle_second", "t", 0), ("cycle_second_between", "csb", 3),
    ("cycle_time", "tc", 0), ("v2i_blinker", "", 1), ("v2i_count", "", 0), ("v2i_destmaplane", "", 1),
    ("v2i_distance", "", 1), ("v2i_latitude_wgs84", "", 1), ("v2i_longitude_wgs84", "", 1),
    ("v2i_maplane", "", 1), ("v2i_off", "", 0), ("v2i_on", "", 0), ("v2i_prio", "", 1),
    ("v2i_pt_line", "", 1), ("v2i_pt_part_route", "", 1), ("v2i_pt_rout_dec", "", 1),
    ("v2i_speed", "", 1), ("v2i_traveltime", "", 1), ("v2i_type", "", 1), ("v2i_vehicle", "", 1),
    ("intergreen", "intg", 2), ("test_intergreen", "tig", 1),
]
DISPLAY_FUNCS = ("current_state", "desired_state", "set_sg", "set_sg_direct")
KEYWORDS = (
    "program", "vap_frequency", "const", "array", "subroutine", "if", "then", "else", "end",
    "gosub", "goto", "wait_at", "until", "trace", "notrace", "and", "or", "not",
)


def builtin(name):
    for long, short, arity in BUILTINS:
        if long == name or (short and short == name):
            return long, arity
    return None


# ---------------------------------------------------------------- lexer (vap.rs lex)

ASCII_WS = " \t\n\x0c\r"


def lex(src):
    i, line, out, n = 0, 1, [], len(src)
    while i < n:
        c = src[i]
        if c == "\n":
            line += 1
            i += 1
            continue
        if c in ASCII_WS:
            i += 1
            continue
        if c == "/" and i + 1 < n and src[i + 1] == "*":
            start = line
            i += 2
            while True:
                if i + 1 >= n:
                    raise VapError(f"line {start}: unterminated comment")
                if src[i] == "*" and src[i + 1] == "/":
                    i += 2
                    break
                if src[i] == "\n":
                    line += 1
                i += 1
            continue
        if c.isascii() and c.isalpha():
            s = i
            while i < n and src[i].isascii() and (src[i].isalnum() or src[i] == "_"):
                i += 1
            ident = src[s:i]
            if len(ident) > 32:
                raise VapError(f"line {line}: identifier longer than 32 characters: {ident}")
            out.append((("id", ident.lower()), line))
            continue
        if c.isascii() and c.isdigit():
            s = i
            while i < n and src[i].isascii() and src[i].isdigit():
                i += 1
            real = False
            if i + 1 < n and src[i] == "." and src[i + 1].isascii() and src[i + 1].isdigit():
                real = True
                i += 1
                while i < n and src[i].isascii() and src[i].isdigit():
                    i += 1
            text = src[s:i]
            v = float(text)
            if not real and v > 2147483647.0:
                raise VapError(f"line {line}: integer {text} out of range (append '.0' for a real)")
            out.append((("num", v), line))
            continue
        nxt = src[i + 1] if i + 1 < n else ""
        two = c + nxt
        if two == ":=":
            tok, ln = ("assign", None), 2
        elif two in ("<=", "<>", ">="):
            tok, ln = ("op", two), 2
        elif c in ":;,.()[]":
            tok, ln = ({":": "colon", ";": "semi", ",": "comma", ".": "dot", "(": "lparen",
                        ")": "rparen", "[": "lbrack", "]": "rbrack"}[c], None), 1
        elif c in "<>=+-*/%\\":
            tok, ln = ("op", c), 1
        else:
            raise VapError(f"line {line}: unexpected character '{c}'")
        out.append((tok, line))
        i += ln
    out.append((("eof", None), line))
    return out


def desc(t):
    kind, v = t
    if kind == "id":
        return f"'{v}'"
    if kind == "num":
        return f"'{fmt_num(v)}'"
    if kind == "op":
        return f"'{v}'"
    return {"assign": "':='", "colon": "':'", "semi": "';'", "comma": "','", "dot": "'.'",
            "lparen": "'('", "rparen": "')'", "lbrack": "'['", "rbrack": "']'",
            "eof": "end of file"}[kind]


# ---------------------------------------------------------------- parser (vap.rs Parser)
# AST: expressions are tuples
#   ("num", v) ("var", name) ("elem", name, [idx]) ("call", func, [args]) ("not", e) ("neg", e)
#   ("bin", op, l, r); call args are ("expr", e) or ("display", d)
# statements: ("assign", name, [idx], e) ("if", cond, then, otherwise) ("gosub", k)
#   ("timer", op, name, start_expr_or_None) ("call", func, [args])

class VapProgram:
    def __init__(self, name, frequency, constants, arrays, subroutines, main):
        self.name = name
        self.frequency = frequency
        self.constants = constants      # [(name, value)]
        self.arrays = arrays            # [(name, dims, init)]
        self.subroutines = subroutines  # [(name, body)]
        self.main = main


class Parser:
    def __init__(self, toks):
        self.toks = toks
        self.pos = 0
        self.subs = []

    def peek(self):
        return self.toks[self.pos][0]

    def line(self):
        return self.toks[self.pos][1]

    def bump(self):
        t = self.toks[self.pos][0]
        if self.pos + 1 < len(self.toks):
            self.pos += 1
        return t

    def err(self, msg, line=None):
        return VapError(f"line {self.line() if line is None else line}: {msg}")

    def is_kw(self, kw):
        return self.peek() == ("id", kw)

    def is_tok(self, kind, v=None):
        return self.peek() == (kind, v)

    def expect(self, kind, what, v=None):
        if self.peek() == (kind, v):
            self.bump()
        else:
            raise self.err(f"expected {what}, found {desc(self.peek())}")

    def expect_kw(self, kw):
        if self.is_kw(kw):
            self.bump()
        else:
            raise self.err(f"expected {kw.upper()}, found {desc(self.peek())}")

    def ident(self, what):
        t = self.peek()
        if t[0] == "id" and t[1] not in KEYWORDS:
            self.bump()
            return t[1]
        raise self.err(f"expected {what}, found {desc(t)}")

    def number(self):
        line = self.line()
        t = self.bump()
        if t[0] == "num":
            return t[1]
        raise self.err(f"expected a number, found {desc(t)}", line)

    def program(self):
        self.expect_kw("program")
        name = self.ident("program name")
        self.expect("semi", "';'")
        frequency = 1
        if self.is_kw("vap_frequency"):
            self.bump()
            line = self.line()
            t = self.bump()
            if t[0] == "num" and t[1] == math.floor(t[1]) and 1.0 <= t[1] <= 10.0:
                frequency = int(t[1])
            else:
                raise self.err("VAP_Frequency must be an integer between 1 and 10", line)
            self.expect("semi", "';'")
        declared = []

        def check_new(line, n):
            if n in declared:
                raise self.err(f"{n} declared twice", line)
            declared.append(n)

        constants = []
        if self.is_kw("const"):
            self.bump()
            while True:
                line = self.line()
                n = self.ident("constant name")
                check_new(line, n)
                self.expect("op", "'='", "=")
                constants.append((n, self.number()))
                if self.is_tok("comma"):
                    self.bump()
                    continue
                self.expect("semi", "',' or ';'")
                break

        arrays = []
        if self.is_kw("array"):
            self.bump()
            while True:
                line = self.line()
                name_ = self.ident("array name")
                check_new(line, name_)
                self.expect("lbrack", "'['")
                dims = [self.dim()]
                if self.is_tok("comma"):
                    self.bump()
                    dims.append(self.dim())
                self.expect("rbrack", "']' (arrays have one or two dimensions)")
                size = 1
                for d in dims:
                    size *= d
                init = [0.0] * size
                if self.is_tok("op", "="):
                    self.bump()
                    if len(dims) == 1:
                        self.number_list(init, 0, size)
                    else:
                        cols = dims[1]
                        self.expect("lbrack", "'['")
                        r = 0
                        while True:
                            if r >= dims[0]:
                                raise self.err(f"too many rows for {name_}")
                            self.number_list(init, r * cols, (r + 1) * cols)
                            r += 1
                            if self.is_tok("comma"):
                                self.bump()
                            else:
                                break
                        self.expect("rbrack", "']'")
                arrays.append((name_, dims, init))
                if self.is_tok("comma"):
                    self.bump()
                    continue
                self.expect("semi", "',' or ';'")
                break

        subroutines = []
        while self.is_kw("subroutine"):
            self.bump()
            line = self.line()
            sname = self.ident("subroutine name")
            if sname in self.subs:
                raise self.err(f"subroutine {sname} defined twice", line)
            self.expect("semi", "';'")
            self.subs.append(sname)  # pushed before the body: recursion is allowed
            body = self.stmt_list()
            self.expect("dot", "'.' (end of subroutine)")
            subroutines.append((sname, body))

        main = self.stmt_list()
        self.expect("dot", "'.' (end of program)")
        if self.peek()[0] != "eof":
            raise self.err(f"text after program end: {desc(self.peek())}")
        return VapProgram(name, frequency, constants, arrays, subroutines, main)

    def dim(self):
        line = self.line()
        t = self.bump()
        if t[0] == "num" and t[1] == math.floor(t[1]) and t[1] >= 1.0:
            return int(t[1])
        raise self.err(f"expected an array size, found {desc(t)}", line)

    def number_list(self, out, lo, hi):
        self.expect("lbrack", "'['")
        k = lo
        while True:
            line = self.line()
            v = self.number()
            if k >= hi:
                raise self.err("too many initial values for array", line)
            out[k] = v
            k += 1
            if self.is_tok("comma"):
                self.bump()
            else:
                break
        self.expect("rbrack", "',' or ']'")

    def stmt_list(self):
        out = []
        while True:
            while self.is_tok("semi"):
                self.bump()
            if self.at_list_end():
                return out
            out.append(self.stmt())
            if not (self.is_tok("semi") or self.at_list_end()):
                raise self.err(f"expected ';', found {desc(self.peek())}")

    def at_list_end(self):
        return self.is_kw("end") or self.is_kw("else") or self.peek()[0] in ("dot", "eof")

    def stmt(self):
        line = self.line()
        t = self.peek()
        if t[0] != "id":
            raise self.err(f"expected a statement, found {desc(t)}", line)
        name = t[1]
        if name == "if":
            self.bump()
            cond = self.expr()
            self.expect_kw("then")
            then = self.stmt_list()
            otherwise = []
            if self.is_kw("else"):
                self.bump()
                otherwise = self.stmt_list()
            self.expect_kw("end")
            return ("if", cond, then, otherwise)
        if name == "gosub":
            self.bump()
            n = self.ident("subroutine name")
            if n in self.subs:
                return ("gosub", self.subs.index(n))
            raise self.err(f"GOSUB to undefined subroutine {n}", line)
        if name in ("goto", "wait_at", "trace", "notrace"):
            raise self.err(f"{name.upper()} is not supported", line)
        if name in ("start", "start_at", "stop", "reset", "rst"):
            self.bump()
            op = {"start": "start", "start_at": "start_at", "stop": "stop"}.get(name, "reset")
            self.expect("lparen", "'('")
            timer = self.ident("timer variable")
            start = None
            if op == "start_at":
                self.expect("comma", "','")
                start = self.arg()
            self.expect("rparen", "')'")
            return ("timer", op, timer, start)
        if name in KEYWORDS:
            raise self.err(f"unexpected keyword {name.upper()}", line)
        self.bump()
        if self.is_tok("colon"):
            raise self.err("jump label is not supported", line)
        if self.is_tok("assign") or self.is_tok("lbrack"):
            if builtin(name) is not None:
                raise self.err(f"cannot assign to function {name}", line)
            indices = self.index_list() if self.is_tok("lbrack") else []
            self.expect("assign", "':='")
            value = self.expr()
            return ("assign", name, indices, value)
        func, args = self.call_after_name(line, name)
        return ("call", func, args)

    def index_list(self):
        self.expect("lbrack", "'['")
        idx = [self.expr()]
        if self.is_tok("comma"):
            self.bump()
            idx.append(self.expr())
        self.expect("rbrack", "']'")
        return idx

    def call_after_name(self, line, name):
        b = builtin(name)
        if b is None:
            raise self.err(f"unknown function or command {name}", line)
        func, arity = b
        args = []
        if arity > 0:
            self.expect("lparen", "'('")
            while True:
                if func in DISPLAY_FUNCS and len(args) == 1:
                    l = self.line()
                    d = self.ident("signal display")
                    if d not in DISPLAY_NAMES:
                        raise self.err(f"unknown signal display {d}", l)
                    args.append(("display", DISPLAY_NAMES[d]))
                else:
                    args.append(("expr", self.arg()))
                if self.is_tok("comma"):
                    self.bump()
                else:
                    break
            self.expect("rparen",
                        "',' or ')' (function parameters must be numbers, constants, variables or functions)")
        if len(args) != arity:
            raise self.err(f"{name} expects {arity} parameter(s), got {len(args)}", line)
        return func, args

    def arg(self):
        if self.peek()[0] in ("num", "id"):
            return self.primary()
        raise self.err("function parameters must be numbers, constants, variables or functions, "
                       f"found {desc(self.peek())}")

    def expr(self):
        return self.binary(2)

    # Operator levels from manual 3.2: 2 comparison, 3 OR + -, 4 AND * / % \.
    _OPS = {("=", 2): "eq", ("<>", 2): "ne", ("<", 2): "lt", ("<=", 2): "le", (">", 2): "gt",
            (">=", 2): "ge", ("+", 3): "add", ("-", 3): "sub", ("*", 4): "mul", ("/", 4): "div",
            ("%", 4): "mod", ("\\", 4): "intdiv"}

    def binop(self, level):
        kind, v = self.peek()
        if kind == "op":
            return self._OPS.get((v, level))
        if kind == "id":
            if v == "or" and level == 3:
                return "or"
            if v == "and" and level == 4:
                return "and"
        return None

    def binary(self, level):
        l = self.unary() if level == 4 else self.binary(level + 1)
        while True:
            op = self.binop(level)
            if op is None:
                return l
            self.bump()
            r = self.unary() if level == 4 else self.binary(level + 1)
            l = ("bin", op, l, r)

    def unary(self):
        if self.is_kw("not"):
            self.bump()
            return ("not", self.unary())
        return self.primary()

    def primary(self):
        line = self.line()
        t = self.bump()
        if t[0] == "num":
            return ("num", t[1])
        if t[0] == "lparen":
            # Unary minus has the lowest precedence and needs parentheses: (-a + b) = -(a + b).
            if self.is_tok("op", "-"):
                self.bump()
                e = ("neg", self.expr())
            else:
                e = self.expr()
            self.expect("rparen", "')'")
            return e
        if t[0] == "id":
            name = t[1]
            if name in KEYWORDS:
                raise self.err(f"unexpected keyword {name.upper()}", line)
            if self.is_tok("lbrack"):
                return ("elem", name, self.index_list())
            if builtin(name) is not None or self.is_tok("lparen"):
                func, args = self.call_after_name(line, name)
                return ("call", func, args)
            return ("var", name)
        raise self.err(f"expected an expression, found {desc(t)}", line)


def parse_vap(src):
    return Parser(lex(src)).program()


# ---------------------------------------------------------------- PUA (vap.rs parse_pua)

class Pua:
    def __init__(self):
        self.signal_groups = []   # [(label, number)]
        self.intergreen = None    # [[int]] in signal_groups order
        self.stages = []          # [{"number", "green": [labels], "red": [labels]}]
        self.starting_stages = []
        self.interstages = []     # [{"number", "length", "from", "to", "transitions": [(sg, red_end, green_end)]}]

    def sg(self, line, label):
        l = label.lower()
        if any(g[0] == l for g in self.signal_groups):
            return l
        raise VapError(f"PUA line {line}: unknown signal group {label}")


def _pua_int(line, s, unsigned=False):
    try:
        v = int(s, 10)
    except ValueError:
        raise VapError(f"PUA line {line}: expected a number, found '{s}'") from None
    if unsigned and v < 0:
        raise VapError(f"PUA line {line}: expected a number, found '{s}'")
    return v


def _stage_no(line, tok):
    low = tok.lower()
    if not low.startswith("stage_"):
        raise VapError(f"PUA line {line}: expected stage_<no>, found '{tok}'")
    return _pua_int(line, low[len("stage_"):], unsigned=True)


def _rust_lines(src):
    parts = src.split("\n")
    if parts and parts[-1] == "":
        parts.pop()
    return [p[:-1] if p.endswith("\r") else p for p in parts]


def parse_pua(src):
    lines = [(i + 1, l.strip()) for i, l in enumerate(_rust_lines(src))]
    pua = Pua()
    k = 0
    while k < len(lines):
        ln, l = lines[k]
        k += 1
        if not l:
            continue
        if not l.startswith("$"):
            raise VapError(f"PUA line {ln}: expected a $SECTION keyword, found '{l}'")
        head = l[1:]
        kw = ""
        for ch in head:
            if ch.isspace() or ch == "-":
                break
            kw += ch
        kw = kw.upper()
        if kw == "END":
            return pua
        if kw in ("FRAME_PLAN", "PARAMETER"):
            raise VapError(f"PUA line {ln}: PUA section ${kw} is not supported")
        if kw not in ("SIGNAL_GROUPS", "IGM", "STAGES", "STARTING_STAGE", "INTERSTAGE"):
            raise VapError(f"PUA line {ln}: unknown PUA section '${kw}'")
        header_start = k
        while k < len(lines) and not lines[k][1].startswith("$"):
            k += 1
        if k == len(lines):
            raise VapError(f"PUA line {ln}: section ${kw} has no '$' line before its data")
        header = lines[header_start:k]
        k += 1
        data_start = k
        while k < len(lines) and not lines[k][1].startswith("$"):
            k += 1
        data = [(n, t.split()) for n, t in lines[data_start:k] if t]

        if kw == "SIGNAL_GROUPS":
            for n, t in data:
                if len(t) != 2:
                    raise VapError(f"PUA line {n}: expected '<label> <signal group number>'")
                label, number = t
                if not (label[0].isascii() and label[0].isalpha()):
                    raise VapError(f"PUA line {n}: signal group label must start with a letter: {label}")
                label = label.lower()
                if any(g[0] == label for g in pua.signal_groups):
                    raise VapError(f"PUA line {n}: signal group {label} defined twice")
                pua.signal_groups.append((label, _pua_int(n, number, unsigned=True)))
        elif kw == "IGM":
            count = len(pua.signal_groups)
            if count == 0:
                raise VapError(f"PUA line {ln}: $IGM requires $SIGNAL_GROUPS first")
            rows = data[1:]  # first data line holds ignored column headers
            if len(rows) != count:
                raise VapError(f"PUA line {ln}: $IGM needs {count} rows, found {len(rows)}")
            matrix = []
            for r, (n, t) in enumerate(rows):
                expected = pua.signal_groups[r][0]
                if t[0].lower() != expected or len(t) != count + 1:
                    raise VapError(f"PUA line {n}: $IGM row must be '{expected}' and {count} values")
                matrix.append([_pua_int(n, v) for v in t[1:]])
            pua.intergreen = matrix
        elif kw == "STAGES":
            for n, t in data:
                groups = [pua.sg(n, g) for g in t[1:]]
                if t[0].lower() == "red":
                    if pua.stages and not pua.stages[-1]["red"]:
                        pua.stages[-1]["red"] = groups
                    else:
                        raise VapError(f"PUA line {n}: 'red' line must follow a stage line")
                else:
                    number = _stage_no(n, t[0])
                    if any(s["number"] == number for s in pua.stages):
                        raise VapError(f"PUA line {n}: stage {number} defined twice")
                    pua.stages.append({"number": number, "green": groups, "red": []})
        elif kw == "STARTING_STAGE":
            for n, t in data:
                if len(t) != 1:
                    raise VapError(f"PUA line {n}: expected one stage_<no> per line")
                number = _stage_no(n, t[0])
                if not any(s["number"] == number for s in pua.stages):
                    raise VapError(f"PUA line {n}: starting stage {number} is not defined")
                pua.starting_stages.append(number)
        else:
            number = length = frm = to = None
            for hl, h in header:
                if to is not None:
                    break
                if not h:
                    continue
                if ":" not in h:
                    raise VapError(f"PUA line {hl}: expected '<keyword> : <value>', found '{h}'")
                key, val = h.split(":", 1)
                key = key.strip().lower()
                v = _pua_int(hl, val.strip(), unsigned=True)
                if key.startswith("length"):
                    length = v
                elif key == "from stage":
                    frm = v
                elif key == "to stage":
                    to = v
                elif key == "interstage_number":
                    number = v
                else:
                    raise VapError(f"PUA line {hl}: unknown interstage keyword '{key}'")
            if length is None or frm is None or to is None:
                raise VapError(f"PUA line {ln}: $INTERSTAGE needs length, from stage and to stage")
            transitions = []
            for n, t in data:
                if len(t) != 3:
                    raise VapError(f"PUA line {n}: expected '<signal group> <red end> <green end>'")
                transitions.append((pua.sg(n, t[0]), _pua_int(n, t[1]), _pua_int(n, t[2])))
            pua.interstages.append({"number": number, "length": length, "from": frm, "to": to,
                                    "transitions": transitions})
    raise VapError(f"PUA line {len(lines)}: missing $END")


# ---------------------------------------------------------------- interpreter (vap.rs Machine)

class Timer:
    """Timer value = base + ticks / frequency."""
    __slots__ = ("base", "ticks", "running")

    def __init__(self, base=0.0, ticks=0, running=False):
        self.base, self.ticks, self.running = base, ticks, running

    def value(self, frequency):
        return self.base + self.ticks / frequency


def _walk(stmts, timers, assigned):
    for s in stmts:
        if s[0] == "assign":
            assigned.add(s[1])
        elif s[0] == "if":
            _walk(s[2], timers, assigned)
            _walk(s[3], timers, assigned)
        elif s[0] == "timer":
            timers.add(s[2])


class Machine:
    def __init__(self, program, pua=None):
        self.program = program
        self.constants = dict(program.constants)
        for label, number in (pua.signal_groups if pua else []):
            if label in self.constants:
                raise VapError(f"constant {label} clashes with a PUA signal group")
            self.constants[label] = float(number)
        timer_names, assigned = set(), set()
        _walk(program.main, timer_names, assigned)
        for _, body in program.subroutines:
            _walk(body, timer_names, assigned)
        both = sorted(timer_names & assigned)
        if both:
            raise VapError(f"timer variable {both[0]} is assigned a value")
        for n in sorted(assigned) + sorted(timer_names):
            if n in self.constants:
                raise VapError(f"constant {n} cannot be changed")
        self.vars = {}
        self.arrays = {name: (list(dims), list(init)) for name, dims, init in program.arrays}
        self.timers = {n: Timer() for n in sorted(timer_names)}
        self.budget = 0
        self.depth = 0

    def step(self, env):
        for t in self.timers.values():
            if t.running:
                t.ticks += 1
        self.budget = MAX_COMMANDS
        self.depth = 0
        self.exec(self.program.main, env)

    def var(self, name):
        try:
            return self.read_var(name.lower())
        except VapError:
            return 0.0

    def element(self, name, idx):
        a = self.arrays.get(name.lower())
        if a is None:
            return None
        dims, data = a
        if len(idx) != len(dims) or any(i == 0 or i > d for i, d in zip(idx, dims)):
            return None
        off = 0
        for i, d in zip(idx, dims):
            off = off * d + (i - 1)
        return data[off]

    def exec(self, stmts, env):
        for s in stmts:
            if self.budget == 0:
                raise VapError(f"more than {MAX_COMMANDS} commands in one controller time step")
            self.budget -= 1
            kind = s[0]
            if kind == "assign":
                v = self.eval(s[3], env)
                self.store(s[1], s[2], v, env)
            elif kind == "if":
                c = self.eval(s[1], env)
                self.exec(s[2] if c != 0.0 else s[3], env)
            elif kind == "gosub":
                if self.depth >= MAX_GOSUB_DEPTH:
                    raise VapError(f"subroutines nested deeper than {MAX_GOSUB_DEPTH}")
                self.depth += 1
                self.exec(self.program.subroutines[s[1]][1], env)
                self.depth -= 1
            elif kind == "timer":
                _, op, name, start = s
                v = self.eval(start, env) if start is not None else 0.0
                frequency = self.program.frequency
                t = self.timers[name]
                if op == "start":
                    t.running = True
                elif op == "start_at":
                    self.timers[name] = Timer(v, 0, True)
                elif op == "stop":
                    self.timers[name] = Timer(t.value(frequency), 0, False)
                else:
                    self.timers[name] = Timer(0.0, 0, t.running)
            else:
                self.call(s[1], s[2], env)

    def read_var(self, name):
        if name in self.constants:
            return self.constants[name]
        if name.startswith("stage_"):
            d = name[len("stage_"):]
            if d.isascii() and d.isdigit() and int(d) < 2 ** 32 and 1 <= int(d) <= 999:
                return float(int(d))
        if name in self.timers:
            return self.timers[name].value(self.program.frequency)
        if name in self.arrays:
            raise VapError(f"array {name} used without index")
        return self.vars.get(name, 0.0)

    def offset(self, name, idx, env):
        if name not in self.arrays:
            raise VapError(f"{name} is not an array")
        dims = self.arrays[name][0]
        if len(dims) != len(idx):
            raise VapError(f"{name} has {len(dims)} dimension(s)")
        off = 0
        for e, d in zip(idx, dims):
            i = self.eval(e, env)
            if i != math.floor(i) or i < 1.0 or i > float(d):
                raise VapError(f"index {fmt_num(i)} out of range 1..{d} for {name}")
            off = off * d + (int(i) - 1)
        return off

    def store(self, name, indices, v, env):
        if not indices:
            if name in self.arrays:
                raise VapError(f"array {name} assigned without index")
            self.vars[name] = v
            return
        off = self.offset(name, indices, env)
        self.arrays[name][1][off] = v

    def eval(self, e, env):
        kind = e[0]
        if kind == "num":
            return e[1]
        if kind == "var":
            return self.read_var(e[1])
        if kind == "elem":
            off = self.offset(e[1], e[2], env)
            return self.arrays[e[1]][1][off]
        if kind == "call":
            return self.call(e[1], e[2], env)
        if kind == "not":
            return truth(self.eval(e[1], env) == 0.0)
        if kind == "neg":
            return -self.eval(e[1], env)
        # Manual 3.1: both operands are always evaluated (no short-circuit).
        op = e[1]
        a = self.eval(e[2], env)
        b = self.eval(e[3], env)
        if op == "eq":
            return truth(a == b)
        if op == "ne":
            return truth(a != b)
        if op == "lt":
            return truth(a < b)
        if op == "le":
            return truth(a <= b)
        if op == "gt":
            return truth(a > b)
        if op == "ge":
            return truth(a >= b)
        if op == "add":
            return a + b
        if op == "sub":
            return a - b
        if op == "mul":
            return a * b
        if op == "or":
            return truth(a != 0.0 or b != 0.0)
        if op == "and":
            return truth(a != 0.0 and b != 0.0)
        if b == 0.0:
            raise VapError("division by zero")
        if op == "div":
            return a / b
        if op == "mod":
            return math.fmod(a, b)  # Rust f64 % (sign of the dividend)
        return float(math.trunc(a / b))

    def call(self, func, args, env):
        vals = []
        for kind, a in args:
            vals.append(("num", self.eval(a, env)) if kind == "expr" else ("display", a))
        if func == "sqrt" and len(vals) == 1 and vals[0][0] == "num":
            v = vals[0][1]
            if v < 0.0:
                raise VapError("Sqrt of a negative value")
            return math.sqrt(v)
        return env.call(func, vals)


# ---------------------------------------------------------------- controller (vap_runtime.rs)

class SgTiming:
    def __init__(self, amber=0.0, red_amber=0.0, min_green=0.0, min_red=0.0):
        self.amber, self.red_amber, self.min_green, self.min_red = amber, red_amber, min_green, min_red


class DetectorInput:
    __slots__ = ("front_ends", "rear_ends", "occupancy", "headway", "occup_rate", "velocity", "veh_length")

    def __init__(self, front_ends=0, rear_ends=0, occupancy=0.0, headway=0.0, occup_rate=0.0,
                 velocity=0.0, veh_length=0.0):
        self.front_ends, self.rear_ends = front_ends, rear_ends
        self.occupancy, self.headway, self.occup_rate = occupancy, headway, occup_rate
        self.velocity, self.veh_length = velocity, veh_length


def is_open(d):
    return d in (RED_AMBER, GREEN, GREEN_F, OFF)


def _num(args, k):
    if k < len(args) and args[k][0] == "num":
        return args[k][1]
    raise VapError(f"parameter {k + 1} must be a number")


def _no(args, k):
    v = _num(args, k)
    if v != math.floor(v) or not (1.0 <= v <= 2147483647.0):
        raise VapError(f"invalid number {fmt_num(v)}")
    return int(v)


def _display(args, k):
    if k < len(args) and args[k][0] == "display":
        return args[k][1]
    raise VapError(f"parameter {k + 1} must be a signal display")


class Group:
    __slots__ = ("number", "display", "desired", "display_ticks", "side_ticks", "amber", "red_amber",
                 "min_green", "min_red", "timing")


class Detector:
    __slots__ = ("input", "impulse", "read", "front_ends", "rear_ends")

    def __init__(self):
        self.input = DetectorInput()
        self.impulse = False
        self.read = False
        self.front_ends = 0
        self.rear_ends = 0


class Controller:
    def __init__(self, freq, pua, groups, detectors):
        self.freq = freq
        self.tick = 0
        self.pua = pua
        self.groups = groups
        self.detectors = detectors  # dict port -> Detector, iterated in sorted port order
        self.running = []           # [[def, ticks]]
        self.stage_since = {}

    def secs(self, ticks):
        return ticks / self.freq

    def label_idx(self, label):
        for k, g in enumerate(self.pua.signal_groups):
            if g[0] == label:
                return k
        raise AssertionError("parse_pua validates signal group labels")

    def sg(self, args):
        n = _no(args, 0)
        for k, g in enumerate(self.groups):
            if g.number == n:
                return k
        raise VapError(f"signal group {n} is not defined")

    def det(self, args):
        n = _no(args, 0)
        if n not in self.detectors:
            raise VapError(f"detector port {n} is not defined")
        return self.detectors[n]

    # ------------------------------------------------------------ signal groups

    def set_display(self, i, d):
        g = self.groups[i]
        if is_open(d) != is_open(g.display):
            g.side_ticks = 0
        g.display = d
        g.display_ticks = 0

    def open(self, i):
        self.groups[i].desired = GREEN
        if not is_open(self.groups[i].display):
            self.set_display(i, RED_AMBER if self.groups[i].red_amber > 0 else GREEN)

    def close(self, i):
        self.groups[i].desired = RED
        if is_open(self.groups[i].display):
            self.set_display(i, AMBER if self.groups[i].amber > 0 else RED)

    def settle(self, i):
        g = self.groups[i]
        if g.desired == GREEN and g.display == RED and g.display_ticks >= g.min_red:
            self.open(i)
        elif g.desired == RED and g.display == GREEN and g.display_ticks >= g.min_green:
            self.close(i)

    def request(self, i, d):
        if d in (GREEN, RED):
            self.groups[i].desired = d
            self.settle(i)
        else:
            # shortcut (as in Rust): flashing/off displays switch directly.
            self.groups[i].desired = d
            if self.groups[i].display != d:
                self.set_display(i, d)

    def remaining_intergreen(self, i):
        m = self.pua.intergreen
        if m is None:
            return 0
        rest = 0
        for j, row in enumerate(m):
            ig = row[i]
            if j == i or ig == -127:
                continue
            h = self.groups[j]
            r = ig * self.freq - self.groups[i].red_amber
            if not is_open(h.display):
                r -= h.side_ticks
            rest = max(rest, r)
        return rest

    # ------------------------------------------------------------ stages

    def stage_active(self, no):
        st = next((s for s in self.pua.stages if s["number"] == no), None)
        if st is None:
            return False

        def shows(l, ok):
            return self.groups[self.label_idx(l)].display in ok

        return (all(shows(l, (RED_AMBER, GREEN)) for l in st["green"])
                and all(shows(l, (AMBER, RED)) for l in st["red"])
                and not any(self.pua.interstages[r[0]]["from"] == no or self.pua.interstages[r[0]]["to"] == no
                            for r in self.running))

    def refresh_stages(self):
        for s in self.pua.stages:
            no = s["number"]
            if self.stage_active(no):
                self.stage_since.setdefault(no, self.tick)
            else:
                self.stage_since.pop(no, None)

    # ------------------------------------------------------------ interstages

    def fire(self, k):
        d, ticks = self.running[k]
        if ticks % self.freq != 0:
            return
        s = ticks // self.freq
        for sg, red_end, green_end in self.pua.interstages[d]["transitions"]:
            i = self.label_idx(sg)
            # -127 / 127 mean minus / plus infinity.
            if abs(red_end) != 127 and red_end == s:
                self.open(i)
            if abs(green_end) != 127 and green_end == s:
                self.close(i)

    def finished(self, k):
        d, ticks = self.running[k]
        return ticks >= self.pua.interstages[d]["length"] * self.freq

    def start_interstage(self, d, start_sec):
        self.running = [r for r in self.running if r[0] != d]
        self.running.append([d, start_sec * self.freq])
        k = len(self.running) - 1
        self.fire(k)
        if self.finished(k):
            self.running.pop(k)

    def running_ticks(self, d):
        if d is None:
            return None
        for r in self.running:
            if r[0] == d:
                return r[1]
        return None

    def full_def(self, frm, to):
        for k, d in enumerate(self.pua.interstages):
            if float(d["from"]) == frm and float(d["to"]) == to:
                return k
        return None

    def partial_def(self, n):
        for k, d in enumerate(self.pua.interstages):
            if d["number"] is not None and float(d["number"]) == n:
                return k
        return None

    # ------------------------------------------------------------ time step

    def advance(self, inputs):
        self.tick += 1
        # The starting displays begin at the first call, which sees them at 0 ticks (vap_runtime.rs).
        first = self.tick == 1
        for g in self.groups:
            if not first:
                g.display_ticks += 1
                g.side_ticks += 1
            nxt = None
            if g.display == AMBER and g.display_ticks >= g.amber:
                nxt = RED
            elif g.display == RED_AMBER and g.display_ticks >= g.red_amber:
                nxt = GREEN
            if nxt is not None:
                g.display = nxt  # same side: side_ticks keeps counting
                g.display_ticks = 0
        for i in range(len(self.groups)):
            self.settle(i)
        for r in self.running:
            r[1] += 1
        k = 0
        while k < len(self.running):
            self.fire(k)
            if self.finished(k):
                self.running.pop(k)
            else:
                k += 1
        self.refresh_stages()

        for p in sorted(inputs):
            if p not in self.detectors:
                raise VapError(f"detector port {p} is not defined")
        for port in sorted(self.detectors):
            d = self.detectors[port]
            d.input = inputs.get(port) or DetectorInput()
            d.impulse = d.impulse or d.input.front_ends > 0
            d.front_ends += d.input.front_ends
            d.rear_ends += d.input.rear_ends

    def after_pass(self):
        for d in self.detectors.values():
            if d.read:
                d.impulse = False
                d.read = False

    # ------------------------------------------------------------ VapEnv

    def call(self, func, args):
        if func in ("presence", "detection"):
            d = self.det(args)
            d.read = True
            return truth(d.impulse or (func == "detection" and d.input.occupancy > 0.0))
        if func == "occupancy":
            return self.det(args).input.occupancy
        if func == "occupancy10":
            return self.det(args).input.occupancy * 10.0
        if func == "occup_rate":
            return self.det(args).input.occup_rate
        if func == "headway":
            return self.det(args).input.headway
        if func == "headway10":
            return self.det(args).input.headway * 10.0
        if func == "velocity":
            return self.det(args).input.velocity
        if func == "veh_length":
            return self.det(args).input.veh_length
        if func == "front_ends":
            return float(self.det(args).front_ends)
        if func == "rear_ends":
            return float(self.det(args).rear_ends)
        if func == "clear_front_ends":
            self.det(args).front_ends = 0
            return 0.0
        if func == "clear_rear_ends":
            self.det(args).rear_ends = 0
            return 0.0

        if func == "current_state":
            return truth(self.groups[self.sg(args)].display == _display(args, 1))
        if func == "desired_state":
            return truth(self.groups[self.sg(args)].desired == _display(args, 1))
        if func == "sg_green":
            self.request(self.sg(args), GREEN)
            return 0.0
        if func == "sg_red":
            self.request(self.sg(args), RED)
            return 0.0
        if func == "set_sg":
            i = self.sg(args)
            self.request(i, _display(args, 1))
            return 0.0
        if func == "set_sg_direct":
            i, d = self.sg(args), _display(args, 1)
            self.groups[i].desired = d
            self.set_display(i, d)
            return 0.0
        if func in ("t_green", "t_red", "t_free", "t_stop"):
            g = self.groups[self.sg(args)]
            if func == "t_green":
                shown, t = g.display == GREEN, g.display_ticks
            elif func == "t_red":
                shown, t = g.display == RED, g.display_ticks
            elif func == "t_free":
                shown, t = g.display in (RED_AMBER, GREEN), g.side_ticks
            else:
                shown, t = g.display in (AMBER, RED), g.side_ticks
            return self.secs(t) if shown else 0.0
        if func == "t_green_min":
            return self.groups[self.sg(args)].timing.min_green
        if func == "t_red_min":
            return self.groups[self.sg(args)].timing.min_red
        if func == "remaining_intergreen":
            return self.secs(self.remaining_intergreen(self.sg(args)))
        if func == "test_intergreen":
            return truth(self.remaining_intergreen(self.sg(args)) == 0)
        if func == "intergreen":
            i = self.sg(args)
            j = self.sg(args[1:])
            return float(self.pua.intergreen[i][j]) if self.pua.intergreen is not None else 0.0

        if func == "stage_active":
            return truth(self.stage_active(int(_num(args, 0))))
        if func == "stage_duration":
            s = int(_num(args, 0))
            t = self.stage_since.get(s)
            if t is not None and self.stage_active(s):
                return self.secs(self.tick - t)
            return 0.0
        if func == "any_interstage_active":
            return truth(bool(self.running))
        if func == "interstage":
            frm, to = _num(args, 0), _num(args, 1)
            d = self.full_def(frm, to)
            if d is None:
                raise VapError(f"interstage ({fmt_num(frm)}, {fmt_num(to)}) is not defined in the PUA file")
            if not self.stage_active(int(frm)):
                raise VapError(f"interstage ({fmt_num(frm)}, {fmt_num(to)}): stage {fmt_num(frm)} is not running")
            self.start_interstage(d, 0)
            return 0.0
        if func == "interstage_active":
            return truth(self.running_ticks(self.full_def(_num(args, 0), _num(args, 1))) is not None)
        if func == "interstage_duration":
            t = self.running_ticks(self.full_def(_num(args, 0), _num(args, 1)))
            return 0.0 if t is None else self.secs(t)
        if func == "interstage_length":
            d = self.full_def(_num(args, 0), _num(args, 1))
            return 0.0 if d is None else float(self.pua.interstages[d]["length"])
        if func == "p_interstage":
            n, sec = _num(args, 0), _num(args, 1)
            d = self.partial_def(n)
            if d is None:
                raise VapError(f"partial interstage {fmt_num(n)} is not defined in the PUA file")
            self.start_interstage(d, int(max(sec, 0.0)))
            return 0.0
        if func == "p_interstage_active":
            return truth(self.running_ticks(self.partial_def(_num(args, 0))) is not None)
        if func == "p_interstage_duration":
            t = self.running_ticks(self.partial_def(_num(args, 0)))
            return 0.0 if t is None else self.secs(t)
        if func == "p_interstage_length":
            d = self.partial_def(_num(args, 0))
            return 0.0 if d is None else float(self.pua.interstages[d]["length"])
        raise VapError(f"{func} is not supported by the VAP runtime")


class VapRuntime:
    """A VAP program bound to its PUA file and Vissim signal group timings."""

    def __init__(self, program, pua, timings, detectors):
        self.machine = Machine(program, pua)
        freq = max(program.frequency, 1)
        green = set()
        for s in pua.stages:
            if s["number"] in pua.starting_stages:
                green.update(s["green"])

        def tk(s):
            return int(rust_round(s * freq))

        groups = []
        for label, number in pua.signal_groups:
            timing = timings.get(number) or SgTiming()
            d = GREEN if label in green else RED
            g = Group()
            g.number, g.display, g.desired = number, d, d
            g.display_ticks = g.side_ticks = 0
            g.amber, g.red_amber = tk(timing.amber), tk(timing.red_amber)
            g.min_green, g.min_red = tk(timing.min_green), tk(timing.min_red)
            g.timing = timing
            groups.append(g)
        self.ctrl = Controller(freq, pua, groups, {p: Detector() for p in sorted(detectors)})
        self.ctrl.refresh_stages()

    def step(self, inputs):
        self.ctrl.advance(inputs)
        self.machine.step(self.ctrl)
        self.ctrl.after_pass()
        return self.ctrl.secs(self.ctrl.tick), {g.number: g.display for g in self.ctrl.groups}


# ---------------------------------------------------------------- RBC (rbc_runtime.rs)

MAX_RINGS = 4
I_RED, I_GREEN, I_YELLOW, I_RED_CLEARANCE = "Red", "Green", "Yellow", "RedClearance"


class PhaseConfig:
    """One phase; all times in tenths of a second."""

    def __init__(self, sg_id, ring, barrier_group, min_green, passage, max_green, yellow,
                 red_clearance, recall):
        self.sg_id, self.ring, self.barrier_group = sg_id, ring, barrier_group
        self.min_green, self.passage, self.max_green = min_green, passage, max_green
        self.yellow, self.red_clearance, self.recall = yellow, red_clearance, recall


class RingState:
    __slots__ = ("pos", "interval", "elapsed", "gap")

    def __init__(self, pos=None, interval=I_RED, elapsed=0, gap=0):
        self.pos, self.interval, self.elapsed, self.gap = pos, interval, elapsed, gap


class RbcRuntime:
    def __init__(self, phases):
        seqs = [[] for _ in range(MAX_RINGS)]
        for i, p in enumerate(phases):
            if p.ring >= MAX_RINGS:
                raise VapError(f"RBC: ring {p.ring} of signal group {p.sg_id} out of range")
            if any(q.sg_id == p.sg_id for q in phases[:i]):
                raise VapError(f"RBC: duplicate signal group {p.sg_id}")
            seqs[p.ring].append(i)
        self.phases = phases
        self.seqs = seqs
        self.barriers = sorted(set(p.barrier_group for p in phases))
        self.barrier = 0
        self.rings = [RingState() for _ in range(MAX_RINGS)]
        self.calls = [False] * len(phases)
        self.time = 0

    def interval_of(self, i):
        p = self.phases[i]
        r = self.rings[p.ring]
        if r.pos is not None and self.seqs[p.ring][r.pos] == i:
            return r.interval
        return I_RED

    def next_in_barrier(self, r):
        if self.barrier >= len(self.barriers):
            return None
        b = self.barriers[self.barrier]
        start = 0 if self.rings[r].pos is None else self.rings[r].pos + 1
        for k in range(start, len(self.seqs[r])):
            i = self.seqs[r][k]
            if self.phases[i].barrier_group == b and self.calls[i]:
                return k
        return None

    def start_called_phases(self):
        for r in range(MAX_RINGS):
            if self.rings[r].interval != I_RED:
                continue
            k = self.next_in_barrier(r)
            if k is not None:
                self.rings[r] = RingState(k, I_GREEN, 0, 0)
                self.calls[self.seqs[r][k]] = False

    def step(self, dt, actuated):
        self.time += dt
        for r in self.rings:
            if r.interval != I_RED:
                r.elapsed += dt
                r.gap += dt
        for i, p in enumerate(self.phases):
            detected = p.sg_id in actuated
            if self.interval_of(i) == I_GREEN:
                if detected:
                    self.rings[p.ring].gap = 0
            elif detected or p.recall:
                self.calls[i] = True
        any_call = any(self.calls)
        for r in range(MAX_RINGS):
            s = self.rings[r]
            if s.pos is None:
                continue
            p = self.phases[self.seqs[r][s.pos]]
            # Without a conflicting call the phase rests in green.
            if (s.interval == I_GREEN and s.elapsed >= p.min_green
                    and (s.gap >= p.passage or s.elapsed >= p.max_green) and any_call):
                s.interval = I_YELLOW
                s.elapsed = 0
            if s.interval == I_YELLOW and s.elapsed >= p.yellow:
                s.interval = I_RED_CLEARANCE
                s.elapsed = 0
            if s.interval == I_RED_CLEARANCE and s.elapsed >= p.red_clearance:
                s.interval = I_RED
                s.elapsed = 0
        self.start_called_phases()
        # All rings idle at the barrier: cross to the next barrier group holding a call.
        if all(r.interval == I_RED for r in self.rings) and any(self.calls):
            n = len(self.barriers)
            target = None
            for d in range(1, n + 1):
                b = (self.barrier + d) % n
                if any(self.calls[i] and self.phases[i].barrier_group == self.barriers[b]
                       for i in range(len(self.phases))):
                    target = b
                    break
            if target is not None:
                self.barrier = target
                for r in self.rings:
                    r.pos = None
                self.start_called_phases()
        return [(p.sg_id, self.interval_of(i)) for i, p in enumerate(self.phases)]


def interval_display(iv):
    """signal_engine.rs: both red intervals show red."""
    return {I_GREEN: GREEN, I_YELLOW: AMBER, I_RED: RED, I_RED_CLEARANCE: RED}[iv]


# ---------------------------------------------------------------- engine (signal_engine.rs)

def grid(time, per_s):
    x = time * per_s
    n = rust_round(x)
    return int(n) if n >= 0.0 and abs(x - n) < 1e-6 else None


class SignalEngine:
    def __init__(self, kind, **kw):
        self.kind = kind
        if kind == "vap":
            self.rt = VapRuntime(kw["program"], kw["pua"], kw["timings"], kw["detectors"])
            self.freq = max(kw["program"].frequency, 1)
            self.tick = 0
        else:
            self.rt = RbcRuntime(kw["phases"])
            self.detector_groups = kw["detector_groups"]

    def step(self, time, detectors, calls=()):
        if self.kind == "vap":
            if calls:
                raise VapError("VAP signal control takes calls only through detectors")
            if grid(time, self.freq) != self.tick + 1:
                raise VapError(f"step time {fmt_num(time)} is not {fmt_num((self.tick + 1) / self.freq)}")
            t, states = self.rt.step(detectors)
            self.tick += 1
            return t, states
        now = self.rt.time
        t = grid(time, 10)
        if t is None or not (t > now and t - now <= 0xFFFFFFFF):
            raise VapError(f"step time {fmt_num(time)} is not a tenth of a second after {fmt_num(now / 10.0)}")
        actuated = set(calls)
        for port, d in detectors.items():
            if d.front_ends > 0 or d.occupancy > 0.0:
                sg = self.detector_groups.get(port)
                if sg is not None:
                    actuated.add(sg)
        out = self.rt.step(t - now, sorted(actuated))
        return self.rt.time / 10.0, {sg: interval_display(iv) for sg, iv in out}


# ---------------------------------------------------------------- Project1 inputs

def read_text(path):
    with open(path, "r", encoding="utf-8", errors="replace", newline="") as f:
        return f.read()


def load_inpx(path):
    """Signal-group timings, detector ports, PUA supply file and sim period of controller 1."""
    root = ET.parse(path).getroot()
    sc = None
    for c in root.iter("signalController"):
        if c.get("type") == "VAP":
            sc = c
            break
    if sc is None:
        raise VapError(f"{path}: no VAP signal controller")
    timings = {}
    for g in sc.iter("signalGroup"):
        timings[int(g.get("no"))] = SgTiming(float(g.get("amber", "0")), float(g.get("redAmber", "0")),
                                             float(g.get("minGreen", "0")), float(g.get("minRed", "0")))
    ports = sorted({int(d.get("portNo")) for d in root.iter("detector")
                    if d.get("sc") == sc.get("no") and d.get("portNo") not in (None, "0")})
    pua = sc.get("supplyFile2", "")
    if pua.startswith("#data#"):
        pua = os.path.join(os.path.dirname(path), pua[len("#data#"):])
    period = None
    for s in root.iter("simulation"):
        if s.get("simPeriod"):
            period = float(s.get("simPeriod"))
    return timings, ports, (pua or None), period


def parse_periodic(spec):
    """'periodic:11=20,21=3@1.5' -> {port: (headway_s, offset_s)}."""
    out = {}
    body = spec.split(":", 1)[1] if ":" in spec else ""
    for item in filter(None, body.split(",")):
        port, val = item.split("=")
        h, _, off = val.partition("@")
        out[int(port)] = (float(h), float(off) if off else 0.0)
    return out


class PeriodicDemand:
    """Deterministic arrivals: one vehicle every `headway` s per port from `offset`, each on the
    detector for `occ` s. Ports without traffic read the empty-approach input (headway 10 s)."""

    def __init__(self, ports, spec, freq, occ, duration_ticks):
        self.ports = ports
        self.freq = freq
        occ_ticks = max(1, int(rust_round(occ * freq)))
        self.arrive, self.depart = {}, {}
        for port, (h, off) in spec.items():
            if h <= 0.0:
                raise VapError(f"periodic headway of port {port} must be positive")
            arr, dep, k = {}, {}, 0
            while True:
                a = int(rust_round((off + k * h) * freq))
                if a > duration_ticks:
                    break
                if a >= 1:
                    arr[a] = arr.get(a, 0) + 1
                    dep[a + occ_ticks] = dep.get(a + occ_ticks, 0) + 1
                k += 1
            self.arrive[port], self.depart[port] = arr, dep
        self.on_since = {p: None for p in spec}   # arrival tick of the vehicle on the detector
        self.on_count = {p: 0 for p in spec}
        self.last_dep = {p: None for p in spec}

    def inputs(self, n):
        out = {}
        for port in self.ports:
            if port not in self.arrive:
                out[port] = DetectorInput(headway=EMPTY_HEADWAY)
                continue
            front = self.arrive[port].get(n, 0)
            rear = self.depart[port].get(n, 0)
            self.on_count[port] += front - rear
            if front:
                self.on_since[port] = n
            if rear:
                self.last_dep[port] = n
            if self.on_count[port] > 0:
                out[port] = DetectorInput(front, rear, (n - self.on_since[port]) / self.freq, 0.0)
            else:
                ld = self.last_dep[port]
                out[port] = DetectorInput(front, rear, 0.0,
                                          EMPTY_HEADWAY if ld is None else (n - ld) / self.freq)
        return out


def load_detector_csv(path, freq):
    """time,port[,front_ends,rear_ends,occupancy,headway,occup_rate,velocity,veh_length] -> {tick: {port: input}}."""
    by_tick = {}
    with open(path, newline="") as f:
        for row in csv.DictReader(f):
            t = grid(float(row["time"]), freq)
            if t is None:
                raise VapError(f"{path}: time {row['time']} is not on the 1/{freq} s grid")

            def g(k, conv=float):
                v = row.get(k)
                return conv(v) if v not in (None, "") else conv(0)

            by_tick.setdefault(t, {})[int(row["port"])] = DetectorInput(
                g("front_ends", int), g("rear_ends", int), g("occupancy"), g("headway"),
                g("occup_rate"), g("velocity"), g("veh_length"))
    return by_tick


def project1_rbc_phases(machine, pua, timings):
    """Proj1.VAP mapped onto the ring-barrier engine: ring 0 = 1-4, ring 1 = 5-8,
    barrier 0 = {1,2,5,6}, barrier 1 = {3,4,7,8}; times in tenths of a second."""
    phases = []
    labels = [l for l, _ in pua.signal_groups]
    for sg in range(1, 9):
        t = timings.get(sg) or SgTiming()
        row = pua.intergreen[labels.index(f"k{sg}")] if pua.intergreen else [-127]
        ig = max([v for v in row if v != -127] or [0])
        phases.append(PhaseConfig(
            sg_id=sg, ring=0 if sg <= 4 else 1, barrier_group=0 if sg in (1, 2, 5, 6) else 1,
            min_green=int(rust_round(t.min_green * 10)),
            passage=int(machine.element("mingap10", [sg])),
            max_green=int(rust_round(machine.element("maxgreen", [sg]) * 10)),
            yellow=int(rust_round(t.amber * 10)),
            red_clearance=max(0, int(rust_round((ig - t.amber) * 10))),
            recall=machine.element("recall", [sg]) != 0.0))
    return phases


# ---------------------------------------------------------------- Rust backend hook

def rust_backend():
    try:
        import vissim_w74  # noqa: F401  (optional binding; the crate ships none today)
    except ImportError:
        return None
    return getattr(vissim_w74, "run_signalized", None)


# ---------------------------------------------------------------- run + CSV

def run(args):
    timings = {n: SgTiming(*v) for n, v in PROJECT1_TIMINGS.items()}
    ports = list(PROJECT1_PORTS)
    pua_path, period = args.pua, None
    if args.inpx and os.path.exists(args.inpx):
        timings, ports, inpx_pua, period = load_inpx(args.inpx)
        if pua_path is None:
            pua_path = inpx_pua
    if pua_path is None:
        pua_path = DEFAULT_PUA
    duration = args.duration if args.duration is not None else (period or 3600.0)

    program = parse_vap(read_text(args.vap))
    pua = parse_pua(read_text(pua_path))
    freq = max(program.frequency, 1)
    steps = int(rust_round(duration * freq))

    if args.detectors:
        recorded = load_detector_csv(args.detectors, freq)
        source = lambda n: recorded.get(n, {})  # noqa: E731  missing ports read as all-zero input
    elif args.demand.startswith("periodic"):
        gen = PeriodicDemand(ports, parse_periodic(args.demand), freq, args.occupancy, steps)
        source = gen.inputs
    else:
        empty = {p: DetectorInput(headway=EMPTY_HEADWAY) for p in ports}
        source = lambda n: empty  # noqa: E731

    if args.engine == "rbc":
        phases = project1_rbc_phases(Machine(program, pua), pua, timings)
        engine = SignalEngine("rbc", phases=phases, detector_groups=PROJECT1_DETECTOR_GROUPS)
    else:
        engine = SignalEngine("vap", program=program, pua=pua, timings=timings, detectors=ports)

    groups = sorted(n for _, n in pua.signal_groups)
    out = sys.stdout if args.out == "-" else open(args.out, "w", newline="")
    try:
        w = csv.writer(out, lineterminator="\n")
        w.writerow(["time"] + [f"sg{n}" for n in groups])
        prev = None
        green_ticks = {n: 0 for n in groups}
        starts = {n: 0 for n in groups}
        for n in range(1, steps + 1):
            t, states = engine.step(n / freq, source(n))
            row = [states[g] for g in groups]
            for g in groups:
                if states[g] == GREEN:
                    green_ticks[g] += 1
                    if prev is None or prev[groups.index(g)] != GREEN:
                        starts[g] += 1
            if not args.changes_only or row != prev:
                w.writerow([fmt_num(t)] + row)
            prev = row
    finally:
        if out is not sys.stdout:
            out.close()
    print(f"engine={args.engine} vap={args.vap} pua={pua_path} duration={fmt_num(duration)}s "
          f"ticks={steps} freq={freq}", file=sys.stderr)
    for g in groups:
        print(f"  sg{g}: green {fmt_num(green_ticks[g] / freq)} s in {starts[g]} green periods", file=sys.stderr)
    if args.out != "-":
        print(f"wrote {args.out}", file=sys.stderr)


# ---------------------------------------------------------------- self-test (Rust unit tests)

def self_test(args):
    # vap_runtime.rs sample_program_runs_actuated_phases (run on the real Proj1 files).
    p = parse_vap(read_text(args.vap))
    pua = parse_pua(read_text(args.pua or DEFAULT_PUA))
    ports = PROJECT1_PORTS
    timings = {n: SgTiming(3.0, 0.0, 5.0, 0.0) for n in range(1, 9)}
    inputs = {q: DetectorInput(headway=10.0) for q in ports}

    def go():
        rt = VapRuntime(p, pua, timings, ports)
        return [rt.step(inputs) for _ in range(200)]

    out = go()

    def at(tick, sg):
        return out[tick - 1][1][sg]

    checks = [
        (out[0][0], 0.1),
        ((at(1, 2), at(1, 6), at(1, 4)), (GREEN, GREEN, RED)),
        (at(50, 2), GREEN), ((at(51, 2), at(51, 6)), (AMBER, AMBER)), (at(80, 2), AMBER),
        ((at(81, 2), at(81, 6)), (RED, RED)), (at(140, 4), RED), (at(141, 4), GREEN),
        (at(180, 8), RED), (at(181, 8), GREEN),
        ((at(200, 4), at(200, 2), at(200, 1)), (GREEN, RED, RED)), (go(), out),
    ]
    # vap_runtime.rs interstage_switches_stages
    manual = ("$SIGNAL_GROUPS\n$\n K1 1\n K2 2\n$STAGES\n$\nstage_1 K1\nred K2\nstage_2 K2\nred K1\n"
              "$STARTING_STAGE\n$\nstage_1\n"
              "$INTERSTAGE ----\nlength [s]  : 3\nfrom stage : 1\nto stage : 2\n$- - -\n K1 -127 0\n K2 3 127\n"
              "$INTERSTAGE ----\nInterstage_number : 12\nlength : 10\nfrom stage : 2\nto stage : 1\n$- - -\n"
              " K1 5 127\n K2 -127 0\n$END\n")
    prog = parse_vap("PROGRAM p; ia := Interstage_active(1, 2); "
                     "IF Stage_active(1) AND (Stage_duration(1) >= 2) THEN Interstage(1, 2) END; "
                     "sd := Stage_duration(2).")
    rt = VapRuntime(prog, parse_pua(manual), {1: SgTiming(amber=2.0), 2: SgTiming(red_amber=1.0)}, [])
    exp = [(GREEN, RED, 0.0), (AMBER, RED, 0.0), (AMBER, RED, 1.0), (RED, RED, 1.0),
           (RED, RED_AMBER, 0.0), (RED, GREEN, 0.0)]
    for k, (k1, k2, ia) in enumerate(exp):
        t, d = rt.step({})
        checks.append(((t, d[1], d[2], rt.machine.var("ia")), (float(k + 1), k1, k2, ia)))
    checks.append((rt.machine.var("sd"), 1.0))
    # rbc_runtime.rs two_ring_barrier_cycle
    ph = lambda sg, ring, b, rec: PhaseConfig(sg, ring, b, 50, 20, 200, 30, 20, rec)  # noqa: E731
    rbc = RbcRuntime([ph(2, 0, 0, True), ph(4, 0, 1, False), ph(6, 1, 0, True), ph(8, 1, 1, False)])
    outs = [dict(rbc.step(10, [4] if s == 10 else [])) for s in range(1, 26)]
    checks += [
        ((outs[0][2], outs[0][6]), (I_GREEN, I_GREEN)), ((outs[9][2], outs[9][6]), (I_YELLOW, I_YELLOW)),
        (outs[12][2], I_RED_CLEARANCE), ((outs[14][2], outs[14][4], outs[14][8]), (I_RED, I_GREEN, I_RED)),
        (outs[18][4], I_GREEN), (outs[19][4], I_YELLOW), (outs[24][4], I_RED),
        ((outs[24][2], outs[24][6]), (I_GREEN, I_GREEN)),
    ]
    bad = [(k, got, want) for k, (got, want) in enumerate(checks) if got != want]
    for k, got, want in bad:
        print(f"check {k}: got {got!r}, expected {want!r}", file=sys.stderr)
    print(f"self-test: {len(checks) - len(bad)}/{len(checks)} checks match the Rust unit tests", file=sys.stderr)
    return 1 if bad else 0


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--vap", default=DEFAULT_VAP)
    ap.add_argument("--pua", default=None, help="default: supplyFile2 of the .inpx, else the Project1 PUA")
    ap.add_argument("--inpx", default=DEFAULT_INPX, help="signal-group timings and detector ports")
    ap.add_argument("--engine", choices=("vap", "rbc"), default="vap")
    ap.add_argument("--duration", type=float, default=None, help="seconds (default: inpx simPeriod or 3600)")
    ap.add_argument("--demand", default="empty",
                    help="'empty' or 'periodic:PORT=HEADWAY[@OFFSET],...' (seconds)")
    ap.add_argument("--occupancy", type=float, default=0.5, help="seconds a periodic vehicle occupies a detector")
    ap.add_argument("--detectors", default=None, help="detector input CSV (overrides --demand)")
    ap.add_argument("--out", default="project1_signal_states.csv", help="output CSV, '-' for stdout")
    ap.add_argument("--changes-only", action="store_true", help="write only ticks where a display changes")
    ap.add_argument("--backend", choices=("auto", "python"), default="auto")
    ap.add_argument("--self-test", action="store_true", help="replay the Rust unit-test expectations")
    args = ap.parse_args(argv)
    if args.self_test:
        return self_test(args)
    if args.backend == "auto":
        fn = rust_backend()
        if fn is not None:
            return fn(vars(args)) or 0
    try:
        run(args)
    except VapError as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
