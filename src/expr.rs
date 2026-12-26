//! Petit langage d'effets : compilé une fois en bytecode à pile, évalué par LED.
//! Toute valeur est un vecteur de 3 nombres ; un scalaire est répété sur les 3 composantes.
pub type V = [f32; 3];

/// Variables d'entrée, dans l'ordre attendu par `run`.
pub const VARS: &[&str] = &[
    "x", "y", "t", "i", "n", "cx", "cy", "p1", "p2", "vol", "bass", "mid", "treble", "cpu", "ram", "gpu", "temp", "key", "scale",
];
const CONSTS: &[(&str, f32)] = &[("pi", std::f32::consts::PI), ("tau", std::f32::consts::TAU)];
const FUNCS: &[(&str, usize)] = &[
    ("sin", 1), ("cos", 1), ("tan", 1), ("abs", 1), ("floor", 1), ("fract", 1), ("sqrt", 1), ("exp", 1),
    ("sat", 1), ("rand", 1), ("min", 2), ("max", 2), ("mod", 2), ("pow", 2), ("step", 2), ("atan", 2),
    ("length", 2), ("noise", 2), ("mix", 3), ("clamp", 3), ("smooth", 3), ("rgb", 3), ("hsv", 3),
    ("pal", 1), ("screen", 2), ("band", 1), ("if", 3),
];
const MAX_OPS: usize = 2048;
const MAX_DEPTH: usize = 64;

#[derive(Clone, Copy, Debug)]
enum Op {
    Num(f32),
    Load(u16),
    Store(u16),
    Neg,
    Bin(u8),
    Call(u8),
}

#[derive(Clone, Debug, Default)]
pub struct Program {
    ops: Vec<Op>,
    slots: usize,
    alpha: Option<u16>,
}

/// Accès aux données dépendant du moteur.
pub trait Env {
    fn palette(&self, p: f32) -> V;
    fn screen(&self, x: f32, y: f32) -> V;
    fn band(&self, p: f32) -> f32;
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f32),
    Id(String),
    Op(u8),
    End,
}

fn lex(src: &str) -> Result<Vec<(Tok, usize)>, String> {
    let b = src.as_bytes();
    let (mut i, mut line, mut out) = (0, 1, vec![]);
    while i < b.len() {
        let c = b[i];
        match c {
            b'\n' => {
                line += 1;
                i += 1;
            }
            b' ' | b'\t' | b'\r' => i += 1,
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'0'..=b'9' | b'.' => {
                let s = i;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                    i += 1;
                }
                let n = src[s..i].parse().map_err(|_| format!("ligne {line} : nombre invalide « {} »", &src[s..i]))?;
                out.push((Tok::Num(n), line));
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let s = i;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                out.push((Tok::Id(src[s..i].to_string()), line));
            }
            b'+' | b'-' | b'*' | b'/' | b'%' | b'(' | b')' | b',' | b';' | b'=' | b'<' | b'>' => {
                out.push((Tok::Op(c), line));
                i += 1;
            }
            _ => return Err(format!("ligne {line} : caractère inattendu « {} »", src[i..].chars().next().unwrap_or('?'))),
        }
    }
    out.push((Tok::End, line));
    Ok(out)
}

