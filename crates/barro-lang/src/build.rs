//! Turns the definitions of a scene into an SDF graph.
//!
//! This is where the meaning of the language lives: which functions exist,
//! what their arguments are, how parts anchor to each other, and the errors
//! that teach how to fix a script.

use std::collections::HashMap;
use std::sync::Arc;

use barro_sdf::{Aabb, Node, PartId, Vec3, MAX_DEPTH};

use crate::ast::{Arg, BinOp, Definition, Expr, Span, Spanned};
use crate::diag::Diagnostic;
use crate::spline;

/// A scene, resolved.
#[derive(Clone, Debug)]
pub struct Model {
    /// Name of every definition; a [`PartId`] indexes this list.
    pub parts: Vec<String>,
    /// The shape of each definition; `None` for numbers and points.
    pub nodes: Vec<Option<Node>>,
    /// The shapes no other definition uses. With exactly one, it is the model.
    pub roots: Vec<String>,
    /// Hard union of the roots; `None` when the scene has no shape.
    pub root: Option<Node>,
    pub warnings: Vec<Diagnostic>,
}

const SHAPES: &[&str] = &["sphere", "ellipsoid", "capsule", "sweep"];
const OPERATIONS: &[&str] = &["blend", "carve", "flat_base", "hollow", "mirror_x"];
const ANCHORS: &[&str] = &[
    "top", "bottom", "left", "right", "front", "back", "center", "start", "end", "axis", "local",
];
const ANCHOR_HELP: &str =
    "top, bottom, left, right, front, back, center, start, end, axis(t), local(u, v, w)";

/// Unit vectors with a name. X is right, Y is up, Z is the front.
const DIRECTIONS: [(&str, Vec3); 6] = [
    ("left", Vec3::NEG_X),
    ("right", Vec3::X),
    ("down", Vec3::NEG_Y),
    ("up", Vec3::Y),
    ("back", Vec3::NEG_Z),
    ("front", Vec3::Z),
];
/// Anchor of the extreme point along each of [`DIRECTIONS`].
const EXTREMES: [&str; 6] = ["left", "right", "bottom", "top", "back", "front"];

/// Where a part is, so other parts can anchor to it.
#[derive(Clone, Debug)]
struct Frame {
    bounds: Aabb,
    /// Farthest point of the surface along each of [`DIRECTIONS`].
    extremes: [Vec3; 6],
    /// Centre line of a sweep or capsule.
    axis: Option<Arc<Vec<(Vec3, f32)>>>,
}

impl Frame {
    fn of_box(center: Vec3, half: Vec3) -> Frame {
        Frame {
            bounds: Aabb::from_center_half(center, half),
            extremes: DIRECTIONS.map(|(_, d)| center + d * half),
            axis: None,
        }
    }

    fn of_chain(node: &Node, points: Vec<(Vec3, f32)>) -> Frame {
        let extremes = DIRECTIONS.map(|(_, d)| {
            let mut best = points[0].0 + d * points[0].1;
            for (p, r) in &points[1..] {
                let candidate = *p + d * *r;
                if candidate.dot(d) > best.dot(d) {
                    best = candidate;
                }
            }
            best
        });
        Frame {
            bounds: node.bounds(),
            extremes,
            axis: Some(Arc::new(points)),
        }
    }

    /// Frame of the union of two parts.
    fn union(&self, other: &Frame, bounds: Aabb) -> Frame {
        let mut extremes = self.extremes;
        for (i, (_, d)) in DIRECTIONS.iter().enumerate() {
            if other.extremes[i].dot(*d) > extremes[i].dot(*d) {
                extremes[i] = other.extremes[i];
            }
        }
        Frame {
            bounds,
            extremes,
            axis: None,
        }
    }

    fn mirrored_x(&self) -> Frame {
        let flip = |p: Vec3| Vec3::new(-p.x, p.y, p.z);
        let e = self.extremes;
        Frame {
            bounds: Aabb::new(
                Vec3::new(-self.bounds.max.x, self.bounds.min.y, self.bounds.min.z),
                Vec3::new(-self.bounds.min.x, self.bounds.max.y, self.bounds.max.z),
            ),
            extremes: [
                flip(e[1]),
                flip(e[0]),
                flip(e[2]),
                flip(e[3]),
                flip(e[4]),
                flip(e[5]),
            ],
            axis: None,
        }
    }
}

