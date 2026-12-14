//! Turns the definitions of a scene into an SDF graph.
//!
//! This is where the meaning of the language lives: which functions exist,
//! what their arguments are, and the errors that teach how to fix a script.

use std::collections::HashMap;

use barro_sdf::{Node, PartId, Vec3};

use crate::ast::{Arg, Definition, Expr, Spanned};
use crate::diag::Diagnostic;

/// A scene, resolved.
#[derive(Clone, Debug)]
pub struct Model {
    /// Name of every part; a [`PartId`] indexes this list.
    pub parts: Vec<String>,
    /// The parts no other part uses. With exactly one, it is the model.
    pub roots: Vec<String>,
    /// Hard union of the roots; `None` when the scene is empty.
    pub root: Option<Node>,
    pub warnings: Vec<Diagnostic>,
}

const SHAPES: &[&str] = &["sphere", "ellipsoid"];
const OPERATIONS: &[&str] = &["blend"];

/// Resolves `definitions` (unique names, in scene order). Returns every error
/// found, not only the first.
pub fn build(definitions: &[Definition]) -> Result<Model, Vec<Diagnostic>> {
    let mut builder = Builder {
        definitions,
        index: definitions
            .iter()
            .enumerate()
            .map(|(i, d)| (d.name.node.as_str(), i))
            .collect(),
        state: vec![State::New; definitions.len()],
        used: vec![false; definitions.len()],
        errors: Vec::new(),
    };
    for i in 0..definitions.len() {
        builder.definition(i);
    }
    if !builder.errors.is_empty() {
        return Err(builder.errors);
    }

    let mut roots = Vec::new();
    let mut root: Option<Node> = None;
    for (i, definition) in definitions.iter().enumerate() {
        if builder.used[i] {
            continue;
        }
        if let State::Done(node) = &builder.state[i] {
            roots.push(definition.name.node.clone());
            root = Some(match root {
                Some(r) => Node::blend(r, node.clone(), 0.0),
                None => node.clone(),
            });
        }
    }
    let mut warnings = Vec::new();
    if roots.len() > 1 {
        warnings.push(
            Diagnostic::warning(format!(
                "{} parts are not used by any other part: {}",
                roots.len(),
                quote_list(&roots)
            ))
            .help("the model is the part no other part uses; join them with `blend` or remove the extra ones"),
        );
    }
    Ok(Model {
        parts: definitions.iter().map(|d| d.name.node.clone()).collect(),
        roots,
        root,
        warnings,
    })
}

#[derive(Clone)]
enum State {
    New,
    Visiting,
    Done(Node),
    Failed,
}

struct Builder<'a> {
    definitions: &'a [Definition],
    index: HashMap<&'a str, usize>,
    state: Vec<State>,
    used: Vec<bool>,
    errors: Vec<Diagnostic>,
}

/// Arguments of one call, consumed as the function reads them.
struct Args<'a> {
    function: &'a Spanned<String>,
    positional: Vec<&'a Spanned<Expr>>,
    named: Vec<(&'a Spanned<String>, &'a Spanned<Expr>, bool)>,
}

impl<'a> Args<'a> {
    fn new(function: &'a Spanned<String>, args: &'a [Arg]) -> Self {
        let mut positional = Vec::new();
        let mut named = Vec::new();
        for arg in args {
            match &arg.name {
                Some(name) => named.push((name, &arg.value, false)),
                None => positional.push(&arg.value),
            }
        }
        Self {
            function,
            positional,
            named,
        }
    }

    fn take(&mut self, name: &str) -> Option<&'a Spanned<Expr>> {
        let entry = self
            .named
            .iter_mut()
            .find(|(n, _, taken)| !taken && n.node == name)?;
        entry.2 = true;
        Some(entry.1)
    }
}

impl<'a> Builder<'a> {
    fn error(&mut self, def: usize, span: &crate::ast::Span, diagnostic: Diagnostic) {
        let definition = &self.definitions[def];
        self.errors.push(
            diagnostic
                .part(definition.name.node.clone())
                .at(&definition.source, span.clone()),
        );
    }

    fn definition(&mut self, i: usize) -> Option<Node> {
        match &self.state[i] {
            State::Done(node) => return Some(node.clone()),
            State::Failed | State::Visiting => return None,
            State::New => {}
        }
        self.state[i] = State::Visiting;
        let value = &self.definitions[i].value;
        let node = self.shape(value, i);
        self.state[i] = match &node {
            Some(node) => State::Done(node.clone()),
            None => State::Failed,
        };
        node
    }

    /// Evaluates an expression that must be a shape.
    fn shape(&mut self, expr: &'a Spanned<Expr>, def: usize) -> Option<Node> {
        match &expr.node {
            Expr::Call { name, args } => self.call(name, args, expr, def),
            Expr::Ref(name) => self.reference(name, expr, def),
            other => {
                let what = describe(other);
                self.error(
                    def,
                    &expr.span,
                    Diagnostic::error(format!("expected a shape here, found {what}"))
                        .help("use a shape such as `sphere(r: 0.5)` or the name of a part"),
                );
                None
            }
        }
    }