struct Parser {
    t: Vec<(Tok, usize)>,
    p: usize,
    names: Vec<String>,
    ops: Vec<Op>,
    depth: usize,
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.t[self.p].0
    }
    fn next(&mut self) -> Tok {
        let t = self.t[self.p].0.clone();
        self.p = (self.p + 1).min(self.t.len() - 1);
        t
    }
    fn err<T>(&self, m: impl std::fmt::Display) -> Result<T, String> {
        Err(format!("ligne {} : {m}", self.t[self.p].1))
    }
    fn eat(&mut self, c: u8) -> Result<(), String> {
        if *self.peek() == Tok::Op(c) {
            self.next();
            Ok(())
        } else {
            self.err(format!("« {} » attendu", c as char))
        }
    }
    fn expr(&mut self, min: u8) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return self.err("expression trop imbriquée");
        }
        if self.ops.len() > MAX_OPS {
            return self.err("script trop long");
        }
        match self.next() {
            Tok::Num(n) => self.ops.push(Op::Num(n)),
            Tok::Op(b'-') => {
                self.expr(4)?;
                self.ops.push(Op::Neg);
            }
            Tok::Op(b'(') => {
                self.expr(0)?;
                self.eat(b')')?;
            }
            Tok::Id(name) if *self.peek() == Tok::Op(b'(') => {
                let Some(f) = FUNCS.iter().position(|f| f.0 == name) else {
                    return self.err(format!("fonction inconnue « {name} »"));
                };
                self.next();
                for k in 0..FUNCS[f].1 {
                    if k > 0 {
                        self.eat(b',')?;
                    }
                    self.expr(0)?;
                }
                self.eat(b')')?;
                self.ops.push(Op::Call(f as u8));
            }
            Tok::Id(name) => {
                if let Some(c) = CONSTS.iter().find(|c| c.0 == name) {
                    self.ops.push(Op::Num(c.1));
                } else if let Some(s) = self.names.iter().position(|n| *n == name) {
                    self.ops.push(Op::Load(s as u16));
                } else {
                    return self.err(format!("variable inconnue « {name} »"));
                }
            }
            _ => return self.err("expression attendue"),
        }
        while let Tok::Op(c) = *self.peek() {
            let prec = match c {
                b'<' | b'>' => 1,
                b'+' | b'-' => 2,
                b'*' | b'/' | b'%' => 3,
                _ => break,
            };
            if prec <= min {
                break;
            }
            self.next();
            self.expr(prec)?;
            self.ops.push(Op::Bin(c));
        }
        self.depth -= 1;
        Ok(())
    }
}

pub fn compile(src: &str) -> Result<Program, String> {
    let mut p = Parser {
        t: lex(src)?,
        p: 0,
        names: VARS.iter().map(|s| s.to_string()).collect(),
        ops: vec![],
        depth: 0,
    };
    loop {
        let assign = match (p.peek(), &p.t.get(p.p + 1).map(|t| &t.0)) {
            (Tok::Id(n), Some(Tok::Op(b'='))) => Some(n.clone()),
            _ => None,
        };
        let Some(name) = assign else { break };
        if CONSTS.iter().any(|c| c.0 == name) || VARS.contains(&name.as_str()) {
            return p.err(format!("« {name} » est réservé"));
        }
        p.next();
        p.next();
        p.expr(0)?;
        p.eat(b';')?;
        let slot = p.names.iter().position(|n| *n == name).unwrap_or_else(|| {
            p.names.push(name);
            p.names.len() - 1
        });
        p.ops.push(Op::Store(slot as u16));
    }
    if *p.peek() == Tok::End {
        return p.err("la dernière ligne doit donner une couleur, par ex. hsv(x, 1, 1)");
    }
    p.expr(0)?;
    if *p.peek() == Tok::Op(b';') {
        p.next();
    }
    if *p.peek() != Tok::End {
        return p.err("fin de script attendue");
    }
    Ok(Program {
        alpha: p.names.iter().position(|n| n == "alpha").map(|i| i as u16),
        slots: p.names.len(),
        ops: p.ops,
    })
}

fn zip(a: V, b: V, f: impl Fn(f32, f32) -> f32) -> V {
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}
fn wrap(a: f32, b: f32) -> f32 {
    if b == 0.0 { 0.0 } else { a.rem_euclid(b) }
}