/// Point at fraction `t` of the length of a centre line. Outside 0..1 it
/// continues straight from the end.
fn axis_point(axis: &[(Vec3, f32)], t: f32) -> Vec3 {
    let lengths: Vec<f32> = axis
        .windows(2)
        .map(|w| (w[1].0 - w[0].0).length())
        .collect();
    let total: f32 = lengths.iter().sum();
    let mut target = t * total;
    let mut segment = 0;
    while target > lengths[segment] && segment + 1 < lengths.len() {
        target -= lengths[segment];
        segment += 1;
    }
    let (a, b) = (axis[segment].0, axis[segment + 1].0);
    a + (b - a).normalize_or_zero() * target
}

#[derive(Clone, Debug)]
struct Shape {
    node: Node,
    frame: Frame,
}

#[derive(Clone, Debug)]
enum Value {
    Number(f32),
    Point(Vec3),
    Shape(Box<Shape>),
}

impl Value {
    fn kind(&self) -> &'static str {
        match self {
            Value::Number(_) => "a number",
            Value::Point(_) => "a point",
            Value::Shape(_) => "a shape",
        }
    }
}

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
    for (i, definition) in definitions.iter().enumerate() {
        let name = &definition.name;
        if DIRECTIONS.iter().any(|(d, _)| *d == name.node) {
            builder.error(
                i,
                &name.span,
                Diagnostic::error(format!(
                    "`{}` is a direction and cannot name a part",
                    name.node
                ))
                .help(format!("pick another name, such as `{}_part`", name.node)),
            );
            builder.state[i] = State::Failed;
        }
        builder.definition(i);
    }
    if !builder.errors.is_empty() {
        return Err(builder.errors);
    }

    let mut roots = Vec::new();
    let mut root: Option<Node> = None;
    let mut nodes = Vec::with_capacity(definitions.len());
    for (i, definition) in definitions.iter().enumerate() {
        let State::Done(Value::Shape(shape)) = &builder.state[i] else {
            nodes.push(None);
            continue;
        };
        nodes.push(Some(shape.node.clone()));
        if !builder.used[i] {
            roots.push(definition.name.node.clone());
            root = Some(match root {
                Some(r) => Node::blend(r, shape.node.clone(), 0.0),
                None => shape.node.clone(),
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
            .help("the model is the part no other part uses; join them with `blend` or drop the extra ones with `remove(name)`"),
        );
    }
    Ok(Model {
        parts: definitions.iter().map(|d| d.name.node.clone()).collect(),
        nodes,
        roots,
        root,
        warnings,
    })
}

#[derive(Clone)]
enum State {
    New,
    Visiting,
    Done(Value),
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
    fn error(&mut self, def: usize, span: &Span, diagnostic: Diagnostic) {
        let definition = &self.definitions[def];
        self.errors.push(
            diagnostic
                .part(definition.name.node.clone())
                .at(&definition.source, span.clone()),
        );
    }

    fn definition(&mut self, i: usize) -> Option<Value> {
        match &self.state[i] {
            State::Done(value) => return Some(value.clone()),
            State::Failed | State::Visiting => return None,
            State::New => {}
        }
        self.state[i] = State::Visiting;
        let definitions = self.definitions;
        let expr = &definitions[i].value;
        let mut value = self.eval(expr, i);
        if let Some(Value::Shape(shape)) = &value {
            if shape.node.depth() > MAX_DEPTH {
                self.error(
                    i,
                    &expr.span,
                    Diagnostic::error("this shape nests too many operations inside each other")
                        .help("carve the pieces one at a time, each in its own named part"),
                );
                value = None;
            }
        }
        self.state[i] = match &value {
            Some(value) => State::Done(value.clone()),
            None => State::Failed,
        };
        value
    }

    fn eval(&mut self, expr: &'a Spanned<Expr>, def: usize) -> Option<Value> {
        match &expr.node {
            Expr::Number(n) => Some(Value::Number(*n as f32)),
            Expr::Tuple(items) => {
                if items.len() != 3 {
                    self.error(
                        def,
                        &expr.span,
                        Diagnostic::error(format!(
                            "a point has three numbers, found {} values",
                            items.len()
                        ))
                        .help("write it as (x, y, z): X to the right, Y up, Z to the front"),
                    );
                    return None;
                }
                let values: Vec<Option<f32>> =
                    items.iter().map(|item| self.number(item, def)).collect();
                Some(Value::Point(Vec3::new(values[0]?, values[1]?, values[2]?)))
            }
            Expr::List(_) => {
                self.error(
                    def,
                    &expr.span,
                    Diagnostic::error("a list is not a value on its own").help(
                        "lists only go in `spline[...]`, `radius[...]` and `size[...]`; a point is written (x, y, z)",
                    ),
                );
                None
            }
            Expr::Ref(name) => self.reference(name, expr, def),
            Expr::Call { name, args } => self
                .call(name, args, expr, def)
                .map(|shape| Value::Shape(Box::new(shape))),
            Expr::Neg(inner) => match self.eval(inner, def)? {
                Value::Number(n) => Some(Value::Number(-n)),
                Value::Point(p) => Some(Value::Point(-p)),
                Value::Shape(_) => {
                    self.error(
                        def,
                        &expr.span,
                        Diagnostic::error("`-` does not work on a shape")
                            .help("to remove a shape from another, use `carve(a, b)`"),
                    );
                    None
                }
            },
            Expr::Binary { op, lhs, rhs } => {
                let (a, b) = (self.eval(lhs, def), self.eval(rhs, def));
                self.binary(*op, a?, b?, expr, def)
            }
            Expr::Anchor { base, name, args } => self.anchor(base, name, args.as_deref(), def),
        }
    }

    fn binary(
        &mut self,
        op: BinOp,
        a: Value,
        b: Value,
        expr: &Spanned<Expr>,
        def: usize,
    ) -> Option<Value> {
        use BinOp::{Add, Div, Mul, Sub};
        use Value as V;
        let value = match (op, &a, &b) {
            (Div, V::Number(_) | V::Point(_), V::Number(b)) if *b == 0.0 => {
                self.error(def, &expr.span, Diagnostic::error("division by zero"));
                return None;
            }
            (Add, V::Number(a), V::Number(b)) => V::Number(a + b),
            (Sub, V::Number(a), V::Number(b)) => V::Number(a - b),
            (Mul, V::Number(a), V::Number(b)) => V::Number(a * b),
            (Div, V::Number(a), V::Number(b)) => V::Number(a / b),
            (Add, V::Point(a), V::Point(b)) => V::Point(*a + *b),
            (Sub, V::Point(a), V::Point(b)) => V::Point(*a - *b),
            (Mul, V::Point(a), V::Number(b)) | (Mul, V::Number(b), V::Point(a)) => {
                V::Point(*a * *b)
            }
            (Div, V::Point(a), V::Number(b)) => V::Point(*a / *b),
            _ => {
                let help = if matches!(a, V::Shape(_)) || matches!(b, V::Shape(_)) {
                    "shapes are joined with `blend(a, b)` and subtracted with `carve(a, b)`"
                } else {
                    "points add and subtract with points, and multiply and divide by numbers: `neck.end + up * 0.3`"
                };
                self.error(
                    def,
                    &expr.span,
                    Diagnostic::error(format!(
                        "`{}` does not work between {} and {}",
                        op.symbol(),
                        a.kind(),
                        b.kind()
                    ))
                    .help(help),
                );
                return None;
            }
        };
        Some(value)
    }

    fn reference(&mut self, name: &str, expr: &Spanned<Expr>, def: usize) -> Option<Value> {
        if let Some((_, direction)) = DIRECTIONS.iter().find(|(d, _)| *d == name) {
            return Some(Value::Point(*direction));
        }
        let Some(&target) = self.index.get(name) else {
            // Not the part being defined: it cannot use itself.
            let names: Vec<&str> = self
                .definitions
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != def)
                .map(|(_, d)| d.name.node.as_str())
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

    fn anchor(
        &mut self,
        base: &'a Spanned<Expr>,
        name: &'a Spanned<String>,
        args: Option<&'a [Spanned<Expr>]>,
        def: usize,
    ) -> Option<Value> {
        let value = self.eval(base, def)?;
        let anchor = name.node.as_str();
        let shape = match value {
            Value::Shape(shape) => shape,
            Value::Point(p) => {
                let component = match anchor {
                    "x" => Some(p.x),
                    "y" => Some(p.y),
                    "z" => Some(p.z),
                    _ => None,
                };
                if component.is_none() {
                    self.error(
                        def,
                        &name.span,
                        Diagnostic::error(format!("a point has no `{anchor}`"))
                            .help("a point has `x`, `y` and `z`"),
                    );
                }
                return component.map(Value::Number);
            }
            Value::Number(_) => {
                self.error(
                    def,
                    &name.span,
                    Diagnostic::error(format!("a number has no `{anchor}`")),
                );
                return None;
            }
        };
        let frame = &shape.frame;

        if !ANCHORS.contains(&anchor) {
            let mut help = format!("anchors: {ANCHOR_HELP}");
            if let Some(s) = closest(anchor, ANCHORS) {
                help = format!("did you mean `{s}`? {help}");
            }
            self.error(
                def,
                &name.span,
                Diagnostic::error(format!("there is no anchor `{anchor}`")).help(help),
            );
            return None;
        }
        let wanted = match anchor {
            "axis" => 1,
            "local" => 3,
            _ => 0,
        };
        let given = args.map_or(0, |a| a.len());
        if given != wanted {
            let help = match anchor {
                "axis" => "part.axis(0.5) is the middle of the centre line".to_string(),
                "local" => {
                    "part.local(0, 1, 0) is the top of the part's box; each value goes from -1 to 1"
                        .to_string()
                }
                other => format!("write it without arguments: part.{other}"),
            };
            self.error(
                def,
                &name.span,
                Diagnostic::error(format!(
                    "`{anchor}` takes {wanted} number{}, got {given}",
                    if wanted == 1 { "" } else { "s" }
                ))
                .help(help),
            );
            return None;
        }
        let numbers: Vec<Option<f32>> = args
            .unwrap_or(&[])
            .iter()
            .map(|a| self.number(a, def))
            .collect();
        let numbers = numbers.into_iter().collect::<Option<Vec<f32>>>()?;

        if let Some(i) = EXTREMES.iter().position(|e| *e == anchor) {
            return Some(Value::Point(frame.extremes[i]));
        }
        let point = match anchor {
            "center" => frame.bounds.center(),
            "local" => {
                frame.bounds.center()
                    + frame.bounds.size() * 0.5 * Vec3::new(numbers[0], numbers[1], numbers[2])
            }
            _ => {
                let Some(axis) = &frame.axis else {
                    self.error(
                        def,
                        &name.span,
                        Diagnostic::error(format!(
                            "`{anchor}` needs a centre line, and this part has none"
                        ))
                        .help("only `sweep` and `capsule` have `start`, `end` and `axis(t)`; every part has top, bottom, left, right, front, back, center and local(u, v, w)"),
                    );
                    return None;
                };
                let t = match anchor {
                    "start" => 0.0,
                    "end" => 1.0,
                    _ => numbers[0],
                };
                axis_point(axis, t)
            }
        };
        Some(Value::Point(point))
    }

    fn call(
        &mut self,
        name: &'a Spanned<String>,
        args: &'a [Arg],
        expr: &'a Spanned<Expr>,
        def: usize,
    ) -> Option<Shape> {
        let part = def.min(PartId::MAX as usize) as PartId;
        let mut args = Args::new(name, args);
        match name.node.as_str() {
            "sphere" => {
                const EXAMPLE: &str = "sphere(at: (0, 1, 0), r: 0.5)";
                let center = self.center(&mut args, def);
                let radius = match self.required(&mut args, "r", "the radius", EXAMPLE, def) {
                    Some(value) => self.positive_number(value, "the radius `r`", def),
                    None => None,
                };
                self.no_positional(&args, EXAMPLE, def);
                self.finish(&args, &["at", "r"], def);
                let (center, radius) = (center?, radius?);
                Some(Shape {
                    node: Node::sphere(center, radius, part),
                    frame: Frame::of_box(center, Vec3::splat(radius)),
                })
            }
            "ellipsoid" => {
                const EXAMPLE: &str = "ellipsoid(at: (0, 1, 0), size[0.4, 0.5, 0.45])";
                let center = self.center(&mut args, def);
                let size = match self.required(&mut args, "size", "the three radii", EXAMPLE, def) {
                    Some(value) => self.size(value, def),
                    None => None,
                };
                self.no_positional(&args, EXAMPLE, def);
                self.finish(&args, &["at", "size"], def);
                let (center, size) = (center?, size?);
                Some(Shape {
                    node: Node::ellipsoid(center, size, part),
                    frame: Frame::of_box(center, size),
                })
            }
            "capsule" => {
                const EXAMPLE: &str = "capsule(from: (0, 0, 0), to: (0, 1, 0), radius[0.3, 0.2])";
                let from = match self.required(&mut args, "from", "the first end", EXAMPLE, def) {
                    Some(value) => self.point(value, def),
                    None => None,
                };
                let to = match self.required(&mut args, "to", "the second end", EXAMPLE, def) {
                    Some(value) => self.point(value, def),
                    None => None,
                };
                let radii = self.radii(&mut args, EXAMPLE, def);
                self.no_positional(&args, EXAMPLE, def);
                self.finish(&args, &["from", "to", "radius", "r"], def);
                let (from, to, radii) = (from?, to?, radii?);
                if radii.len() > 2 {
                    self.error(
                        def,
                        &name.span,
                        Diagnostic::error(format!(
                            "`capsule` takes one or two radii, got {}",
                            radii.len()
                        ))
                        .help("for a profile with more radii, use `sweep(from: ..., dir: ..., len: ..., radius[...])`"),
                    );
                    return None;
                }
                let (ra, rb) = (radii[0], radii[radii.len() - 1]);
                let node = Node::capsule(from, to, ra, rb, part);
                let frame = Frame::of_chain(&node, vec![(from, ra), (to, rb)]);
                Some(Shape { node, frame })
            }
            "sweep" => self.sweep(&mut args, part, def),
            "blend" => {
                let k = self.fillet(&mut args, def);
                self.finish(&args, &["k"], def);
                let shapes = self.shapes(&args, expr, "blend(torso, neck, k: 0.15)", def);
                let k = k?;
                let mut shapes = shapes?.into_iter();
                let first = shapes.next()?;
                Some(shapes.fold(first, |a, b| {
                    let k = k.unwrap_or_else(|| default_k(&a, &b));
                    let node = Node::blend(a.node, b.node, k);
                    let frame = a.frame.union(&b.frame, node.bounds());
                    Shape { node, frame }
                }))
            }
            "carve" => {
                let k = self.fillet(&mut args, def);
                self.finish(&args, &["k"], def);
                let shapes = self.shapes(&args, expr, "carve(head, eye, k: 0.03)", def);
                let k = k?;
                let mut shapes = shapes?.into_iter();
                let first = shapes.next()?;
                Some(shapes.fold(first, |a, b| {
                    let k = k.unwrap_or_else(|| default_k(&a, &b) * 0.5);
                    Shape {
                        node: Node::carve(a.node, b.node, k),
                        frame: a.frame,
                    }
                }))
            }
            "flat_base" => {
                const EXAMPLE: &str = "flat_base(figure, y: 0.05)";
                let named = args.take("y");
                self.finish(&args, &["y"], def);
                if args.positional.is_empty() || args.positional.len() > 2 {
                    self.error(
                        def,
                        &expr.span,
                        Diagnostic::error(
                            "`flat_base` takes one shape and, optionally, the height of the cut",
                        )
                        .help(format!("example: {EXAMPLE}")),
                    );
                    return None;
                }
                let shape = self.shape(args.positional[0], def);
                let y = match named.or(args.positional.get(1).copied()) {
                    Some(value) => self.number(value, def).map(Some),
                    None => Some(None),
                };
                let (shape, y) = (shape?, y?);
                let bounds = shape.frame.bounds;
                // Without `y`, cut a thin slice off the bottom: enough to
                // leave a flat face to sit on the print bed.
                let y = y.unwrap_or(bounds.min.y + 0.04 * bounds.size().y);
                if y >= bounds.max.y {
                    self.error(
                        def,
                        &expr.span,
                        Diagnostic::error(format!(
                            "the cut at y = {y} is above the whole shape, nothing would be left"
                        ))
                        .help(format!(
                            "the shape goes from y = {:.3} to y = {:.3}",
                            bounds.min.y, bounds.max.y
                        )),
                    );
                    return None;
                }
                let node = Node::flat_base(shape.node, y);
                let mut frame = shape.frame;
                frame.bounds = node.bounds();
                for extreme in &mut frame.extremes {
                    extreme.y = extreme.y.max(y);
                }
                Some(Shape { node, frame })
            }
            "hollow" => {
                const EXAMPLE: &str = "hollow(figure, wall: 0.08)";
                let named = args.take("wall");
                self.finish(&args, &["wall"], def);
                if args.positional.is_empty() || args.positional.len() > 2 {
                    self.error(
                        def,
                        &expr.span,
                        Diagnostic::error("`hollow` takes one shape and the thickness of its wall")
                            .help(format!("example: {EXAMPLE}")),
                    );
                    return None;
                }
                let shape = self.shape(args.positional[0], def);
                let Some(value) = named.or(args.positional.get(1).copied()) else {
                    self.error(
                        def,
                        &name.span,
                        Diagnostic::error("`hollow` needs `wall` (the thickness of the shell)")
                            .help(format!("example: {EXAMPLE}")),
                    );
                    return None;
                };
                let wall = self.positive_number(value, "the wall", def);
                let (shape, wall) = (shape?, wall?);
                let thinnest = (shape.frame.bounds.size() * 0.5).min_element();
                if wall >= thinnest {
                    self.error(
                        def,
                        &value.span,
                        Diagnostic::error(format!(
                            "a wall of {wall} leaves nothing hollow: the shape is only {:.3} thick",
                            thinnest * 2.0
                        ))
                        .help(format!(
                            "use a wall well under half of that, such as {:.3}",
                            thinnest * 0.25
                        )),
                    );
                    return None;
                }
                Some(Shape {
                    node: Node::hollow(shape.node, wall),
                    frame: shape.frame,
                })
            }
            "mirror_x" => {
                let k = match args.take("k") {
                    Some(value) => match self.number(value, def) {
                        Some(k) => self.not_negative(k, value, def),
                        None => None,
                    },
                    None => Some(0.0),
                };
                self.finish(&args, &["k"], def);
                if args.positional.len() != 1 {
                    self.error(
                        def,
                        &expr.span,
                        Diagnostic::error(format!(
                            "`mirror_x` takes one shape, got {}",
                            args.positional.len()
                        ))
                        .help("example: mirror_x(eye_l); the result is the shape plus its copy on the other side of X"),
                    );
                    return None;
                }
                let shape = self.shape(args.positional[0], def);
                let (shape, k) = (shape?, k?);
                let node = Node::blend(shape.node.clone(), shape.node.mirrored_x(), k);
                let frame = shape.frame.union(&shape.frame.mirrored_x(), node.bounds());
                Some(Shape { node, frame })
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
                None
            }
        }
    }

    fn sweep(&mut self, args: &mut Args<'a>, part: PartId, def: usize) -> Option<Shape> {
        const EXAMPLE: &str =
            "sweep(spline[(0, 0, 0), (0, 1, 0.1), (0, 2, 0)], radius[0.6, 0.7, 0.45]) or sweep(from: torso.top, dir: up, len: 0.4, radius[0.25, 0.2])";
        let function = args.function;
        let spline = args.take("spline");
        let (from, dir, len) = (args.take("from"), args.take("dir"), args.take("len"));
        let radii = self.radii(args, EXAMPLE, def);
        self.no_positional(args, EXAMPLE, def);
        self.finish(args, &["spline", "from", "dir", "len", "radius", "r"], def);

        let points = match (spline, from, dir, len) {
            (Some(spline), None, None, None) => {
                let Expr::List(items) = &spline.node else {
                    self.error(
                        def,
                        &spline.span,
                        Diagnostic::error("`spline` is a list of points")
                            .help(format!("example: {EXAMPLE}")),
                    );
                    return None;
                };
                let points: Vec<Option<Vec3>> =
                    items.iter().map(|item| self.point(item, def)).collect();
                let points = points.into_iter().collect::<Option<Vec<Vec3>>>()?;
                if points.len() < 2 {
                    self.error(
                        def,
                        &spline.span,
                        Diagnostic::error(format!(
                            "`spline` needs at least two points, got {}",
                            points.len()
                        )),
                    );
                    return None;
                }
                if let Some(i) = points
                    .windows(2)
                    .position(|w| (w[1] - w[0]).length() < 1e-5)
                {
                    self.error(
                        def,
                        &items[i + 1].span,
                        Diagnostic::error("two points in a row of the spline are the same")
                            .help("remove one of them"),
                    );
                    return None;
                }
                points
            }
            (None, Some(from), Some(dir), Some(len)) => {
                let (start, direction, length) = (
                    self.point(from, def),
                    self.point(dir, def),
                    self.number(len, def),
                );
                let (start, direction, length) = (start?, direction?, length?);
                if direction.length() < 1e-6 || length <= 0.0 {
                    self.error(
                        def,
                        &dir.span,
                        Diagnostic::error(
                            "`dir` cannot be zero and `len` must be greater than zero",
                        )
                        .help("example: dir: up, len: 0.4"),
                    );
                    return None;
                }
                vec![start, start + direction.normalize() * length]
            }
            _ => {
                self.error(
                    def,
                    &function.span,
                    Diagnostic::error(
                        "`sweep` needs either `spline[...]` or `from`, `dir` and `len`",
                    )
                    .help(format!("example: {EXAMPLE}")),
                );
                return None;
            }
        };
        let chain = spline::sample(&points, &radii?);
        let node = Node::sweep(chain.clone(), part);
        let frame = Frame::of_chain(&node, chain);
        Some(Shape { node, frame })
    }

    /// The positional arguments of an operation, which must be two or more shapes.
    fn shapes(
        &mut self,
        args: &Args<'a>,
        expr: &Spanned<Expr>,
        example: &str,
        def: usize,
    ) -> Option<Vec<Shape>> {
        if args.positional.len() < 2 {
            let function = &args.function.node;
            let message = if function == "blend" {
                format!(
                    "`blend` joins at least two shapes, got {}",
                    args.positional.len()
                )
            } else {
                format!(
                    "`{function}` takes a shape and what to remove from it, got {} shape",
                    args.positional.len()
                )
            };
            self.error(
                def,
                &expr.span,
                Diagnostic::error(message).help(format!("example: {example}")),
            );
            return None;
        }
        let shapes: Vec<Option<Shape>> = args
            .positional
            .iter()
            .map(|value| self.shape(value, def))
            .collect();
        shapes.into_iter().collect()
    }

    /// Evaluates an expression that must be a shape.
    fn shape(&mut self, expr: &'a Spanned<Expr>, def: usize) -> Option<Shape> {
        match self.eval(expr, def)? {
            Value::Shape(shape) => Some(*shape),
            other => {
                self.error(
                    def,
                    &expr.span,
                    Diagnostic::error(format!("expected a shape here, found {}", other.kind()))
                        .help("use a shape such as `sphere(r: 0.5)` or the name of a part"),
                );
                None
            }
        }
    }

    fn number(&mut self, expr: &'a Spanned<Expr>, def: usize) -> Option<f32> {
        match self.eval(expr, def)? {
            Value::Number(n) if n.is_finite() => Some(n),
            other => {
                self.error(
                    def,
                    &expr.span,
                    Diagnostic::error(format!("expected a number here, found {}", other.kind())),
                );
                None
            }
        }
    }

    fn point(&mut self, expr: &'a Spanned<Expr>, def: usize) -> Option<Vec3> {
        match self.eval(expr, def)? {
            Value::Point(p) if p.is_finite() => Some(p),
            other => {
                self.error(
                    def,
                    &expr.span,
                    Diagnostic::error(format!("expected a point here, found {}", other.kind()))
                        .help("write a point as (x, y, z) or anchor it to a part: `torso.top`, `head.local(0.3, 0.2, 1)`"),
                );
                None
            }
        }
    }

    /// The optional `at:` argument; the origin when absent.
    fn center(&mut self, args: &mut Args<'a>, def: usize) -> Option<Vec3> {
        match args.take("at") {
            Some(value) => self.point(value, def),
            None => Some(Vec3::ZERO),
        }
    }

    /// The optional `k:` argument of a blend; `Some(None)` when absent.
    fn fillet(&mut self, args: &mut Args<'a>, def: usize) -> Option<Option<f32>> {
        match args.take("k") {
            Some(value) => {
                let k = self.number(value, def)?;
                self.not_negative(k, value, def).map(Some)
            }
            None => Some(None),
        }
    }

    fn not_negative(&mut self, k: f32, value: &Spanned<Expr>, def: usize) -> Option<f32> {
        if k >= 0.0 {
            return Some(k);
        }
        self.error(
            def,
            &value.span,
            Diagnostic::error(format!("`k` cannot be negative ({k})"))
                .help("`k` is the fillet radius; use `k: 0` for a hard junction"),
        );
        None
    }

    fn required(
        &mut self,
        args: &mut Args<'a>,
        name: &str,
        meaning: &str,
        example: &str,
        def: usize,
    ) -> Option<&'a Spanned<Expr>> {
        let value = args.take(name);
        if value.is_none() {
            let function = args.function;
            self.error(
                def,
                &function.span,
                Diagnostic::error(format!("`{}` needs `{name}` ({meaning})", function.node))
                    .help(format!("example: {example}")),
            );
        }
        value
    }

    fn positive_number(&mut self, expr: &'a Spanned<Expr>, what: &str, def: usize) -> Option<f32> {
        let value = self.number(expr, def)?;
        if value > 0.0 {
            return Some(value);
        }
        self.error(
            def,
            &expr.span,
            Diagnostic::error(format!("{what} must be greater than zero ({value})")),
        );
        None
    }

    /// `radius[a, b, ...]`, `radius: a` or `r: a`: one or more positive radii.
    fn radii(&mut self, args: &mut Args<'a>, example: &str, def: usize) -> Option<Vec<f32>> {
        let function = args.function;
        let value = match (args.take("radius"), args.take("r")) {
            (Some(value), None) | (None, Some(value)) => value,
            (Some(_), Some(extra)) => {
                self.error(
                    def,
                    &extra.span,
                    Diagnostic::error("give either `radius` or `r`, not both"),
                );
                return None;
            }
            (None, None) => {
                self.error(
                    def,
                    &function.span,
                    Diagnostic::error(format!("`{}` needs `radius`", function.node))
                        .help(format!("example: {example}")),
                );
                return None;
            }
        };
        let items: Vec<&'a Spanned<Expr>> = match &value.node {
            Expr::List(items) => items.iter().collect(),
            _ => vec![value],
        };
        if items.is_empty() {
            self.error(
                def,
                &value.span,
                Diagnostic::error("`radius` needs at least one value"),
            );
            return None;
        }
        let radii: Vec<Option<f32>> = items
            .into_iter()
            .map(|item| self.positive_number(item, "a radius", def))
            .collect();
        radii.into_iter().collect()
    }

    /// `size[rx, ry, rz]`, or one number for the three radii.
    fn size(&mut self, expr: &'a Spanned<Expr>, def: usize) -> Option<Vec3> {
        let size = match &expr.node {
            Expr::List(items) if items.len() == 3 => {
                let values: Vec<Option<f32>> =
                    items.iter().map(|item| self.number(item, def)).collect();
                Vec3::new(values[0]?, values[1]?, values[2]?)
            }
            Expr::List(items) => {
                self.error(
                    def,
                    &expr.span,
                    Diagnostic::error(format!(
                        "`size` has three radii, found {} values",
                        items.len()
                    ))
                    .help("write it as size[rx, ry, rz]: half the width, the height and the depth"),
                );
                return None;
            }
            _ => match self.eval(expr, def)? {
                Value::Number(n) => Vec3::splat(n),
                Value::Point(p) => p,
                Value::Shape(_) => {
                    self.error(
                        def,
                        &expr.span,
                        Diagnostic::error("`size` has three radii, found a shape"),
                    );
                    return None;
                }
            },
        };
        if size.min_element() > 0.0 && size.is_finite() {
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
fn default_k(a: &Shape, b: &Shape) -> f32 {
    let thin = |s: &Shape| (s.frame.bounds.size() * 0.5).min_element();
    0.25 * thin(a).min(thin(b))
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
        // Two typos in a short name is another name.
        .filter(|(d, c)| *d <= if name.len() <= 4 { 1 } else { 2 } && *d < c.len().max(name.len()))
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