    fn reference(&mut self, name: &str, expr: &Spanned<Expr>, def: usize) -> Option<Node> {
        let Some(&target) = self.index.get(name) else {
            let names: Vec<&str> = self
                .definitions
                .iter()
                .map(|d| d.name.node.as_str())
                .collect();
            let help = match closest(name, &names) {
                Some(s) => format!("did you mean `{s}`?"),
                None => format!("define the part before using it: `{name} = sphere(r: 0.5)`"),
            };
            self.error(
                def,
                &expr.span,
                Diagnostic::error(format!("part `{name}` does not exist")).help(help),
            );
            return None;
        };
        if let State::Visiting = self.state[target] {
            let diagnostic = if target == def {
                Diagnostic::error(format!("`{name}` is used in its own definition")).help(format!(
                    "a part cannot use itself; give the result a new name, such as `{name}_2 = ...`"
                ))
            } else {
                Diagnostic::error(format!(
                    "`{name}` and `{}` depend on each other",
                    self.definitions[def].name.node
                ))
                .help("a part can only use parts that do not depend on it")
            };
            self.error(def, &expr.span, diagnostic);
            return None;
        }
        self.used[target] = true;
        // An error in `target` was already reported where it happened.
        self.definition(target)
    }

    fn call(
        &mut self,
        name: &'a Spanned<String>,
        args: &'a [Arg],
        expr: &'a Spanned<Expr>,
        def: usize,
    ) -> Option<Node> {
        let part = def.min(PartId::MAX as usize) as PartId;
        let mut args = Args::new(name, args);
        let node = match name.node.as_str() {
            "sphere" => {
                let center = self.center(&mut args, def);
                let radius = self.required_number(
                    &mut args,
                    "r",
                    "the radius",
                    "sphere(at: (0, 1, 0), r: 0.5)",
                    def,
                );
                self.no_positional(&args, "sphere(at: (0, 1, 0), r: 0.5)", def);
                self.finish(&args, &["at", "r"], def);
                let radius = self.positive(radius, "the radius `r`", def)?;
                Node::sphere(center?, radius, part)
            }
            "ellipsoid" => {
                let center = self.center(&mut args, def);
                const EXAMPLE: &str = "ellipsoid(at: (0, 1, 0), size[0.4, 0.5, 0.45])";
                let size = match args.take("size") {
                    Some(value) => self.size(value, def),
                    None => {
                        self.error(
                            def,
                            &name.span,
                            Diagnostic::error("`ellipsoid` needs `size` (the three radii)")
                                .help(format!("example: {EXAMPLE}")),
                        );
                        None
                    }
                };
                self.no_positional(&args, EXAMPLE, def);
                self.finish(&args, &["at", "size"], def);
                Node::ellipsoid(center?, size?, part)
            }
            "blend" => {
                let k = match args.take("k") {
                    Some(value) => {
                        let k = self.number(value, def);
                        match k {
                            Some(k) if k < 0.0 => {
                                self.error(
                                    def,
                                    &value.span,
                                    Diagnostic::error(format!("`k` cannot be negative ({k})"))
                                        .help(
                                        "`k` is the fillet radius; use `k: 0` for a hard junction",
                                    ),
                                );
                                None
                            }
                            other => other.map(Some),
                        }
                    }
                    None => Some(None),
                };
                self.finish(&args, &["k"], def);
                if args.positional.len() < 2 {
                    self.error(
                        def,
                        &expr.span,
                        Diagnostic::error(format!(
                            "`blend` joins at least two shapes, got {}",
                            args.positional.len()
                        ))
                        .help("example: blend(torso, neck, k: 0.15)"),
                    );
                    return None;
                }
                let shapes: Vec<Option<Node>> = args
                    .positional
                    .iter()
                    .map(|value| self.shape(value, def))
                    .collect();
                let k = k?;
                let mut shapes = shapes
                    .into_iter()
                    .collect::<Option<Vec<Node>>>()?
                    .into_iter();
                let first = shapes.next()?;
                shapes.fold(first, |a, b| {
                    let k = k.unwrap_or_else(|| default_k(&a, &b));
                    Node::blend(a, b, k)
                })
            }
            other => {
                let all: Vec<&str> = SHAPES.iter().chain(OPERATIONS).copied().collect();
                let mut help = format!(
                    "shapes: {}; operations: {}",
                    SHAPES.join(", "),
                    OPERATIONS.join(", ")
                );
                if let Some(s) = closest(other, &all) {
                    help = format!("did you mean `{s}`? {help}");
                }
                self.error(
                    def,
                    &name.span,
                    Diagnostic::error(format!("function `{other}` does not exist")).help(help),
                );
                return None;
            }
        };
        Some(node)
    }

    /// The optional `at:` argument; the origin when absent.
    fn center(&mut self, args: &mut Args<'a>, def: usize) -> Option<Vec3> {
        match args.take("at") {
            Some(value) => self.vec3(value, "`at`", def),
            None => Some(Vec3::ZERO),
        }
    }

