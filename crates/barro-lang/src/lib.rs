//! The Barro language.
//!
//! A script is a list of named parts. [`parse`] reads it into [`Definition`]s
//! and [`build`] resolves the definitions of a scene into an SDF graph. The
//! renderer and the mesher only see that graph; they do not know the language.

mod ast;
mod build;
mod diag;
mod parser;

pub use ast::{Arg, Definition, Expr, Span, Spanned};
pub use build::{build, Model};
pub use diag::{Diagnostic, Severity};
pub use parser::{parse, Parsed};
