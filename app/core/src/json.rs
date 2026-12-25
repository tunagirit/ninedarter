//! JSON values that behave like JavaScript ones: cheap to clone (shared, copied on write), missing fields read as null,
//! numbers print without ".0". The saved data stays in this form, so fields this version does not know survive.
use std::fmt::Write;
use std::ops::Index;
use std::rc::Rc;

#[derive(Clone, Debug, Default)]
pub enum J {
    #[default]
    Null,
    Bool(bool),
    Num(f64),
    Str(Rc<str>),
    Arr(Rc<Vec<J>>),
    Obj(Rc<Vec<(Rc<str>, J)>>),
}
pub static NULL: J = J::Null;
// SAFETY: only `NULL` is shared, and it holds no Rc. (wasm has one thread; the tests never share other values.)
unsafe impl Sync for J {}

impl PartialEq for J {
    fn eq(&self, o: &J) -> bool {
        match (self, o) {
            (J::Null, J::Null) => true,
            (J::Bool(a), J::Bool(b)) => a == b,
            (J::Num(a), J::Num(b)) => a == b,
            (J::Str(a), J::Str(b)) => Rc::ptr_eq(a, b) || a == b,
            (J::Arr(a), J::Arr(b)) => Rc::ptr_eq(a, b) || a == b,
            // like in JavaScript's deepEqual the order of the keys does not matter
            (J::Obj(a), J::Obj(b)) => Rc::ptr_eq(a, b) || (a.len() == b.len() && a.iter().all(|(k, v)| b.iter().any(|(k2, v2)| k == k2 && v == v2))),
            _ => false,
        }
    }
}

/// A number as JavaScript prints it.
pub fn num_str(v: f64) -> String {
    if !v.is_finite() {
        return if v.is_nan() { "NaN".into() } else if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if v == 0.0 {
        return "0".into();
    }
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return (v as i64).to_string();
    }
    if v.abs() >= 1e21 || v.abs() < 1e-6 {
        let s = format!("{v:e}");
        return if s.contains("e-") { s } else { s.replace('e', "e+") };
    }
    v.to_string()
}