    fn required_number(
        &mut self,
        args: &mut Args<'a>,
        name: &str,
        meaning: &str,
        example: &str,
        def: usize,
    ) -> Option<f32> {
        match args.take(name) {
            Some(value) => self.number(value, def).map(|v| (v, value)).map(|(v, _)| v),
            None => {
                let function = args.function;
                self.error(
                    def,
                    &function.span,
                    Diagnostic::error(format!("`{}` needs `{name}` ({meaning})", function.node))
                        .help(format!("example: {example}")),
                );
                None
            }
        }
    }

    fn positive(&mut self, value: Option<f32>, what: &str, def: usize) -> Option<f32> {
        let value = value?;
        if value > 0.0 {
            return Some(value);
        }
        let span = self.definitions[def].value.span.clone();
        self.error(
            def,
            &span,
            Diagnostic::error(format!("{what} must be greater than zero ({value})")),
        );
        None
    }

    fn number(&mut self, expr: &Spanned<Expr>, def: usize) -> Option<f32> {
        match &expr.node {
            Expr::Number(n) if n.is_finite() => Some(*n as f32),
            other => {
                let what = describe(other);
                self.error(
                    def,
                    &expr.span,
                    Diagnostic::error(format!("expected a number here, found {what}")),
                );
                None
            }
        }
    }

    fn vec3(&mut self, expr: &Spanned<Expr>, name: &str, def: usize) -> Option<Vec3> {
        let items = match &expr.node {
            Expr::Tuple(items) | Expr::List(items) if items.len() == 3 => items,
            other => {
                let what = match other {
                    Expr::Tuple(items) | Expr::List(items) => {
                        format!("{} values", items.len())
                    }
                    other => describe(other).to_string(),
                };
                self.error(
                    def,
                    &expr.span,
                    Diagnostic::error(format!(
                        "{name} is a point with three numbers, found {what}"
                    ))
                    .help("write it as (x, y, z): X to the right, Y up, Z to the front"),
                );
                return None;
            }
        };
        let values: Vec<Option<f32>> = items.iter().map(|item| self.number(item, def)).collect();
        Some(Vec3::new(values[0]?, values[1]?, values[2]?))
    }

    /// `size[rx, ry, rz]`, or one number for the three radii.
    fn size(&mut self, expr: &Spanned<Expr>, def: usize) -> Option<Vec3> {
        let size = match &expr.node {
            Expr::Number(_) => Vec3::splat(self.number(expr, def)?),
            _ => self.vec3(expr, "`size`", def)?,
        };
        if size.min_element() > 0.0 {
            return Some(size);
        }
        self.error(
            def,
            &expr.span,
            Diagnostic::error("the three radii of `size` must be greater than zero"),
        );
        None
    }

    fn no_positional(&mut self, args: &Args<'a>, example: &str, def: usize) {
        if let Some(extra) = args.positional.first() {
            self.error(
                def,
                &extra.span,
                Diagnostic::error(format!(
                    "`{}` only takes named arguments",
                    args.function.node
                ))
                .help(format!("example: {example}")),
            );
        }
    }

    /// Reports named arguments the function did not read.
    fn finish(&mut self, args: &Args<'a>, accepted: &[&str], def: usize) {
        for (name, _, taken) in &args.named {
            if *taken {
                continue;
            }
            let message = if accepted.contains(&name.node.as_str()) {
                format!("`{}` appears twice", name.node)
            } else {
                format!("`{}` has no argument `{}`", args.function.node, name.node)
            };
            let mut help = format!("accepted arguments: {}", accepted.join(", "));
            if let Some(s) = closest(&name.node, accepted) {
                if s != name.node {
                    help = format!("did you mean `{s}`? {help}");
                }
            }
            self.error(def, &name.span, Diagnostic::error(message).help(help));
        }
    }
}

/// Fillet used when a blend does not say its `k`: a quarter of the thinnest
/// side, so a chain of blends does not swell the model.
fn default_k(a: &Node, b: &Node) -> f32 {
    let thin = |n: &Node| (n.bounds().size() * 0.5).min_element();
    0.25 * thin(a).min(thin(b))
}

fn describe(expr: &Expr) -> &'static str {
    match expr {
        Expr::Number(_) => "a number",
        Expr::Tuple(_) => "a point",
        Expr::List(_) => "a list",
        Expr::Ref(_) => "the name of a part",
        Expr::Call { .. } => "a shape",
    }
}

fn quote_list(names: &[String]) -> String {
    names
        .iter()
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The candidate closest to `name`, when it is close enough to be a typo.
fn closest<'c>(name: &str, candidates: &[&'c str]) -> Option<&'c str> {
    candidates
        .iter()
        .map(|c| (edit_distance(name, c), *c))
        .filter(|(d, c)| *d <= 2 && *d < c.len().max(name.len()))
        .min_by_key(|(d, _)| *d)
        .map(|(_, c)| c)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut previous = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let current = row[j];
            row[j] = (previous + usize::from(a[i - 1] != b[j - 1]))
                .min(row[j] + 1)
                .min(row[j - 1] + 1);
            previous = current;
        }
    }
    row[b.len()]
}
