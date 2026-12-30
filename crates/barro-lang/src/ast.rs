//! Syntax tree of a Barro script.

use std::ops::Range;
use std::sync::Arc;

/// Byte range in the source of the script.
pub type Span = Range<usize>;

#[derive(Clone, Debug, PartialEq)]
pub struct Spanned<T> {
    pub node: T,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
}

impl BinOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number(f64),
    /// `"body.stl"`: the name of a file.
    Text(String),
    /// `(x, y, z)`
    Tuple(Vec<Spanned<Expr>>),
    /// `[a, b, c]`
    List(Vec<Spanned<Expr>>),
    /// A reference to a named part, or a direction such as `up`.
    Ref(String),
    /// `name(args)`. `a |> f(b)` is parsed as `f(a, b)`.
    Call {
        name: Spanned<String>,
        args: Vec<Arg>,
    },
    /// `-a`
    Neg(Box<Spanned<Expr>>),
    /// `a + b`, `a - b`, `a * b`, `a / b`
    Binary {
        op: BinOp,
        lhs: Box<Spanned<Expr>>,
        rhs: Box<Spanned<Expr>>,
    },
    /// `part.top` or `part.local(u, v, w)`
    Anchor {
        base: Box<Spanned<Expr>>,
        name: Spanned<String>,
        args: Option<Vec<Spanned<Expr>>>,
    },
}

impl Expr {
    /// Calls `visit` with every name this expression refers to.
    pub fn references(&self, visit: &mut impl FnMut(&str)) {
        match self {
            Expr::Number(_) | Expr::Text(_) => {}
            Expr::Ref(name) => visit(name),
            Expr::Tuple(items) | Expr::List(items) => {
                items.iter().for_each(|i| i.node.references(visit))
            }
            Expr::Call { args, .. } => args.iter().for_each(|a| a.value.node.references(visit)),
            Expr::Neg(inner) => inner.node.references(visit),
            Expr::Binary { lhs, rhs, .. } => {
                lhs.node.references(visit);
                rhs.node.references(visit);
            }
            Expr::Anchor { base, args, .. } => {
                base.node.references(visit);
                args.iter().flatten().for_each(|a| a.node.references(visit));
            }
        }
    }
}

/// `value`, `name: value` or `name[a, b]` (short for `name: [a, b]`).
#[derive(Clone, Debug, PartialEq)]
pub struct Arg {
    pub name: Option<Spanned<String>>,
    pub value: Spanned<Expr>,
}

/// One `name = expression` of a script: a named part of the scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Definition {
    pub name: Spanned<String>,
    pub value: Spanned<Expr>,
    /// Span of the whole statement.
    pub span: Span,
    /// The script this definition came from; all spans index into it.
    pub source: Arc<String>,
}

impl Definition {
    /// The statement as it was written.
    pub fn text(&self) -> &str {
        &self.source[self.span.clone()]
    }

    /// True when the definition refers to `name`.
    pub fn uses(&self, name: &str) -> bool {
        let mut found = false;
        self.value.node.references(&mut |n| found |= n == name);
        found
    }
}

/// `remove(a, b)`: deletes definitions from the scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Removal {
    pub names: Vec<Spanned<String>>,
    pub source: Arc<String>,
}

/// What the model is made for. It decides which checks judge it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    /// A piece for a 3D printer: walls, supports, the bed. The default.
    #[default]
    Print,
    /// A model only to be looked at: nothing about printing is asked of it.
    Display,
}

impl Target {
    pub const ALL: [Target; 2] = [Target::Print, Target::Display];

    pub fn name(self) -> &'static str {
        match self {
            Target::Print => "print",
            Target::Display => "display",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|target| target.name() == name)
    }
}

/// `target display`: says what the scene is made for.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetLine {
    pub value: Spanned<String>,
    pub source: Arc<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Statement {
    Define(Definition),
    Remove(Removal),
    Target(TargetLine),
}