impl J {
    pub fn obj() -> J {
        J::Obj(Rc::new(vec![]))
    }
    pub fn arr() -> J {
        J::Arr(Rc::new(vec![]))
    }
    pub fn is_null(&self) -> bool {
        matches!(self, J::Null)
    }
    pub fn is_obj(&self) -> bool {
        matches!(self, J::Obj(_))
    }
    pub fn is_arr(&self) -> bool {
        matches!(self, J::Arr(_))
    }
    pub fn is_num(&self) -> bool {
        matches!(self, J::Num(_))
    }
    pub fn is_str(&self) -> bool {
        matches!(self, J::Str(_))
    }
    /// JavaScript's idea of true
    pub fn yes(&self) -> bool {
        match self {
            J::Null => false,
            J::Bool(b) => *b,
            J::Num(n) => *n != 0.0 && !n.is_nan(),
            J::Str(s) => !s.is_empty(),
            _ => true,
        }
    }
    pub fn no(&self) -> bool {
        !self.yes()
    }
    /// The text, or "" when it is something else
    pub fn s(&self) -> &str {
        if let J::Str(s) = self {
            s
        } else {
            ""
        }
    }
    pub fn n(&self) -> f64 {
        self.num().unwrap_or(0.0)
    }
    pub fn i(&self) -> i64 {
        self.n() as i64
    }
    pub fn u(&self) -> usize {
        self.n() as usize
    }
    pub fn num(&self) -> Option<f64> {
        if let J::Num(n) = self {
            Some(*n)
        } else {
            None
        }
    }
    /// A whole number (Number.isInteger)
    pub fn int(&self) -> Option<i64> {
        self.num().filter(|n| n.is_finite() && n.fract() == 0.0).map(|n| n as i64)
    }
    /// The elements; nothing when it is not a list
    pub fn a(&self) -> &[J] {
        if let J::Arr(a) = self {
            a
        } else {
            &[]
        }
    }
    pub fn o(&self) -> &[(Rc<str>, J)] {
        if let J::Obj(a) = self {
            a
        } else {
            &[]
        }
    }
    pub fn len(&self) -> usize {
        self.a().len()
    }
    pub fn is_empty(&self) -> bool {
        self.a().is_empty()
    }
    pub fn get(&self, k: &str) -> Option<&J> {
        self.o().iter().find(|(q, _)| &**q == k).map(|(_, v)| v)
    }
    pub fn has(&self, k: &str) -> bool {
        self.get(k).is_some()
    }
    /// a ?? b
    pub fn or(&self, d: impl Into<J>) -> J {
        if self.is_null() {
            d.into()
        } else {
            self.clone()
        }
    }
    /// a || b
    pub fn or_no(&self, d: impl Into<J>) -> J {
        if self.yes() {
            self.clone()
        } else {
            d.into()
        }
    }
    pub fn set(&mut self, k: &str, v: impl Into<J>) -> &mut J {
        *self.at(k) = v.into();
        self
    }
    /// Set only when there is something to set (`...(x ? { x } : {})`)
    pub fn set_if(&mut self, k: &str, v: J) -> &mut J {
        if v.yes() {
            self.set(k, v);
        }
        self
    }
    /// The field, made when missing. Turns anything that is not an object into one.
    pub fn at(&mut self, k: &str) -> &mut J {
        if !self.is_obj() {
            *self = J::obj();
        }
        let J::Obj(o) = self else { unreachable!() };
        let o = Rc::make_mut(o);
        let i = o.iter().position(|(q, _)| &**q == k).unwrap_or_else(|| {
            o.push((k.into(), J::Null));
            o.len() - 1
        });
        &mut o[i].1
    }
    pub fn del(&mut self, k: &str) {
        if let J::Obj(o) = self {
            if o.iter().any(|(q, _)| &**q == k) {
                Rc::make_mut(o).retain(|(q, _)| &**q != k);
            }
        }
    }
    /// The list to change. Turns anything that is not a list into one.
    pub fn list(&mut self) -> &mut Vec<J> {
        if !self.is_arr() {
            *self = J::arr();
        }
        let J::Arr(a) = self else { unreachable!() };
        Rc::make_mut(a)
    }
    pub fn push(&mut self, v: impl Into<J>) {
        self.list().push(v.into());
    }
    /// { ...self, ...other }
    pub fn merge(&mut self, other: &J) {
        for (k, v) in other.o() {
            self.set(k, v.clone());
        }
    }
    pub fn with(mut self, k: &str, v: impl Into<J>) -> J {
        self.set(k, v);
        self
    }
    /// String(value)
    pub fn text(&self) -> String {
        match self {
            J::Null => String::new(),
            J::Bool(b) => b.to_string(),
            J::Num(n) => num_str(*n),
            J::Str(s) => s.to_string(),
            _ => self.to_string(),
        }
    }
    /// The same object, not only an equal one
    pub fn same(&self, o: &J) -> bool {
        match (self, o) {
            (J::Arr(a), J::Arr(b)) => Rc::ptr_eq(a, b),
            (J::Obj(a), J::Obj(b)) => Rc::ptr_eq(a, b),
            _ => self == o,
        }
    }

    pub fn parse(s: &str) -> Option<J> {
        let mut p = Parser { b: s.as_bytes(), s, i: 0, keys: vec![] };
        let v = p.value(0)?;
        p.ws();
        (p.i == p.b.len()).then_some(v)
    }
    pub fn write(&self, out: &mut String) {
        match self {
            J::Null => out.push_str("null"),
            J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            J::Num(n) if !n.is_finite() => out.push_str("null"),
            J::Num(n) => out.push_str(&num_str(*n)),
            J::Str(s) => quote(s, out),
            J::Arr(a) => {
                out.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.write(out);
                }
                out.push(']');
            }
            J::Obj(o) => {
                out.push('{');
                for (i, (k, v)) in o.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    quote(k, out);
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
        }
    }
    /// JSON.stringify(value, null, 1)
    pub fn pretty(&self) -> String {
        fn go(v: &J, d: usize, out: &mut String) {
            let line = |out: &mut String, d: usize| {
                out.push('\n');
                (0..d).for_each(|_| out.push(' '));
            };
            match v {
                J::Arr(a) if !a.is_empty() => {
                    out.push('[');
                    for (i, v) in a.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        line(out, d + 1);
                        go(v, d + 1, out);
                    }
                    line(out, d);
                    out.push(']');
                }
                J::Obj(o) if !o.is_empty() => {
                    out.push('{');
                    for (i, (k, v)) in o.iter().enumerate() {
                        if i > 0 {
                            out.push(',');
                        }
                        line(out, d + 1);
                        quote(k, out);
                        out.push_str(": ");
                        go(v, d + 1, out);
                    }
                    line(out, d);
                    out.push('}');
                }
                v => v.write(out),
            }
        }
        let mut s = String::new();
        go(self, 0, &mut s);
        s
    }
}
impl std::fmt::Display for J {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let mut s = String::new();
        self.write(&mut s);
        f.write_str(&s)
    }
}

