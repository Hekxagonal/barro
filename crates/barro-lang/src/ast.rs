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

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number(f64),
    /// `(x, y, z)`
    Tuple(Vec<Spanned<Expr>>),
    /// `[a, b, c]`
    List(Vec<Spanned<Expr>>),
    /// A reference to a named part.
    Ref(String),
    /// `name(args)`. `a |> f(b)` is parsed as `f(a, b)`.
    Call {
        name: Spanned<String>,
        args: Vec<Arg>,
    },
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
}
