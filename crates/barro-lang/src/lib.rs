//! The Barro language.
//!
//! A script is a list of named parts. [`parse`] reads it into [`Statement`]s
//! and [`build`] resolves the definitions of a scene into an SDF graph. The
//! renderer and the mesher only see that graph; they do not know the language.

mod ast;
mod build;
mod diag;
mod mesh;
mod parser;
mod spline;

pub use ast::{
    Arg, BinOp, Definition, Expr, Removal, Span, Spanned, Statement, Target, TargetLine,
};
pub use build::{build, build_with, Model, OPERATIONS};
pub use diag::{Diagnostic, Severity};
pub use mesh::{LoadedMesh, MeshInfo, Meshes, Only, Placing, DEFAULT_DETAIL, DETAIL, MOST_MESHES};
pub use parser::{parse, Parsed};

/// The language reference, short enough to hand to an agent.
pub const SPEC: &str = include_str!("../spec.md");