fn quote(s: &str, out: &mut String) {
    out.push('"');
    let mut from = 0;
    for (i, b) in s.bytes().enumerate() {
        if b >= 0x20 && b != b'"' && b != b'\\' {
            continue;
        }
        out.push_str(&s[from..i]);
        from = i + 1;
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            8 => out.push_str("\\b"),
            12 => out.push_str("\\f"),
            _ => {
                let _ = write!(out, "\\u{b:04x}");
            }
        }
    }
    out.push_str(&s[from..]);
    out.push('"');
}

struct Parser<'a> {
    b: &'a [u8],
    s: &'a str,
    i: usize,
    keys: Vec<Rc<str>>, // names repeat a lot: share them
}
impl Parser<'_> {
    fn ws(&mut self) {
        while matches!(self.b.get(self.i), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.i += 1;
        }
    }
    fn word(&mut self, w: &str, v: J) -> Option<J> {
        self.b[self.i..].starts_with(w.as_bytes()).then(|| {
            self.i += w.len();
            v
        })
    }
    fn value(&mut self, depth: usize) -> Option<J> {
        if depth > 200 {
            return None;
        }
        self.ws();
        match *self.b.get(self.i)? {
            b'n' => self.word("null", J::Null),
            b't' => self.word("true", J::Bool(true)),
            b'f' => self.word("false", J::Bool(false)),
            b'"' => Some(J::Str(self.string()?.as_ref().into())),
            b'[' => {
                self.i += 1;
                let mut a = vec![];
                self.ws();
                if self.b.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Some(J::Arr(Rc::new(a)));
                }
                loop {
                    a.push(self.value(depth + 1)?);
                    self.ws();
                    self.i += 1;
                    match self.b.get(self.i - 1)? {
                        b',' => {}
                        b']' => return Some(J::Arr(Rc::new(a))),
                        _ => return None,
                    }
                }
            }
            b'{' => {
                self.i += 1;
                let mut o: Vec<(Rc<str>, J)> = vec![];
                self.ws();
                if self.b.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Some(J::Obj(Rc::new(o)));
                }
                loop {
                    self.ws();
                    if self.b.get(self.i) != Some(&b'"') {
                        return None;
                    }
                    let k = self.string()?;
                    let known = self.keys.iter().find(|q| ***q == *k).cloned();
                    let k = known.unwrap_or_else(|| {
                        let r: Rc<str> = k.as_ref().into();
                        if self.keys.len() < 96 {
                            self.keys.push(r.clone());
                        }
                        r
                    });
                    self.ws();
                    if self.b.get(self.i) != Some(&b':') {
                        return None;
                    }
                    self.i += 1;
                    let v = self.value(depth + 1)?;
                    match o.iter_mut().find(|(q, _)| *q == k) {
                        Some(e) => e.1 = v,
                        None => o.push((k, v)),
                    }
                    self.ws();
                    self.i += 1;
                    match self.b.get(self.i - 1)? {
                        b',' => {}
                        b'}' => return Some(J::Obj(Rc::new(o))),
                        _ => return None,
                    }
                }
            }
            b'-' | b'0'..=b'9' => {
                let from = self.i;
                while matches!(self.b.get(self.i), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
                    self.i += 1;
                }
                self.s[from..self.i].parse().ok().map(J::Num)
            }
            _ => None,
        }
    }
    fn string(&mut self) -> Option<std::borrow::Cow<'static, str>> {
        self.i += 1;
        let mut out = String::new();
        let mut from = self.i;
        loop {
            match *self.b.get(self.i)? {
                b'"' => {
                    out.push_str(&self.s[from..self.i]);
                    self.i += 1;
                    return Some(out.into());
                }
                b'\\' => {
                    out.push_str(&self.s[from..self.i]);
                    self.i += 2;
                    match *self.b.get(self.i - 1)? {
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'u' => {
                            let mut c = self.hex()?;
                            if (0xD800..0xDC00).contains(&c) && self.b[self.i..].starts_with(b"\\u") {
                                let back = self.i;
                                self.i += 2;
                                let lo = self.hex()?;
                                if (0xDC00..0xE000).contains(&lo) {
                                    c = 0x10000 + ((c - 0xD800) << 10) + (lo - 0xDC00);
                                } else {
                                    self.i = back;
                                }
                            }
                            out.push(char::from_u32(c).unwrap_or('\u{FFFD}'));
                        }
                        c @ (b'"' | b'\\' | b'/') => out.push(c as char),
                        _ => return None,
                    }
                    from = self.i;
                }
                0..=0x1f => return None,
                _ => self.i += 1,
            }
        }
    }
    fn hex(&mut self) -> Option<u32> {
        let h = self.b.get(self.i..self.i + 4)?;
        self.i += 4;
        h.iter().try_fold(0, |a, c| Some(a * 16 + (*c as char).to_digit(16)?))
    }
}