pub fn hsv(h: f32, s: f32, v: f32) -> V {
    let h = h.rem_euclid(1.0) * 6.0;
    let f = |n: f32| {
        let k = (n + h) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    [f(5.0), f(3.0), f(1.0)]
}
pub fn hash(mut x: u32) -> f32 {
    x = (x ^ (x >> 16)).wrapping_mul(0x45d9f3b);
    x = (x ^ (x >> 16)).wrapping_mul(0x45d9f3b);
    ((x ^ (x >> 16)) & 0xffffff) as f32 / 16_777_216.0
}
/// Bruit de valeur lissé, 0..1.
pub fn noise(x: f32, y: f32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i32 as u32, fy as i32 as u32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (s(x - fx), s(y - fy));
    let g = |a: u32, b: u32| hash(ix.wrapping_add(a).wrapping_mul(0x9E37_79B1) ^ iy.wrapping_add(b).wrapping_mul(0x85EB_CA77));
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    l(l(g(0, 0), g(1, 0), u), l(g(0, 1), g(1, 1), u), v)
}

/// Mémoire réutilisée entre LED pour éviter toute allocation par image.
#[derive(Default)]
pub struct Scratch {
    stack: Vec<V>,
    slots: Vec<V>,
}

impl Program {
    /// Le script lit-il cette variable ou appelle-t-il cette fonction ?
    pub fn uses(&self, name: &str) -> bool {
        self.ops.iter().any(|o| match *o {
            Op::Load(i) => VARS.get(i as usize) == Some(&name),
            Op::Call(f) => FUNCS[f as usize].0 == name,
            _ => false,
        })
    }
    /// Retourne (couleur 0..1, opacité).
    pub fn run(&self, vars: &[f32; VARS.len()], env: &dyn Env, s: &mut Scratch) -> (V, f32) {
        s.stack.clear();
        s.slots.clear();
        s.slots.resize(self.slots.max(vars.len()), [0.0; 3]);
        for (d, v) in s.slots.iter_mut().zip(vars) {
            *d = [*v; 3];
        }
        let st = &mut s.stack;
        macro_rules! pop { () => { st.pop().unwrap_or_default() } }
        for op in &self.ops {
            let r = match *op {
                Op::Num(n) => [n; 3],
                Op::Load(i) => s.slots[i as usize],
                Op::Store(i) => {
                    s.slots[i as usize] = pop!();
                    continue;
                }
                Op::Neg => pop!().map(|v| -v),
                Op::Bin(c) => {
                    let (b, a) = (pop!(), pop!());
                    zip(a, b, |a, b| match c {
                        b'+' => a + b,
                        b'-' => a - b,
                        b'*' => a * b,
                        b'/' => if b == 0.0 { 0.0 } else { a / b },
                        b'%' => wrap(a, b),
                        b'<' => (a < b) as u8 as f32,
                        _ => (a > b) as u8 as f32,
                    })
                }
                Op::Call(f) => {
                    let (name, n) = FUNCS[f as usize];
                    let mut a = [[0.0f32; 3]; 3];
                    for k in (0..n).rev() {
                        a[k] = pop!();
                    }
                    let [a, b, c] = a;
                    match name {
                        "sin" => a.map(f32::sin),
                        "cos" => a.map(f32::cos),
                        "tan" => a.map(f32::tan),
                        "abs" => a.map(f32::abs),
                        "floor" => a.map(f32::floor),
                        "fract" => a.map(|v| v.rem_euclid(1.0)),
                        "sqrt" => a.map(|v| v.max(0.0).sqrt()),
                        "exp" => a.map(f32::exp),
                        "sat" => a.map(|v| v.clamp(0.0, 1.0)),
                        "rand" => a.map(|v| hash(v.to_bits())),
                        "min" => zip(a, b, f32::min),
                        "max" => zip(a, b, f32::max),
                        "mod" => zip(a, b, wrap),
                        "pow" => zip(a, b, |a, b| a.max(0.0).powf(b)),
                        "step" => zip(a, b, |e, v| (v >= e) as u8 as f32),
                        "atan" => zip(a, b, f32::atan2),
                        "length" => zip(a, b, f32::hypot),
                        "noise" => [noise(a[0], b[0]); 3],
                        "mix" => std::array::from_fn(|i| a[i] + (b[i] - a[i]) * c[i]),
                        "clamp" => std::array::from_fn(|i| a[i].max(b[i]).min(c[i])),
                        "smooth" => std::array::from_fn(|i| {
                            let d = b[i] - a[i];
                            let t = if d == 0.0 { 0.0 } else { ((c[i] - a[i]) / d).clamp(0.0, 1.0) };
                            t * t * (3.0 - 2.0 * t)
                        }),
                        "rgb" => [a[0], b[0], c[0]],
                        "hsv" => hsv(a[0], b[0].clamp(0.0, 1.0), c[0]),
                        "pal" => env.palette(a[0]),
                        "screen" => env.screen(a[0], b[0]),
                        "band" => [env.band(a[0]); 3],
                        "if" => if a[0] > 0.0 { b } else { c },
                        _ => [0.0; 3],
                    }
                }
            };
            st.push(r);
        }
        let ok = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        let c = pop!().map(ok);
        (c, self.alpha.map_or(1.0, |i| ok(s.slots[i as usize][0])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct E;
    impl Env for E {
        fn palette(&self, p: f32) -> V { [p, 0.0, 0.0] }
        fn screen(&self, _: f32, _: f32) -> V { [0.0; 3] }
        fn band(&self, p: f32) -> f32 { p }
    }
    fn ev(s: &str) -> V {
        let mut v = [0.0; VARS.len()];
        v[0] = 0.25;
        compile(s).unwrap().run(&v, &E, &mut Scratch::default()).0
    }
    #[test]
    fn priorites() {
        assert_eq!(ev("1 - 0.25 - 0.25"), [0.5; 3]);
        assert_eq!(ev("0.1 + 0.2 * 2"), [0.5; 3]);
        assert_eq!(ev("(1 + 1) / 4"), [0.5; 3]);
        assert_eq!(ev("-x + 1"), [0.75; 3]);
        assert_eq!(ev("0.2 + 0.1 > 0.25"), [1.0; 3]);
        assert_eq!(ev("-0.5 * -1"), [0.5; 3]);
    }
    #[test]
    fn couleurs_et_variables() {
        assert_eq!(ev("a = x * 2; rgb(a, 0, 1)"), [0.5, 0.0, 1.0]);
        assert_eq!(ev("hsv(0, 1, 1)"), [1.0, 0.0, 0.0]);
        let g = ev("hsv(1/3, 1, 1)");
        assert!(g[1] > 0.99 && g[0] < 0.01 && g[2] < 0.01, "{g:?}");
        assert_eq!(ev("// commentaire\npal(0.5);"), [0.5, 0.0, 0.0]);
    }
    #[test]
    fn robuste() {
        assert_eq!(ev("1 / 0"), [0.0; 3]);
        assert_eq!(ev("exp(9999) - exp(9999)"), [0.0; 3]);
        for bad in ["", "foo", "foo(1)", "sin(1", "x = 1; x", "1 1", "a = 1;", "é", "1..2", "sin()", "a = b; a"] {
            assert!(compile(bad).is_err(), "{bad}");
        }
        assert!(compile(&"(".repeat(5000)).is_err());
        assert!(compile(&"-".repeat(5000)).is_err());
        assert!(compile(&vec!["1"; 200].join("+")).is_ok());
    }
    #[test]
    fn alpha() {
        let p = compile("alpha = 0.5; 1").unwrap();
        assert_eq!(p.run(&[0.0; VARS.len()], &E, &mut Scratch::default()).1, 0.5);
    }
    #[test]
    fn dependances() {
        let p = compile("// bass gpu\nbasse = x; rgb(basse, cpu, band(0))").unwrap();
        assert!(p.uses("cpu") && p.uses("band") && !p.uses("bass") && !p.uses("gpu"));
    }
    #[test]
    fn script_par_defaut() {
        compile(crate::model::DEFAULT_SCRIPT).unwrap();
    }
}