impl Index<&str> for J {
    type Output = J;
    fn index(&self, k: &str) -> &J {
        self.get(k).unwrap_or(&NULL)
    }
}
impl Index<usize> for J {
    type Output = J;
    fn index(&self, i: usize) -> &J {
        self.a().get(i).unwrap_or(&NULL)
    }
}

macro_rules! from_num { ($($t:ty)*) => { $(impl From<$t> for J { fn from(v: $t) -> J { J::Num(v as f64) } })* } }
from_num!(f64 f32 i32 i64 u8 u32 u64 usize);
impl From<bool> for J {
    fn from(v: bool) -> J {
        J::Bool(v)
    }
}
impl From<&str> for J {
    fn from(v: &str) -> J {
        J::Str(v.into())
    }
}
impl From<String> for J {
    fn from(v: String) -> J {
        J::Str(v.into())
    }
}
impl From<&String> for J {
    fn from(v: &String) -> J {
        J::Str(v.as_str().into())
    }
}
impl From<Rc<str>> for J {
    fn from(v: Rc<str>) -> J {
        J::Str(v)
    }
}
impl From<&J> for J {
    fn from(v: &J) -> J {
        v.clone()
    }
}
impl From<()> for J {
    fn from(_: ()) -> J {
        J::Null
    }
}
impl<T: Into<J>> From<Option<T>> for J {
    fn from(v: Option<T>) -> J {
        v.map_or(J::Null, Into::into)
    }
}
impl<T: Into<J>> From<Vec<T>> for J {
    fn from(v: Vec<T>) -> J {
        J::Arr(Rc::new(v.into_iter().map(Into::into).collect()))
    }
}
impl<T: Clone + Into<J>> From<&[T]> for J {
    fn from(v: &[T]) -> J {
        v.to_vec().into()
    }
}
impl<T: Into<J>, const N: usize> From<[T; N]> for J {
    fn from(v: [T; N]) -> J {
        J::Arr(Rc::new(v.into_iter().map(Into::into).collect()))
    }
}
impl FromIterator<J> for J {
    fn from_iter<I: IntoIterator<Item = J>>(it: I) -> J {
        J::Arr(Rc::new(it.into_iter().collect()))
    }
}

/// jo! { "a": 1, "b": x }  -> an object
#[macro_export]
macro_rules! jo {
    () => { $crate::json::J::obj() };
    ($($k:literal : $v:expr),+ $(,)?) => { $crate::json::J::Obj(::std::rc::Rc::new(vec![$(($k.into(), $crate::json::J::from($v))),+])) };
}
#[cfg(feature = "yew")]
impl implicit_clone::ImplicitClone for J {}
