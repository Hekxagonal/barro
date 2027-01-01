//! Turns the definitions of a scene into an SDF graph.
//!
//! This is where the meaning of the language lives: which functions exist,
//! what their arguments are, how parts anchor to each other, and the errors
//! that teach how to fix a script.

use std::collections::HashMap;
use std::sync::Arc;

use barro_sdf::{
    bond, fillet_fade, Aabb, Brush, Node, PartId, Pattern, Program, Soft, Spot, Vec3, Vec3A, Warp,
    GRAB_MOST, MAX_DEPTH, MAX_SMOOTHS, MAX_WARPS, REFERENCE,
};

use crate::ast::{Arg, BinOp, Definition, Expr, Span, Spanned};
use crate::diag::Diagnostic;
use crate::mesh::{MeshInfo, Meshes, Only, Placing, DEFAULT_DETAIL, DETAIL, MOST_MESHES};
use crate::spline;

/// A scene, resolved.
#[derive(Clone, Debug)]
pub struct Model {
    /// Name of every definition; a [`PartId`] indexes this list.
    pub parts: Vec<String>,
    /// The shape of each definition; `None` for numbers and points.
    pub nodes: Vec<Option<Node>>,
    /// The shapes no other definition uses. With exactly one, it is the model.
    /// A reference is never one of them.
    pub roots: Vec<String>,
    /// Hard union of the roots; `None` when the scene has no shape.
    pub root: Option<Node>,
    /// The parts that are a mesh made elsewhere: something to build on and
    /// to measure against, not a piece of the model.
    pub references: Vec<String>,
    /// Hard union of the references; `None` when the scene has none.
    pub reference: Option<Node>,
    /// The meshes the scene read.
    pub meshes: Vec<MeshInfo>,
    /// Millimetres for each unit, when a mesh of the scene says its real
    /// size: the size of the model then follows from it.
    pub mm_per_unit: Option<f32>,
    pub warnings: Vec<Diagnostic>,
}

/// How a mesh was asked for.
struct Asked {
    /// What two readings of one mesh in one place have in common: the file,
    /// its `height`, `up`, `turn` and `at`.
    same: (String, Option<f32>, Option<Vec3>, f32, Option<Vec3>),
    /// The shape it was read around, when only a piece was: its `only`.
    zone: Option<Node>,
}

const SHAPES: &[&str] = &[
    "sphere",
    "ellipsoid",
    "box",
    "capsule",
    "sweep",
    "lock",
    "mesh",
];

/// The edges of a `box` that gives no `round`, as a share of its thinnest
/// half-size: soft, as everything else here is.
const SOFT_EDGE: f32 = 0.2;
/// The name of every operation of the language.
pub const OPERATIONS: &[&str] = &[
    "blend",
    "carve",
    "flat_base",
    "hollow",
    "offset",
    "keep",
    "mirror_x",
    "twist",
    "bend",
    "taper",
    "grab",
    "inflate",
    "flatten",
    "pinch",
    "crease",
    "layer",
    "smooth",
    "noise",
];
const ANCHORS: &[&str] = &[
    "top", "bottom", "left", "right", "front", "back", "center", "start", "end", "axis", "local",
    "surface",
];
const ANCHOR_HELP: &str =
    "top, bottom, left, right, front, back, center, start, end, axis(t), local(u, v, w), surface(u, v, w)";

/// Unit vectors with a name. X is right, Y is up, Z is the front.
const DIRECTIONS: [(&str, Vec3); 6] = [
    ("left", Vec3::NEG_X),
    ("right", Vec3::X),
    ("down", Vec3::NEG_Y),
    ("up", Vec3::Y),
    ("back", Vec3::NEG_Z),
    ("front", Vec3::Z),
];
/// Turns the curve of a junction into the parts.
const INWARD: &str = "inward";
/// Applies a brush on the two sides of the model.
const BOTH: &str = "both_sides";
/// The word that makes a coiled `sweep` a wave in one plane.
const FLAT: &str = "flat";
/// What a `lock` takes and a `sweep` does not.
const LOCK: &[&str] = &["strands", "width", "twist"];
/// What places the copies of a `sweep` or a `lock`, `copies` first.
const FAN: [&str; 7] = [
    "copies", "around", "axis", "spread", "vary", "seed", "along",
];
/// Most copies of one line.
const MOST_COPIES: usize = 64;
/// Most triangles of one part: the faces of every copy of a band.
const MOST_TRIANGLES: usize = 24_000;
/// Most tubes of one part: the strands of every copy of a lock.
const MOST_CHAINS: usize = 384;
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

    fn of_bounds(bounds: Aabb) -> Frame {
        Frame::of_box(bounds.center(), bounds.size() * 0.5)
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
/// found, not only the first. A scene with a `mesh(...)` needs
/// [`build_with`]: nothing here reads a file.
pub fn build(definitions: &[Definition]) -> Result<Model, Vec<Diagnostic>> {
    build_with(definitions, None)
}

/// Like [`build`], with `meshes` to read the files of `mesh(...)`.
pub fn build_with(
    definitions: &[Definition],
    meshes: Option<&dyn Meshes>,
) -> Result<Model, Vec<Diagnostic>> {
    let mut builder = Builder {
        meshes,
        loaded: Vec::new(),
        asked: Vec::new(),
        definitions,
        index: definitions
            .iter()
            .enumerate()
            .map(|(i, d)| (d.name.node.as_str(), i))
            .collect(),
        state: vec![State::New; definitions.len()],
        used: vec![false; definitions.len()],
        errors: Vec::new(),
        warnings: Vec::new(),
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
        for (word, of) in [(INWARD, "`blend`"), (BOTH, "the brushes")] {
            if name.node == word {
                builder.error(
                    i,
                    &name.span,
                    Diagnostic::error(format!("`{word}` is a word of {of} and cannot name a part"))
                        .help(format!("pick another name, such as `{word}_part`")),
                );
                builder.state[i] = State::Failed;
            }
        }
        builder.definition(i);
    }
    if !builder.errors.is_empty() {
        return Err(builder.errors);
    }

    let mut roots = Vec::new();
    let mut root: Option<Node> = None;
    let mut references = Vec::new();
    let mut reference: Option<Node> = None;
    let mut nodes = Vec::with_capacity(definitions.len());
    for (i, definition) in definitions.iter().enumerate() {
        let State::Done(Value::Shape(shape)) = &builder.state[i] else {
            nodes.push(None);
            continue;
        };
        nodes.push(Some(shape.node.clone()));
        // A mesh alone is never the model: see below.
        if !matches!(shape.node, Node::Grid { .. }) && !builder.used[i] {
            roots.push(definition.name.node.clone());
            root = Some(match root {
                Some(r) => Node::blend(r, shape.node.clone(), 0.0),
                None => shape.node.clone(),
            });
        }
    }
    // A mesh the model is made of (sculpted, joined, cut) is clay like any
    // part. One that is only built on, measured against or left alone is a
    // reference: shown in grey beside the model and not a piece of it.
    let clay = root.as_ref().map(Node::made_of).unwrap_or_default();
    for (definition, node) in definitions.iter().zip(&nodes) {
        let Some(Node::Grid { field, at, .. }) = node else {
            continue;
        };
        if clay.iter().any(|(f, a)| Arc::ptr_eq(f, field) && a == at) {
            continue;
        }
        let mut shown = Node::grid(field.clone(), *at, REFERENCE);
        // A piece of this mesh read apart, in finer cells, stands for it
        // there: the whole gives way in and just around the shape the piece
        // was read around, or its coarse surface would hide the fine one
        // and be measured in its place.
        let name = &definition.name.node;
        let own = builder.loaded.iter().position(|m| m.part == *name);
        if let Some(whole) = own.map(|i| &builder.asked[i]).filter(|a| a.zone.is_none()) {
            for piece in &builder.asked {
                if let (Some(zone), true) = (&piece.zone, piece.same == whole.same) {
                    // A little past the shape, where the grid of the piece
                    // still has room: what is cut by the shape ends on it,
                    // and is measured against the piece there too.
                    let room = 0.1 * zone.bounds().size().max_element();
                    let wider = Node::offset(zone.clone(), room, None);
                    shown = Node::carve(shown, wider, 0.0);
                }
            }
        }
        references.push(definition.name.node.clone());
        reference = Some(match reference {
            Some(r) => Node::blend(r, shown, 0.0),
            None => shown,
        });
    }
    let mut warnings = std::mem::take(&mut builder.warnings);
    // A mesh that was worked on and is only built on after that is in
    // nothing that is shown: what is drawn is the mesh as it was read.
    let unseen: Vec<usize> = (0..definitions.len())
        .filter(|&i| match &nodes[i] {
            Some(node) if builder.used[i] && !matches!(node, Node::Grid { .. }) => node
                .made_of()
                .iter()
                .any(|(field, at)| !clay.iter().any(|(f, a)| Arc::ptr_eq(f, field) && a == at)),
            _ => false,
        })
        .collect();
    for &i in &unseen {
        let name = &definitions[i].name;
        // Only the last of a chain of them is named.
        if unseen
            .iter()
            .any(|&other| other != i && definitions[other].uses(&name.node))
        {
            continue;
        }
        let join = match roots.first() {
            Some(root) => format!("`blend({}, {root}, k: 0)`", name.node),
            None => format!("`blend({}, piece, k: 0)`", name.node),
        };
        warnings.push(
            Diagnostic::warning(format!(
                "`{}` is a mesh that was worked on, and the model is only built on it: it is not in the model, and the mesh is shown as it was read",
                name.node
            ))
            .help(format!(
                "to see and export it with the piece, join them at the end: {join}"
            ))
            .part(name.node.clone())
            .at(&definitions[i].source, name.span.clone()),
        );
    }
    drop(clay);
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
        references,
        reference,
        mm_per_unit: builder.loaded.iter().find_map(|m| m.mm_per_unit),
        meshes: std::mem::take(&mut builder.loaded),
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
    /// Reads the files of `mesh(...)`, where files can be read.
    meshes: Option<&'a dyn Meshes>,
    /// The meshes read so far.
    loaded: Vec<MeshInfo>,
    /// How each of them was asked for, in the same order.
    asked: Vec<Asked>,
    definitions: &'a [Definition],
    index: HashMap<&'a str, usize>,
    state: Vec<State>,
    used: Vec<bool>,
    errors: Vec<Diagnostic>,
    warnings: Vec<Diagnostic>,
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

    /// Whether the word `inward` is among the arguments; takes it out.
    fn take_inward(&mut self) -> bool {
        self.take_word(INWARD)
    }

    /// Whether a word is among the arguments; takes it out.
    fn take_word(&mut self, word: &str) -> bool {
        let before = self.positional.len();
        self.positional
            .retain(|value| !matches!(&value.node, Expr::Ref(name) if name == word));
        self.positional.len() < before
    }

    /// The argument, only when it is a list.
    fn take_list(&mut self, name: &str) -> Option<&'a Spanned<Expr>> {
        let is_list = self.named.iter().any(|(n, value, taken)| {
            !taken && n.node == name && matches!(value.node, Expr::List(_))
        });
        if is_list {
            self.take(name)
        } else {
            None
        }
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

    fn warn(&mut self, def: usize, span: &Span, diagnostic: Diagnostic) {
        let definition = &self.definitions[def];
        self.warnings.push(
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
            } else if shape.node.warps() > MAX_WARPS {
                self.error(
                    i,
                    &expr.span,
                    Diagnostic::error(format!(
                        "more than {MAX_WARPS} deformations (twist, bend, taper, grab, mirror) inside each other"
                    ))
                    .help("deform the finished shape once instead of each piece on the way"),
                );
                value = None;
            } else if shape.node.smooths() > MAX_SMOOTHS {
                self.error(
                    i,
                    &expr.span,
                    Diagnostic::error(format!(
                        "more than {MAX_SMOOTHS} `smooth` one over another (`both_sides` counts as two)"
                    ))
                    .help("smooth fewer places, or one wider place with `from` and `to`"),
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
            Expr::Text(_) => {
                self.error(
                    def,
                    &expr.span,
                    Diagnostic::error("a text between quotes only names the file of a `mesh`")
                        .help("example: body = mesh(\"body.stl\", height: 1.7)"),
                );
                None
            }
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
            if name == INWARD {
                self.error(
                    def,
                    &expr.span,
                    Diagnostic::error("`inward` only goes in a `blend`")
                        .help("example: blend(head, body, k: 0.2, inward)"),
                );
                return None;
            }
            if name == BOTH {
                self.error(
                    def,
                    &expr.span,
                    Diagnostic::error("`both_sides` only goes in a brush")
                        .help("example: inflate(head, at: head.surface(0.5, -0.2, 1), r: 0.2, by: 0.05, both_sides)"),
                );
                return None;
            }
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
        if anchor == "surface" && !(3..=4).contains(&given) {
            self.error(
                def,
                &name.span,
                Diagnostic::error(format!("`surface` takes 3 or 4 numbers, got {given}")).help(
                    "part.surface(0.4, 0.2, 1) is the place of the surface closest to part.local(0.4, 0.2, 1); a fourth number moves it that far out of the surface, or into it when negative",
                ),
            );
            return None;
        }
        if anchor != "surface" && given != wanted {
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
            "surface" => {
                let from = frame.bounds.center()
                    + frame.bounds.size() * 0.5 * Vec3::new(numbers[0], numbers[1], numbers[2]);
                let out = numbers.get(3).copied().unwrap_or(0.0);
                match on_surface(&shape.node, from, out) {
                    Some(point) => point,
                    None => {
                        self.error(
                            def,
                            &name.span,
                            Diagnostic::error("no place of the surface was found from there")
                                .help("pick a point closer to the part: each of the three numbers goes from -1 to 1"),
                        );
                        return None;
                    }
                }
            }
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
            "box" => {
                const EXAMPLE: &str = "box(at: (0, 1, 0), size[0.4, 0.5, 0.45], round: 0.05)";
                let center = self.center(&mut args, def);
                let size =
                    match self.required(&mut args, "size", "its three half-sizes", EXAMPLE, def) {
                        Some(value) => self.size(value, def),
                        None => None,
                    };
                let round = args.take("round");
                self.no_positional(&args, EXAMPLE, def);
                self.finish(&args, &["at", "size", "round"], def);
                let (center, size) = (center?, size?);
                let thinnest = size.min_element();
                let round = match round {
                    Some(value) => {
                        let given = self.number(value, def)?;
                        if !(0.0..=thinnest * 1.0001).contains(&given) {
                            self.error(
                                def,
                                &value.span,
                                Diagnostic::error(format!(
                                    "`round` is the radius of the edges, from 0 to the smallest of `size`, which is {thinnest}, got {given}"
                                ))
                                .help(format!(
                                    "`round: 0` is a sharp box and `round: {thinnest}` rounds its thinnest side all the way; left out, it is {SOFT_EDGE} of that"
                                )),
                            );
                            return None;
                        }
                        given
                    }
                    None => SOFT_EDGE * thinnest,
                };
                Some(Shape {
                    node: Node::rounded_box(center, size, round, part),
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
            "sweep" | "lock" => self.sweep(&mut args, part, def),
            "mesh" => self.mesh(&mut args, expr, def),
            "blend" => {
                let inward = args.take_inward();
                if let Some(points) = args.take_list("k") {
                    return self.blend_points(&mut args, expr, points, inward, def);
                }
                let k_span = args.named.iter().find(|n| n.0.node == "k");
                let k_span = k_span.map_or(&expr.span, |n| &n.1.span);
                let k = self.fillet(&mut args, def);
                let spot = self.spot(&mut args, def);
                self.finish(&args, &["k", "at", "r"], def);
                let shapes = self.shapes(&args, expr, "blend(torso, neck, k: 0.15)", def);
                let (k, spot) = (k?, spot?);
                if let (Some(k), Some((_, r))) = (k, spot) {
                    if k > r {
                        self.error(
                            def,
                            &expr.span,
                            Diagnostic::error(format!(
                                "the fillet `k: {k}` does not fit in a spot of `r: {r}`"
                            ))
                            .help(format!("use `r: {:.3}` or more, or a smaller `k`", 2.0 * k)),
                        );
                        return None;
                    }
                }
                let mut shapes = shapes?.into_iter();
                let first = shapes.next()?;
                let mut reached = false;
                let mut thin = f32::MAX;
                let mut apart = None;
                let joined = shapes.fold(first, |a, b| {
                    thin = thin.min(thinnest(&a, &b));
                    let size = k.unwrap_or_else(|| default_k(&a, &b));
                    let k = if inward { -size } else { size };
                    let node = match spot {
                        None => {
                            if inward {
                                let fields = [Program::compile(&a.node), Program::compile(&b.node)];
                                note_apart(&mut apart, &fields, k, &Soft::Everywhere);
                            }
                            Node::blend(a.node, b.node, k)
                        }
                        Some((at, r)) => {
                            let fields = [Program::compile(&a.node), Program::compile(&b.node)];
                            reached |= fields.iter().all(|f| f.eval(at.into()).abs() < r);
                            let mirrored = fields.iter().all(|f| same_on_both_sides(f, at, r));
                            let spot = Spot { at, r, mirrored };
                            let k = k.clamp(-r, r);
                            if inward {
                                note_apart(&mut apart, &fields, k, &Soft::At(spot));
                            }
                            Node::blend_at(a.node, b.node, k, spot)
                        }
                    };
                    let frame = a.frame.union(&b.frame, node.bounds());
                    Shape { node, frame }
                });
                match apart {
                    Some(deep) => self.warn_of_apart(deep, k_span, def),
                    None => self.warn_of_wide_fillet(k.unwrap_or(0.0), inward, thin, k_span, def),
                }
                if spot.is_some() && !reached {
                    self.warn(
                        def,
                        &expr.span,
                        Diagnostic::warning(
                            "the parts do not meet within `r` of `at`, so the whole junction is hard",
                        )
                        .help("put `at` where they meet, such as `arm.start`, or use a bigger `r`"),
                    );
                }
                Some(joined)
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
            "offset" => {
                const EXAMPLE: &str = "offset(body, by: 0.03)";
                let named = args.take("by");
                self.finish(&args, &["by"], def);
                if args.positional.is_empty() || args.positional.len() > 2 {
                    self.error(
                        def,
                        &expr.span,
                        Diagnostic::error(
                            "`offset` takes one shape and how far its surface moves out",
                        )
                        .help(format!("example: {EXAMPLE}; a negative number moves it in")),
                    );
                    return None;
                }
                let shape = self.shape(args.positional[0], def);
                let Some(value) = named.or(args.positional.get(1).copied()) else {
                    self.error(
                        def,
                        &name.span,
                        Diagnostic::error("`offset` needs `by` (how far the surface moves out)")
                            .help(format!("example: {EXAMPLE}")),
                    );
                    return None;
                };
                let by = self.number(value, def);
                let (shape, by) = (shape?, by?);
                let thinnest = (shape.frame.bounds.size() * 0.5).min_element();
                if -by >= thinnest {
                    self.error(
                        def,
                        &value.span,
                        Diagnostic::error(format!(
                            "moved in by {:.3}, nothing is left: the shape is only {:.3} thick",
                            -by,
                            thinnest * 2.0
                        ))
                        .help(format!(
                            "use well under half of that, such as {:.3}",
                            -thinnest * 0.25
                        )),
                    );
                    return None;
                }
                // A mesh knows its distance only as far as its grid goes.
                let fields = Program::compile(&shape.node);
                let reach = fields
                    .fields()
                    .iter()
                    .map(|field| 0.8 * field.reach())
                    .fold(f32::INFINITY, f32::min);
                if by.abs() > reach {
                    self.error(
                        def,
                        &value.span,
                        Diagnostic::error(format!(
                            "a mesh that was read can be moved by {reach:.3} at most, got {by}"
                        ))
                        .help("its distance is only kept near its surface: for more, build a shape around it and `keep` what is wanted"),
                    );
                    return None;
                }
                // What comes from a mesh is no longer the mesh: it is this part.
                let paint = fields.has_field().then_some(part);
                let node = Node::offset(shape.node, by, paint);
                let mut frame = shape.frame;
                frame.bounds = node.bounds();
                for (extreme, (_, d)) in frame.extremes.iter_mut().zip(DIRECTIONS) {
                    *extreme += d * by;
                }
                Some(Shape { node, frame })
            }
            "keep" => {
                const EXAMPLE: &str = "keep(shell, inside: chest)";
                let inside = args.take("inside");
                self.finish(&args, &["inside"], def);
                let (Some(inside), [one]) = (inside, args.positional.as_slice()) else {
                    self.error(
                        def,
                        &expr.span,
                        Diagnostic::error(
                            "`keep` takes one shape and `inside`, the shape it is kept in",
                        )
                        .help(format!(
                            "example: {EXAMPLE}; what is outside `inside` is cut away"
                        )),
                    );
                    return None;
                };
                let (shape, zone) = (self.shape(one, def), self.shape(inside, def));
                let (shape, zone) = (shape?, zone?);
                let (a, b) = (shape.frame.bounds, zone.frame.bounds);
                if a.min.cmpgt(b.max).any() || b.min.cmpgt(a.max).any() {
                    self.error(
                        def,
                        &inside.span,
                        Diagnostic::error("the two shapes are apart, so nothing would be kept")
                            .help("put `inside` where the part to keep is"),
                    );
                    return None;
                }
                let node = Node::keep(shape.node, zone.node);
                let bounds = node.bounds();
                let mut frame = shape.frame;
                frame.bounds = bounds;
                for extreme in &mut frame.extremes {
                    *extreme = extreme.clamp(bounds.min, bounds.max);
                }
                Some(Shape { node, frame })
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
                let removes = match &shape.node {
                    Node::Brush { brush, amount, .. } => match brush {
                        Brush::Crease | Brush::Flatten => true,
                        Brush::Inflate | Brush::Layer => *amount < 0.0,
                        Brush::Pinch => false,
                    },
                    _ => false,
                };
                // A shape all on one side does not meet its copy, so nothing is filled.
                let bounds = shape.node.bounds();
                if removes && bounds.min.x < 0.0 && bounds.max.x > 0.0 {
                    self.warn(
                        def,
                        &expr.span,
                        Diagnostic::warning(
                            "`mirror_x` joins the shape with its copy, and the copy fills what the brush removed",
                        )
                        .help("apply the brush once more on the other side instead; `part.local(-u, v, w)` is the mirrored anchor"),
                    );
                }
                let node = Node::blend(shape.node.clone(), shape.node.mirrored_x(), k);
                let frame = shape.frame.union(&shape.frame.mirrored_x(), node.bounds());
                Some(Shape { node, frame })
            }
            "twist" | "bend" | "taper" => self.warp(&mut args, expr, def),
            "grab" => self.grab(&mut args, expr, def),
            "smooth" => self.smooth(&mut args, expr, def),
            "inflate" | "flatten" | "pinch" | "crease" | "layer" => {
                self.brush(&mut args, expr, def)
            }
            "noise" => self.noise(&mut args, expr, def),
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

    /// `mesh`: a model made elsewhere, read from a file, as a reference to
    /// build on.
    fn mesh(&mut self, args: &mut Args<'a>, expr: &'a Spanned<Expr>, def: usize) -> Option<Shape> {
        const EXAMPLE: &str = "mesh(\"body.stl\", height: 1.7)";
        let (height, up, turn) = (args.take("height"), args.take("up"), args.take("turn"));
        let (detail, mm, only) = (args.take("detail"), args.take("mm"), args.take("only"));
        // Without `at` it stands on the ground: see below.
        let at = match args.take("at") {
            Some(value) => self.point(value, def).map(Some),
            None => Some(None),
        };
        self.finish(
            args,
            &["height", "up", "turn", "at", "detail", "mm", "only"],
            def,
        );
        let file = match args.positional.as_slice() {
            [Spanned {
                node: Expr::Text(file),
                span,
            }] if !file.trim().is_empty() => Some((file.trim(), span)),
            _ => {
                self.error(
                    def,
                    &expr.span,
                    Diagnostic::error("`mesh` takes the name of one file, between quotes")
                        .help(format!("example: {EXAMPLE}; STL, OBJ and GLB are read")),
                );
                None
            }
        };
        let height = match height {
            Some(value) => self
                .positive_number(value, "the `height` of the mesh", def)
                .map(Some),
            None => Some(None),
        };
        let up = match up {
            Some(value) => self.direction(value, "up", def).map(Some),
            None => Some(None),
        };
        let turn = match turn {
            Some(value) => self.number(value, def),
            None => Some(0.0),
        };
        let detail = match detail {
            Some(value) => match self.number(value, def) {
                Some(cells)
                    if cells.fract() == 0.0
                        && (DETAIL.0 as f32..=DETAIL.1 as f32).contains(&cells) =>
                {
                    Some(cells as u32)
                }
                Some(cells) => {
                    self.error(
                        def,
                        &value.span,
                        Diagnostic::error(format!(
                            "`detail` is a whole number from {} to {}, got {cells}",
                            DETAIL.0, DETAIL.1
                        ))
                        .help(format!(
                            "it is how many cells the longest side of the mesh is kept in: {DEFAULT_DETAIL} when left out, {} for a small piece with fine detail",
                            DETAIL.1
                        )),
                    );
                    None
                }
                None => None,
            },
            None => Some(DEFAULT_DETAIL),
        };
        let mm = match mm {
            Some(value) => self
                .positive_number(value, "the `mm` of the mesh, its real height,", def)
                .map(|mm| Some((mm, &value.span))),
            None => Some(None),
        };
        // Only the box around a shape of the scene: the cells go there.
        let only = match only {
            Some(value) => self.shape(value, def).and_then(|zone| {
                let bounds = zone.node.bounds();
                let size = bounds.size();
                if size.is_finite() && size.min_element() > 0.0 {
                    return Some(Some((bounds.min, bounds.max, zone.node)));
                }
                self.error(
                    def,
                    &value.span,
                    Diagnostic::error("the shape of `only` has no size, so no box of the mesh is read")
                        .help("give a shape around the piece to read, such as `zone = sphere(at: body.local(0.9, 0, 0), r: 0.15)` and `only: zone`"),
                );
                None
            }),
            None => Some(None),
        };
        let ((file, span), at, height, up, mm, only) = (file?, at?, height?, up?, mm?, only?);
        let placing = Placing {
            height,
            up,
            turn: turn?,
            detail: detail?,
            only: only.as_ref().map(|(low, high, _)| Only {
                low: *low,
                high: *high,
                at,
            }),
        };
        let Some(meshes) = self.meshes else {
            self.error(
                def,
                span,
                Diagnostic::error("no file can be read here, so a `mesh` cannot be built")
                    .help("run the scene with the `barro` command or through the MCP server"),
            );
            return None;
        };
        if self.loaded.len() >= MOST_MESHES {
            self.error(
                def,
                span,
                Diagnostic::error(format!("a scene reads {MOST_MESHES} meshes at most"))
                    .help("join the meshes into one file in the program that made them"),
            );
            return None;
        }
        let loaded = match meshes.load(file, &placing) {
            Ok(loaded) => loaded,
            Err(message) => {
                self.error(def, span, Diagnostic::error(message));
                return None;
            }
        };
        for note in &loaded.notes {
            self.warn(def, span, Diagnostic::warning(note.clone()));
        }
        let name = self.definitions[def].name.node.clone();
        // What it measures in the scene and what it really measures give
        // the size of everything else.
        let mm_per_unit = mm.map(|(mm, _)| mm / loaded.info.size[1]);
        if let (Some(scale), Some((_, span))) = (mm_per_unit, mm) {
            let other = self
                .loaded
                .iter()
                .find_map(|m| Some((m.part.clone(), m.mm_per_unit?)))
                .filter(|(_, other)| (scale / other - 1.0).abs() > 1e-3);
            if let Some((other, theirs)) = other {
                self.error(
                    def,
                    span,
                    Diagnostic::error(format!(
                        "`{name}` makes a unit {scale:.4} mm and `{other}` makes it {theirs:.4} mm: a scene has one size"
                    ))
                    .help(format!(
                        "give `mm` in one of them only, or make this one `mm: {:.4}`, which is its height at the size of `{other}`",
                        theirs * loaded.info.size[1]
                    )),
                );
                return None;
            }
        }
        self.loaded.push(MeshInfo {
            part: name,
            mm_per_unit,
            ..loaded.info
        });
        self.asked.push(Asked {
            same: (file.to_string(), height, up, placing.turn, at),
            zone: only.map(|(_, _, zone)| zone),
        });
        // A figure made elsewhere stands on the ground, in the middle,
        // like the ones made here; `at` puts its centre somewhere else.
        let at = at.unwrap_or(Vec3::new(0.0, 0.5 * loaded.info.size[1], 0.0));
        let extremes = loaded.field.extremes().map(|p| p + at);
        // Its own part, as any shape: it is drawn as a reference while the
        // model is not made of it.
        let part = def.min(PartId::MAX as usize) as PartId;
        let node = Node::grid(loaded.field, at, part);
        Some(Shape {
            frame: Frame {
                bounds: node.bounds(),
                extremes,
                axis: None,
            },
            node,
        })
    }

    /// `sweep`, a tube on a curve, and `lock`, strands side by side on one.
    fn sweep(&mut self, args: &mut Args<'a>, part: PartId, def: usize) -> Option<Shape> {
        let function = args.function;
        let lock = function.node == "lock";
        let example = if lock {
            "lock(spline[(0.3, 1, 0.4), (0.45, 0.6, 0.45), (0.4, 0.1, 0.4)], strands: 5, width[0.12, 0.03], turns: 2.5, amplitude: 0.06, flat, towards: right)"
        } else {
            "sweep(spline[(0, 0, 0), (0, 1, 0.1), (0, 2, 0)], radius[0.6, 0.7, 0.45]) or sweep(from: torso.top, dir: up, len: 0.4, radius[0.25, 0.2])"
        };
        // Only a lock has these: on a sweep they are names it does not know.
        let mut own = |name: &str| if lock { args.take(name) } else { None };
        let strands = own("strands");
        // A sweep with a width is a band: a flat body, not a round tube.
        let (width, twist) = (args.take("width"), args.take("twist"));
        let band = !lock && width.is_some();
        let spline = args.take("spline");
        let (from, dir, len) = (args.take("from"), args.take("dir"), args.take("len"));
        let (turns, amplitude) = (args.take("turns"), args.take("amplitude"));
        let (towards, phase) = (args.take("towards"), args.take("phase"));
        let (on, lift) = (args.take("on"), args.take("lift"));
        let fan = FAN.map(|name| args.take(name));
        let flat = args.take_word(FLAT).then_some(&function.span);
        let both = args.take_word(BOTH);
        // The strands of a lock are as thick as their spacing when no radius
        // is given.
        let given = args
            .named
            .iter()
            .any(|(name, _, _)| name.node == "radius" || name.node == "r");
        let radii = if lock && !given {
            Some(Vec::new())
        } else {
            self.radii(args, example, def)
        };
        self.no_positional(args, example, def);
        self.finish(
            args,
            &[
                "spline",
                "from",
                "dir",
                "len",
                "radius",
                "r",
                "turns",
                "amplitude",
                "towards",
                "phase",
                "on",
                "lift",
                "width",
                "twist",
            ]
            .iter()
            .chain(if lock { LOCK } else { &[] })
            .chain(FAN.iter())
            .copied()
            .collect::<Vec<_>>(),
            def,
        );
        let coil = self.coil((turns, amplitude), flat, towards, phase, lock || band, def);
        let ribbon = if lock || band {
            self.ribbon(strands, width, twist, function, example, def)
        } else {
            if let Some(twist) = twist {
                self.error(
                    def,
                    &twist.span,
                    Diagnostic::error("`twist` turns a band over, and this `sweep` is a round tube: it has no `width`")
                        .help("example: sweep(from: (0, 1, 0), dir: down, len: 1, radius: 0.02, width[0.2, 0.05], twist: 180); to turn a whole shape, twist(part, angle: 30)"),
                );
            }
            None
        };

        let points = match (spline, from, dir, len) {
            (Some(spline), None, None, None) => {
                let Expr::List(items) = &spline.node else {
                    self.error(
                        def,
                        &spline.span,
                        Diagnostic::error("`spline` is a list of points")
                            .help(format!("example: {example}")),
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
                    Diagnostic::error(format!(
                        "`{}` needs either `spline[...]` or `from`, `dir` and `len`",
                        function.node
                    ))
                    .help(format!("example: {example}")),
                );
                return None;
            }
        };
        let lying = self.lying(on, lift, def);
        let fan = self.fan(fan, both, function, def);
        let (radii, coil, lying, fan) = (radii?, coil?, lying?, fan?);
        // The line is kept out of the shape it lies on: a point that is in
        // it, or nearer than asked, goes out along the way the field grows.
        let keep = lying.as_ref().map(|(field, lift, fine)| {
            move |at: Vec3, radius: f32| -> Vec3 {
                let want = lift.unwrap_or(0.5 * radius);
                let mut p = Vec3A::from(at);
                for _ in 0..16 {
                    let away = field.eval(p);
                    if away >= want - 0.02 * fine {
                        break;
                    }
                    p += field.normal(p, *fine) * (want - away);
                }
                p.into()
            }
        });
        let keep: Option<spline::Keep> = keep.as_ref().map(|keep| keep as spline::Keep);
        // A lock or a band lies flat on the shape: its width follows the
        // surface. A ringlet keeps its strands along the line it goes around.
        let ground = lying
            .as_ref()
            .filter(|_| coil.as_ref().is_none_or(|coil| coil.flat))
            .map(|(field, _, fine)| {
                move |at: Vec3| -> (f32, Vec3) {
                    let p = Vec3A::from(at);
                    (field.eval(p), field.normal(p, *fine).into())
                }
            });
        let ground: Option<spline::Ground> = ground.as_ref().map(|ground| ground as spline::Ground);
        if let (Some(side), Some(towards)) = (coil.as_ref().and_then(|c| c.towards), towards) {
            if !spline::crosses(&points, side) {
                self.error(
                    def,
                    &towards.span,
                    Diagnostic::error(format!("`towards` points along the line the {} starts on", function.node))
                        .help("give a side across the line: for a line that goes down, `towards: right` or `towards: front`"),
                );
                return None;
            }
        }
        let mut ribbon = if lock || band { Some(ribbon?) } else { None };
        if let (Some(ribbon), true) = (&mut ribbon, band) {
            ribbon.band = true;
            ribbon.strands = 1;
        }
        // A band that lies on a shape bends across to follow it.
        let lanes = if lying.is_some() { 3 } else { 1 };
        let radii = match &ribbon {
            Some(ribbon) if radii.is_empty() => {
                // A little more than half the way to the next strand, so that
                // neighbours touch and leave a groove between them.
                let widest = ribbon.width.iter().copied().fold(0.0, f32::max);
                vec![0.6 * widest / (ribbon.strands - 1) as f32]
            }
            _ => radii,
        };
        let mut fan = fan;
        if let Some((fan, copies)) = &mut fan {
            let each = ribbon.as_ref().map_or(1, |ribbon| ribbon.strands);
            if fan.count * each > MOST_CHAINS {
                self.error(
                    def,
                    &copies.span,
                    Diagnostic::error(format!(
                        "{} copies of {each} strands are {} strands, and one part takes {MOST_CHAINS}",
                        fan.count,
                        fan.count * each
                    ))
                    .help(format!(
                        "at most {} copies of this lock, or fewer and thicker strands in each",
                        MOST_CHAINS / each
                    )),
                );
                return None;
            }
            let make = |points: &[Vec3],
                        radii: &[f32],
                        coil: Option<&spline::Coil>,
                        ribbon: Option<&spline::Ribbon>| match ribbon {
                Some(ribbon) if ribbon.band => {
                    let (middle, face) =
                        spline::band(points, radii, coil, ribbon, keep, ground, lanes);
                    (middle, Vec::new(), face)
                }
                Some(ribbon) => {
                    let (middle, strands) =
                        spline::ribbon(points, radii, coil, ribbon, keep, ground);
                    (middle, strands, Vec::new())
                }
                None => {
                    let chain = spline::wound(points, radii, coil, keep);
                    (chain.clone(), vec![chain], Vec::new())
                }
            };
            let fan = &Fan {
                row: fan.row.take().map(|row| row.written_at(points[0])),
                ..*fan
            };
            // The side a coil starts on, or the strands lie towards, turns
            // with each copy, so it is settled here and not on each line.
            let start = (points[1] - points[0]).normalize_or_zero();
            let upright = if start.y.abs() > 0.9 {
                Vec3::Z
            } else {
                Vec3::Y
            };
            let side = coil.as_ref().and_then(|c| c.towards).unwrap_or(upright);
            let carrier = coil.as_ref().map_or(
                spline::Coil {
                    turns: 0.0,
                    amplitude: vec![0.0],
                    flat: true,
                    towards: None,
                    phase: 0.0,
                },
                |c| spline::Coil {
                    turns: c.turns,
                    amplitude: c.amplitude.clone(),
                    flat: c.flat,
                    towards: None,
                    phase: c.phase,
                },
            );
            let wound = coil.is_some() || ribbon.is_some();
            // It is anchored along the line as it is written.
            let (middle, _, _) = make(&points, &radii, coil.as_ref(), ribbon.as_ref());
            let whole = fan.spread.abs() >= std::f32::consts::TAU - 1e-4;
            let step = match &fan.row {
                Some(row) => row.length() / (fan.count - 1) as f32,
                None if whole => fan.spread / fan.count as f32,
                None => fan.spread / (fan.count - 1) as f32,
            };
            let mut chains = Vec::with_capacity(fan.count * each);
            let mut face = Vec::new();
            for i in 0..fan.count {
                let roll = |channel: u32| fan.vary * chance(fan.seed, i as u32, channel);
                // A whole turn starts on the line; a fan has it in its middle.
                let place = if whole {
                    i as f32
                } else {
                    i as f32 - 0.5 * (fan.count - 1) as f32
                };
                // In a row, each copy starts at its place on the line and is
                // the line as written moved there; about a point, it is the
                // line as written turned.
                let set = fan
                    .row
                    .as_ref()
                    .map(|row| row.place(step * (i as f32 + 0.4 * roll(0)), i));
                let angle = step * (place + 0.4 * roll(0));
                let turn = |v: Vec3| match &set {
                    Some((_, moved, _)) => moved(v),
                    None => turned(v, fan.axis, angle),
                };
                let (to, from) = match &set {
                    Some((at, _, _)) => (*at, points[0]),
                    None => (fan.around, fan.around),
                };
                // The other side of a row is a mirror image: what winds,
                // winds the other way.
                let hand = match &set {
                    Some((_, _, true)) => -1.0,
                    _ => 1.0,
                };
                let mut line: Vec<Vec3> = points.iter().map(|p| to + turn(*p - from)).collect();
                // Each leans its own way, more the farther from its start.
                let lean = Vec3::new(roll(1), roll(2), roll(3)) * 0.12;
                let mut walked = 0.0;
                for k in 1..line.len() {
                    walked += (points[k] - points[k - 1]).length();
                    line[k] += lean * walked;
                }
                let share = 1.0 - 0.35 * fan.vary * (0.5 + 0.5 * chance(fan.seed, i as u32, 4));
                if share < 0.999 {
                    line = spline::shortened(&line, share);
                }
                let size = 1.0 + 0.25 * roll(5);
                let radii: Vec<f32> = radii.iter().map(|r| r * size).collect();
                let ribbon = ribbon.as_ref().map(|ribbon| spline::Ribbon {
                    strands: ribbon.strands,
                    width: ribbon.width.iter().map(|w| w * size).collect(),
                    twist: ribbon.twist * hand,
                    band: ribbon.band,
                });
                let swing = 1.0 + 0.4 * roll(7);
                let coil = wound.then(|| spline::Coil {
                    turns: (carrier.turns * hand * share * (1.0 + 0.3 * roll(6)))
                        .clamp(-spline::MOST_TURNS, spline::MOST_TURNS),
                    amplitude: carrier.amplitude.iter().map(|a| a * swing).collect(),
                    flat: carrier.flat,
                    towards: Some(turn(side)),
                    phase: carrier.phase + std::f32::consts::PI * roll(8),
                });
                let (_, strands, triangles) = make(&line, &radii, coil.as_ref(), ribbon.as_ref());
                chains.extend(strands);
                face.extend(triangles);
            }
            if face.len() > MOST_TRIANGLES {
                self.error(
                    def,
                    &copies.span,
                    Diagnostic::error(format!(
                        "{} copies of this band are {} triangles, and one part takes {MOST_TRIANGLES}",
                        fan.count,
                        face.len()
                    ))
                    .help(format!(
                        "about {} copies of it fit; a band that waves or turns less, or does not lie on a shape, takes fewer triangles",
                        fan.count * MOST_TRIANGLES / face.len()
                    )),
                );
                return None;
            }
            if band {
                let all: Vec<(Vec3, f32)> = face.iter().flatten().copied().collect();
                let node = Node::shell(face, part);
                let mut frame = Frame::of_chain(&node, all);
                frame.axis = Some(Arc::new(middle));
                return Some(Shape { node, frame });
            }
            let all: Vec<(Vec3, f32)> = chains.iter().flatten().copied().collect();
            let node = Node::strands(chains, part);
            let mut frame = Frame::of_chain(&node, all);
            frame.axis = Some(Arc::new(middle));
            return Some(Shape { node, frame });
        }
        if let Some(ribbon) = ribbon.as_ref().filter(|ribbon| ribbon.band) {
            let (middle, face) =
                spline::band(&points, &radii, coil.as_ref(), ribbon, keep, ground, lanes);
            let all: Vec<(Vec3, f32)> = face.iter().flatten().copied().collect();
            let node = Node::shell(face, part);
            let mut frame = Frame::of_chain(&node, all);
            frame.axis = Some(Arc::new(middle));
            return Some(Shape { node, frame });
        }
        if let Some(ribbon) = &ribbon {
            let (middle, strands) =
                spline::ribbon(&points, &radii, coil.as_ref(), ribbon, keep, ground);
            let all: Vec<(Vec3, f32)> = strands.iter().flatten().copied().collect();
            let node = Node::strands(strands, part);
            let mut frame = Frame::of_chain(&node, all);
            // It is anchored along its middle, not along one of its strands.
            frame.axis = Some(Arc::new(middle));
            return Some(Shape { node, frame });
        }
        if let (Some(coil), Some(turns)) = (coil.as_ref().filter(|c| !c.flat), turns) {
            // Turns closer than the tube is thick are one ribbed body.
            let thick = 2.0 * radii.iter().copied().fold(0.0, f32::max);
            let length = spline::length(&points);
            if length / coil.turns.abs() < thick {
                self.warn(
                    def,
                    &turns.span,
                    Diagnostic::warning(format!(
                        "the turns are {:.3} apart and the tube is {:.3} thick, so they join into one ribbed body",
                        length / coil.turns.abs(),
                        thick
                    ))
                    .help(format!(
                        "for turns that stay apart, use fewer than {:.1} turns or a radius under {:.3}",
                        length / thick,
                        0.5 * length / coil.turns.abs()
                    )),
                );
            }
        }
        let chain = spline::wound(&points, &radii, coil.as_ref(), keep);
        let node = Node::sweep(chain.clone(), part);
        let frame = Frame::of_chain(&node, chain);
        Some(Shape { node, frame })
    }

    /// `turns` and `amplitude` of a `sweep`: the tube wound around its curve.
    /// The outer `None` is an error; the inner one is a plain sweep.
    fn coil(
        &mut self,
        (turns, amplitude): (Option<&'a Spanned<Expr>>, Option<&'a Spanned<Expr>>),
        flat: Option<&Span>,
        towards: Option<&'a Spanned<Expr>>,
        phase: Option<&'a Spanned<Expr>>,
        lock: bool,
        def: usize,
    ) -> Option<Option<spline::Coil>> {
        const EXAMPLE: &str =
            "sweep(from: (0, 0, 0), dir: back, len: 0.6, radius[0.05, 0.02], turns: 2.5, amplitude: 0.1)";
        let (turns, amplitude) = match (turns, amplitude) {
            (None, None) => {
                // What shapes a coil means nothing without one, but for the
                // side the strands of a lock lie towards.
                let stray = [
                    flat.map(|span| ("flat", span)),
                    towards
                        .filter(|_| !lock)
                        .map(|value| ("towards", &value.span)),
                    phase.map(|value| ("phase", &value.span)),
                ];
                let Some((name, span)) = stray.into_iter().flatten().next() else {
                    let Some(towards) = towards else {
                        return Some(None);
                    };
                    return self.direction(towards, "towards", def).map(|side| {
                        Some(spline::Coil {
                            turns: 0.0,
                            amplitude: vec![0.0],
                            flat: true,
                            towards: Some(side),
                            phase: 0.0,
                        })
                    });
                };
                self.error(
                    def,
                    span,
                    Diagnostic::error(format!(
                        "`{name}` shapes a coiled `sweep`, and this one has no `turns` and `amplitude`"
                    ))
                    .help(format!("example: {EXAMPLE}")),
                );
                return None;
            }
            (Some(turns), Some(amplitude)) => (turns, amplitude),
            (Some(alone), None) | (None, Some(alone)) => {
                self.error(
                    def,
                    &alone.span,
                    Diagnostic::error(
                        "a coiled `sweep` needs both `turns` and `amplitude`: how many times it goes around its curve and how far from it",
                    )
                    .help(format!("example: {EXAMPLE}")),
                );
                return None;
            }
        };
        let count = self.number(turns, def);
        let items: Vec<&'a Spanned<Expr>> = match &amplitude.node {
            Expr::List(items) => items.iter().collect(),
            _ => vec![amplitude],
        };
        let far: Vec<Option<f32>> = items.iter().map(|item| self.number(item, def)).collect();
        let far = far.into_iter().collect::<Option<Vec<f32>>>();
        let towards = match towards {
            Some(value) => self.direction(value, "towards", def).map(Some),
            None => Some(None),
        };
        let phase = match phase {
            Some(value) => self.number(value, def),
            None => Some(0.0),
        };
        let (count, far, towards, phase) = (count?, far?, towards?, phase?);
        if count == 0.0 || count.abs() > spline::MOST_TURNS {
            self.error(
                def,
                &turns.span,
                Diagnostic::error(format!(
                    "`turns` is from {} to {} and not zero, got {}",
                    -spline::MOST_TURNS,
                    spline::MOST_TURNS,
                    count
                ))
                .help("a negative number winds the other way; more turns than that do not fit in one sweep, and a second sweep does not carry the coil on, so make the tube thicker or the line shorter instead"),
            );
            return None;
        }
        if far.iter().any(|a| *a < 0.0) || !far.iter().any(|a| *a > 0.0) {
            self.error(
                def,
                &amplitude.span,
                Diagnostic::error(
                    "`amplitude` is how far the tube goes from its curve: no value below zero and at least one above",
                )
                .help("one value all along, `amplitude: 0.1`, or a profile like the radius, `amplitude[0, 0.1, 0.04]`"),
            );
            return None;
        }
        Some(Some(spline::Coil {
            turns: count,
            amplitude: far,
            flat: flat.is_some(),
            towards,
            phase: phase.to_radians(),
        }))
    }

    /// `copies` of a `sweep` or a `lock` and what places them, in the order of
    /// [`FAN`]. The outer `None` is an error; the inner one is a single line.
    fn fan(
        &mut self,
        [copies, around, axis, spread, vary, seed, along]: [Option<&'a Spanned<Expr>>; 7],
        both: bool,
        function: &'a Spanned<String>,
        def: usize,
    ) -> Option<Option<(Fan, &'a Spanned<Expr>)>> {
        const EXAMPLE: &str =
            "lock(spline[head.front, (0, 0.2, 0.9), (0, -0.6, 0.8)], width[0.2, 0.04], on: head, copies: 9, around: head.center, spread: 240, vary: 0.5)";
        const IN_A_ROW: &str =
            "lock(spline[head.top, (0.6, 0.7, 0.2), (0.8, -0.4, 0.2)], width[0.12, 0.03], on: head, copies: 20, along[head.top, (0, 0.8, -0.5), (0, 0.3, -0.8)], both_sides, vary: 0.4)";
        let Some(copies) = copies else {
            let stray = [around, axis, spread, vary, seed, along];
            let Some((name, value)) = FAN[1..].iter().zip(stray).find_map(|(n, v)| Some((n, v?)))
            else {
                if both {
                    self.error(
                        def,
                        &function.span,
                        Diagnostic::error(format!(
                            "`{BOTH}` sets the copies of a `{}` on the two sides of a line, and this one has no `copies`",
                            function.node
                        ))
                        .help(format!("example: {IN_A_ROW}")),
                    );
                    return None;
                }
                return Some(None);
            };
            self.error(
                def,
                &value.span,
                Diagnostic::error(format!(
                    "`{name}` places the copies of a `{}`, and this one has no `copies`",
                    function.node
                ))
                .help(format!("example: {EXAMPLE}")),
            );
            return None;
        };
        let count = self.number(copies, def);
        // The copies turn about a point or start along a line, not both.
        if let (Some(_), Some(other)) = (along, around.or(spread)) {
            let name = if around.is_some() { "around" } else { "spread" };
            self.error(
                def,
                &other.span,
                Diagnostic::error(format!(
                    "`{name}` turns the copies about a point, and `along` sets them in a row"
                ))
                .help("keep one of the two: `around`, with `spread`, for a fan or a ring; `along` for a parting, a fringe or a mane"),
            );
            return None;
        }
        if both && along.is_none() {
            self.error(
                def,
                &copies.span,
                Diagnostic::error(format!(
                    "`{BOTH}` sets the copies on the two sides of a line, and these turn about a point"
                ))
                .help(format!("give the line with `along`: {IN_A_ROW}")),
            );
            return None;
        }
        let row = match along {
            Some(along) => Some(self.row(along, IN_A_ROW, def)?),
            None => None,
        };
        let centre = match around {
            Some(value) => self.point(value, def),
            None if row.is_some() => Some(Vec3::ZERO),
            None => {
                self.error(
                    def,
                    &copies.span,
                    Diagnostic::error("`copies` needs `around`, the point the copies turn about, or `along`, the line they start on")
                        .help(format!("example: {EXAMPLE}")),
                );
                None
            }
        };
        let axis = match axis {
            Some(value) => self.direction(value, "axis", def),
            None => Some(Vec3::Y),
        };
        let mut number = |value: Option<&'a Spanned<Expr>>, or: f32| match value {
            Some(value) => self.number(value, def),
            None => Some(or),
        };
        let (angle, varied, seeded) = (number(spread, 360.0), number(vary, 0.0), number(seed, 0.0));
        let (count, centre, axis) = (count?, centre?, axis?);
        let (angle, varied, seeded) = (angle?, varied?, seeded?);
        if count.fract() != 0.0 || count < 2.0 || count > MOST_COPIES as f32 {
            self.error(
                def,
                &copies.span,
                Diagnostic::error(format!(
                    "`copies` is a whole number from 2 to {MOST_COPIES}, got {count}"
                ))
                .help("it counts the line as written too: `copies: 2` is that one and one more"),
            );
            return None;
        }
        if let Some(value) = spread.filter(|_| angle == 0.0 || angle.abs() > 360.0) {
            self.error(
                def,
                &value.span,
                Diagnostic::error(format!(
                    "`spread` is the angle from the first copy to the last, up to 360 degrees and not zero, got {angle}"
                ))
                .help("`spread: 360`, or none, is all the way round; `spread: 120` is a fan with the line as written in its middle"),
            );
            return None;
        }
        if let Some(value) = vary.filter(|_| !(0.0..=1.0).contains(&varied)) {
            self.error(
                def,
                &value.span,
                Diagnostic::error(format!("`vary` is from 0 to 1, got {varied}"))
                    .help("0, or none, makes the copies the same; 0.3 is a tidy head of hair and 1 a wild one"),
            );
            return None;
        }
        if let Some(value) =
            seed.filter(|_| seeded.fract() != 0.0 || !(0.0..=65535.0).contains(&seeded))
        {
            self.error(
                def,
                &value.span,
                Diagnostic::error(format!(
                    "`seed` is a whole number from 0 to 65535, got {seeded}"
                ))
                .help("another seed is another draw of the same variation: `seed: 2`"),
            );
            return None;
        }
        let row = match (row, along) {
            (Some(line), Some(along)) => {
                let row = Row::new(line, axis, both);
                if row.is_none() {
                    self.error(
                        def,
                        &along.span,
                        Diagnostic::error("the line of `along` runs along `axis`, the direction the copies keep")
                            .help("`axis` is `up` when left out, which suits a line over a head or along a back; for a line that goes up and down, give the way out of the shape: `axis: back`"),
                    );
                }
                Some(row?)
            }
            _ => None,
        };
        Some(Some((
            Fan {
                count: count as usize,
                around: centre,
                axis,
                spread: angle.to_radians(),
                vary: varied,
                seed: seeded as u32,
                row,
            },
            copies,
        )))
    }

    /// The line of `along`, as points close together.
    fn row(&mut self, along: &'a Spanned<Expr>, example: &str, def: usize) -> Option<Vec<Vec3>> {
        let Expr::List(items) = &along.node else {
            self.error(
                def,
                &along.span,
                Diagnostic::error("`along` is a list of points: the line the copies start on")
                    .help(format!("example: {example}")),
            );
            return None;
        };
        let points: Vec<Option<Vec3>> = items.iter().map(|item| self.point(item, def)).collect();
        let points = points.into_iter().collect::<Option<Vec<Vec3>>>()?;
        if points.len() < 2 {
            self.error(
                def,
                &along.span,
                Diagnostic::error(format!(
                    "`along` needs at least two points, got {}",
                    points.len()
                ))
                .help(format!("example: {example}")),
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
                Diagnostic::error("two points in a row of `along` are the same")
                    .help("remove one of them"),
            );
            return None;
        }
        Some(
            spline::sample(&points, &[1.0])
                .into_iter()
                .map(|(p, _)| p)
                .collect(),
        )
    }

    /// `on` and `lift` of a `sweep` or a `lock`: the shape it lies on, as its
    /// field, how far from it the centre of the tube stays (half the radius
    /// when `None`) and a length that is small beside the shape. The outer
    /// `None` is an error; the inner one is a line that lies on nothing.
    #[allow(clippy::type_complexity)]
    fn lying(
        &mut self,
        on: Option<&'a Spanned<Expr>>,
        lift: Option<&'a Spanned<Expr>>,
        def: usize,
    ) -> Option<Option<(Program, Option<f32>, f32)>> {
        let Some(on) = on else {
            if let Some(lift) = lift {
                self.error(
                    def,
                    &lift.span,
                    Diagnostic::error("`lift` is how far the line stays from the shape it lies on, and this one has no `on`")
                        .help("name the shape, as in `on: head, lift: 0.02`, or leave `lift` out"),
                );
                return None;
            }
            return Some(None);
        };
        let shape = self.shape(on, def);
        let lift = match lift {
            Some(value) => match self.number(value, def) {
                Some(lift) if lift < 0.0 => {
                    self.error(
                        def,
                        &value.span,
                        Diagnostic::error(format!("`lift` is a distance out of the shape, got {lift}"))
                            .help("`lift: 0` keeps the centre of the tube on the surface, so half of it is sunk; left out, it is half the radius"),
                    );
                    None
                }
                other => other.map(Some),
            },
            None => Some(None),
        };
        let (shape, lift) = (shape?, lift?);
        let bounds = shape.node.bounds();
        let fine = 1e-3 * (bounds.max - bounds.min).length().max(1e-3);
        Some(Some((Program::compile(&shape.node), lift, fine)))
    }

    /// `strands`, `width` and `twist` of a `lock`: its strands side by side.
    fn ribbon(
        &mut self,
        strands: Option<&'a Spanned<Expr>>,
        width: Option<&'a Spanned<Expr>>,
        twist: Option<&'a Spanned<Expr>>,
        function: &'a Spanned<String>,
        example: &str,
        def: usize,
    ) -> Option<spline::Ribbon> {
        let count = match strands {
            Some(value) => self.number(value, def),
            None => Some(5.0),
        };
        let twist = match twist {
            Some(value) => self.number(value, def),
            None => Some(0.0),
        };
        let Some(width) = width else {
            self.error(
                def,
                &function.span,
                Diagnostic::error("`lock` needs `width`: from its first strand to its last")
                    .help(format!("example: {example}")),
            );
            return None;
        };
        let items: Vec<&'a Spanned<Expr>> = match &width.node {
            Expr::List(items) => items.iter().collect(),
            _ => vec![width],
        };
        let wide: Vec<Option<f32>> = items.iter().map(|item| self.number(item, def)).collect();
        let wide = wide.into_iter().collect::<Option<Vec<f32>>>();
        let (count, twist, wide) = (count?, twist?, wide?);
        if count.fract() != 0.0 || count < 2.0 || count > spline::MOST_STRANDS as f32 {
            self.error(
                def,
                strands.map_or(&function.span, |value| &value.span),
                Diagnostic::error(format!(
                    "`strands` is a whole number from 2 to {}, got {count}",
                    spline::MOST_STRANDS
                ))
                .help("one strand is a `sweep`; for more, lay two locks side by side"),
            );
            return None;
        }
        if wide.iter().any(|w| *w < 0.0) || !wide.iter().any(|w| *w > 0.0) {
            self.error(
                def,
                &width.span,
                Diagnostic::error(
                    "`width` is from the first strand to the last: no value below zero and at least one above",
                )
                .help("one value all along, `width: 0.12`, or a profile like the radius, `width[0.12, 0.03]`, where a small last one gathers the strands into a tip"),
            );
            return None;
        }
        Some(spline::Ribbon {
            strands: count as usize,
            width: wide,
            twist: twist.to_radians(),
            band: false,
        })
    }

    /// `twist`, `bend` and `taper`: the shape deformed along an axis.
    fn warp(&mut self, args: &mut Args<'a>, expr: &'a Spanned<Expr>, def: usize) -> Option<Shape> {
        let function = args.function;
        let kind = function.node.as_str();
        let example = match kind {
            "twist" => "twist(body, angle: 30)",
            "bend" => "bend(tail, angle: 40, towards: up)",
            _ => "taper(leg, to: 0.6)",
        };
        let axis = args.take("axis");
        let (angle, towards, from, to) = match kind {
            "twist" => (args.take("angle"), None, None, None),
            "bend" => (args.take("angle"), args.take("towards"), None, None),
            _ => (None, None, args.take("from"), args.take("to")),
        };
        let accepted: &[&str] = match kind {
            "twist" => &["angle", "axis"],
            "bend" => &["angle", "towards", "axis"],
            _ => &["to", "from", "axis"],
        };
        self.finish(args, accepted, def);
        let shape = self.only_shape(args, expr, example, def);
        let axis = match axis {
            Some(value) => self.direction(value, "axis", def).map(Some),
            None => Some(None),
        };
        let towards = match towards {
            Some(value) => self
                .direction(value, "towards", def)
                .map(|d| Some((d, value))),
            None => Some(None),
        };
        let degrees = if kind == "taper" {
            Some(0.0)
        } else {
            match angle {
                Some(value) => self.number(value, def),
                None => {
                    self.error(
                        def,
                        &function.span,
                        Diagnostic::error(format!("`{kind}` needs `angle` (in degrees)"))
                            .help(format!("example: {example}")),
                    );
                    None
                }
            }
        };
        let scales = if kind == "taper" {
            let from = match from {
                Some(value) => self.scale(value, def),
                None => Some(1.0),
            };
            let to = match to {
                Some(value) => self.scale(value, def),
                None => {
                    self.error(
                        def,
                        &function.span,
                        Diagnostic::error("`taper` needs `to` (the scale at the tip)").help(
                            format!(
                                "example: {example}; `to: 0.6` leaves the tip at 60% of its width"
                            ),
                        ),
                    );
                    None
                }
            };
            Some((from?, to?))
        } else {
            None
        };
        let (shape, axis, towards, degrees) = (shape?, axis?, towards?, degrees?);

        // The axis: the centre line of a limb, or the height of anything else.
        let bounds = shape.frame.bounds;
        let (origin, dir, len) = match (axis, &shape.frame.axis) {
            (None, Some(line)) if (line[line.len() - 1].0 - line[0].0).length() > 1e-5 => {
                let chord = line[line.len() - 1].0 - line[0].0;
                (line[0].0, chord.normalize(), chord.length())
            }
            (axis, _) => {
                let dir = axis.unwrap_or(Vec3::Y);
                let extent = dir.abs().dot(bounds.size());
                (bounds.center() - dir * (extent * 0.5), dir, extent)
            }
        };
        let mut side = match towards {
            Some((towards, value)) => {
                let across = towards - dir * towards.dot(dir);
                if across.length() < 0.05 {
                    self.error(
                        def,
                        &value.span,
                        Diagnostic::error("`towards` points along the axis of the bend")
                            .help("pick a direction across the shape, such as `front`, `back`, `left` or `right`"),
                    );
                    return None;
                }
                across.normalize()
            }
            None if kind == "bend" && dir.z.abs() < 0.9 => (Vec3::Z - dir * dir.z).normalize(),
            None => dir.any_orthonormal_vector(),
        };

        // How far the shape reaches from the axis, in all and towards the side.
        let reach = |side: Vec3| {
            let other = side.cross(dir);
            bounds.corners().iter().fold((0.0f32, 0.0f32), |reach, c| {
                let q = *c - origin;
                let (x, z) = (q.dot(side), q.dot(other));
                (reach.0.max(x.hypot(z)), reach.1.max(x))
            })
        };
        let warp = match kind {
            "twist" => {
                let angle = degrees.to_radians();
                let most = 4.9 * len / reach(side).0.max(1e-6);
                if angle.abs() > most {
                    self.error(
                        def,
                        &expr.span,
                        Diagnostic::error(format!(
                            "a twist of {degrees} degrees is too much for a shape this thick"
                        ))
                        .help(format!(
                            "keep it under {:.0} degrees, or twist a thinner part",
                            most.to_degrees().floor()
                        )),
                    );
                    return None;
                }
                Warp::Twist { angle }
            }
            "bend" => {
                let mut angle = degrees.to_radians();
                if angle < 0.0 {
                    (angle, side) = (-angle, -side);
                }
                let thick = reach(side).1;
                let most = (len / (1.25 * thick.max(1e-6))).min(std::f32::consts::PI);
                if angle > most {
                    self.error(
                        def,
                        &expr.span,
                        Diagnostic::error(format!(
                            "a bend of {degrees} degrees is too tight: the shape would fold into itself"
                        ))
                        .help(format!(
                            "keep the angle under {:.0} degrees, or bend a longer or thinner part",
                            most.to_degrees().floor()
                        )),
                    );
                    return None;
                }
                Warp::Bend { angle }
            }
            _ => {
                let (from, to) = scales?;
                Warp::Taper { from, to }
            }
        };
        let unchanged = match warp {
            Warp::Twist { angle } | Warp::Bend { angle } => angle.abs() < 1e-5,
            Warp::Taper { from, to } => from == 1.0 && to == 1.0,
            Warp::Grab { .. } => false,
        };
        if unchanged || len < 1e-6 {
            return Some(shape);
        }

        let node = Node::warp(shape.node, warp, origin, dir, side, len);
        let frame = match &shape.frame.axis {
            Some(line) => {
                let moved = line
                    .iter()
                    .map(|(p, r)| {
                        let scale = match warp {
                            Warp::Taper { from, to } => {
                                from + (to - from) * ((*p - origin).dot(dir) / len).clamp(0.0, 1.0)
                            }
                            _ => 1.0,
                        };
                        (node.moved(*p), r * scale)
                    })
                    .collect();
                Frame::of_chain(&node, moved)
            }
            None => Frame::of_bounds(node.bounds()),
        };
        Some(Shape { node, frame })
    }

    /// `grab`: what is near a point pulled along a direction, the rest of the
    /// shape left where it is.
    fn grab(&mut self, args: &mut Args<'a>, expr: &'a Spanned<Expr>, def: usize) -> Option<Shape> {
        const EXAMPLE: &str = "grab(head, at: head.local(0, -0.2, 1), r: 0.3, by: front * 0.1)";
        let function = args.function;
        let (at, r, by) = (args.take("at"), args.take("r"), args.take("by"));
        let both = args.take_word(BOTH);
        self.finish(args, &["at", "r", "by"], def);
        let shape = self.only_shape(args, expr, EXAMPLE, def);
        let missing = |this: &mut Self, name: &str, what: &str| {
            this.error(
                def,
                &function.span,
                Diagnostic::error(format!("`grab` needs `{name}` ({what})"))
                    .help(format!("example: {EXAMPLE}")),
            );
        };
        let at = match at {
            Some(value) => self.point(value, def),
            None => {
                missing(self, "at", "the middle of what is pulled");
                None
            }
        };
        let radius = match r {
            Some(value) => self.positive_number(value, "the radius `r` of the grab", def),
            None => {
                missing(self, "r", "how far from `at` the pull reaches");
                None
            }
        };
        let pull = match by {
            Some(value) => self.point(value, def).map(|p| (p, value)),
            None => {
                missing(self, "by", "which way and how far, such as `front * 0.1`");
                None
            }
        };
        let (shape, at, mut radius, (pull, by)) = (shape?, at?, radius?, pull?);
        let far = pull.length();
        if far < 1e-6 {
            self.error(
                def,
                &by.span,
                Diagnostic::error("`by` cannot be zero: the grab would change nothing")
                    .help(format!("example: {EXAMPLE}")),
            );
            return None;
        }
        if far > GRAB_MOST * radius + 1e-6 {
            // Further than this the shape would fold over itself: the grab is
            // made as wide as its pull needs, and says so.
            let wide = far / GRAB_MOST;
            self.warn(
                def,
                &by.span,
                Diagnostic::warning(format!(
                    "the grab was widened from `r: {radius}` to `r: {wide:.3}`: it cannot pull by more than {GRAB_MOST} of its radius"
                ))
                .help(format!(
                    "to keep it {radius} wide, pull by {:.3} at most, or grab twice",
                    GRAB_MOST * radius
                )),
            );
            radius = wide;
        }
        if Program::compile(&shape.node).eval(at.into()) > radius {
            self.error(
                def,
                &expr.span,
                Diagnostic::error("the grab does not reach the shape").help(
                    "put `at` on the part that moves, such as `head.front` or `head.local(0.3, 0.2, 1)`",
                ),
            );
            return None;
        }
        if both && at.x.abs() < 1e-4 * radius {
            self.error(
                def,
                &expr.span,
                Diagnostic::error(
                    "`both_sides` repeats a grab on the other side, and this one is on the middle",
                )
                .help(
                    "leave `both_sides` out: a grab on the middle already works on the two sides",
                ),
            );
            return None;
        }
        let pulled = |on: Node, at: Vec3, pull: Vec3| {
            let dir = pull / far;
            Node::warp(
                on,
                Warp::Grab { by: far },
                at,
                dir,
                dir.any_orthonormal_vector(),
                radius,
            )
        };
        let mirrored = |p: Vec3| Vec3::new(-p.x, p.y, p.z);
        let first = pulled(shape.node, at, pull);
        // The centre line of a limb goes with it.
        let follow = |line: &[(Vec3, f32)], node: &Node| -> Vec<(Vec3, f32)> {
            line.iter().map(|(p, r)| (node.moved(*p), *r)).collect()
        };
        let mut line = shape.frame.axis.as_ref().map(|line| follow(line, &first));
        let node = if both {
            let second = pulled(first, mirrored(at), mirrored(pull));
            line = line.map(|line| follow(&line, &second));
            second
        } else {
            first
        };
        let frame = match line {
            Some(line) => Frame::of_chain(&node, line),
            None => Frame::of_bounds(node.bounds()),
        };
        Some(Shape { node, frame })
    }

    /// `within:` of a brush or a relief: the shape it is kept inside.
    fn mask(&mut self, within: Option<&'a Spanned<Expr>>, def: usize) -> Option<Option<Node>> {
        match within {
            Some(value) => self.shape(value, def).map(|shape| Some(shape.node)),
            None => Some(None),
        }
    }

    /// `inflate`, `flatten`, `pinch`, `crease` and `layer`: the surface moved
    /// near a dab or a stroke, which is laid on the surface.
    fn brush(&mut self, args: &mut Args<'a>, expr: &'a Spanned<Expr>, def: usize) -> Option<Shape> {
        let function = args.function;
        let kind = function.node.as_str();
        let (brush, example) = match kind {
            "inflate" => (Brush::Inflate, "inflate(head, at: head.local(0.5, -0.2, 0.8), r: 0.2, by: 0.05)"),
            "flatten" => (Brush::Flatten, "flatten(foot, at: foot.bottom, r: 0.3, by: 0.05)"),
            "pinch" => (Brush::Pinch, "pinch(head, from: head.local(-0.4, 0.5, 0.9), to: head.local(0.4, 0.5, 0.9), r: 0.08, by: 0.03)"),
            "layer" => (Brush::Layer, "layer(shell, from: shell.local(-0.5, 0.2, 0.9), to: shell.local(0.5, 0.2, 0.9), r: 0.15, by: 0.02)"),
            _ => (Brush::Crease, "crease(head, from: head.local(-0.3, -0.4, 1), to: head.local(0.3, -0.4, 1), r: 0.05, by: 0.02)"),
        };
        let (at, from, to) = (args.take("at"), args.take("from"), args.take("to"));
        let spline = args.take("spline");
        let (r, by) = (args.take("r"), args.take("by"));
        let both = args.take_word(BOTH);
        let within = args.take("within");
        self.finish(
            args,
            &["at", "from", "to", "spline", "r", "by", "within"],
            def,
        );
        let shape = self.only_shape(args, expr, example, def);
        let mask = self.mask(within, def);

        let ends = match (at, from, to, spline) {
            (Some(at), None, None, None) => self.point(at, def).map(|p| vec![p]),
            (None, Some(from), Some(to), None) if brush != Brush::Flatten => {
                let (from, to) = (self.point(from, def), self.point(to, def));
                from.zip(to).map(|(from, to)| vec![from, to])
            }
            (None, None, None, Some(spline)) if brush != Brush::Flatten => {
                self.stroke_points(spline, kind, def)
            }
            _ => {
                let message = if brush == Brush::Flatten {
                    "`flatten` needs `at` (the middle of the flat area): it is a dab only, with no stroke".to_string()
                } else {
                    format!("`{kind}` needs one of: `at` (a dab), `from` and `to` (a straight stroke), `spline[...]` (a curved one)")
                };
                self.error(
                    def,
                    &function.span,
                    Diagnostic::error(message).help(format!("example: {example}")),
                );
                None
            }
        };
        let radius = match r {
            Some(value) => self.positive_number(value, "the radius `r` of the brush", def),
            None => {
                self.error(
                    def,
                    &function.span,
                    Diagnostic::error(format!(
                        "`{kind}` needs `r` (how far from the stroke the brush reaches)"
                    ))
                    .help(format!("example: {example}")),
                );
                None
            }
        };
        let amount = match by {
            Some(value) => self.number(value, def).map(|n| Some((n, value))),
            None => Some(None),
        };
        let (shape, through, mut radius, amount) = (shape?, ends?, radius?, amount?);
        let mask = mask?;
        let reach = shape.frame.bounds.size().max_element();
        // How far the surface may move, as a share of the radius: the edge of
        // a band is steep, so it gets half of what the others get.
        let most = if brush == Brush::Layer { 0.2 } else { 0.4 };
        let amount = match amount {
            None if brush == Brush::Layer => 0.15 * radius,
            None => 0.25 * radius,
            Some((amount, value)) => {
                let problem = if amount == 0.0 {
                    Some((
                        "`by` cannot be zero: the brush would change nothing".to_string(),
                        format!("leave `by` out to move the surface by a quarter of `r`, or write `by: {:.3}`", 0.25 * radius),
                    ))
                } else if amount < 0.0 && brush != Brush::Inflate && brush != Brush::Layer {
                    // What the brush does already has a direction: say which,
                    // and which brush goes the other way.
                    let (does, other) = match brush {
                        Brush::Crease => ("already sinks the surface", "; for a ridge use `pinch`"),
                        Brush::Pinch => ("raises the surface", "; for a groove use `crease`"),
                        _ => ("presses the surface in", ""),
                    };
                    Some((
                        format!("`by` cannot be negative for `{kind}` ({amount})"),
                        format!("`{kind}` {does}: write `by: {}`{other}", -amount),
                    ))
                } else if amount.abs() > 0.15 * reach {
                    Some((
                        format!("moving the surface by {amount} is too much for a shape {reach:.2} across"),
                        format!("use `by: {:.3}` at most; for more, `blend` or `carve` a shape of its own", 0.15 * reach),
                    ))
                } else {
                    None
                };
                if let Some((message, help)) = problem {
                    self.error(def, &value.span, Diagnostic::error(message).help(help));
                    return None;
                }
                if amount.abs() > most * radius + 1e-6 {
                    // Steeper than this the surface would fold: the brush is
                    // made as wide as its depth needs, and says so.
                    let wide = amount.abs() / most;
                    self.warn(
                        def,
                        &value.span,
                        Diagnostic::warning(format!(
                            "the brush was widened from `r: {radius}` to `r: {wide:.3}`: it cannot move the surface by more than {most} of its radius"
                        ))
                        .help(format!(
                            "to keep it {radius} wide, use `by: {:.3}` at most",
                            most * radius
                        )),
                    );
                    radius = wide;
                }
                amount
            }
        };

        // The stroke follows the surface: every point of it is moved to the
        // closest place on the shape.
        let program = Program::compile(&shape.node);
        let size = shape.frame.bounds.size().max_element().max(1e-6);
        let eps = size * 1e-3;
        let walk = |program: &Program, start: Vec3A| {
            let mut q = start;
            for _ in 0..64 {
                let d = program.eval(q);
                if d.abs() < eps * 0.05 {
                    break;
                }
                q -= program.normal(q, eps) * (d * program.step_scale());
            }
            q
        };
        // The bottom of an earlier groove has no single normal, so a walk that
        // ends there may never settle. The shape below the brushes is smooth:
        // start from its surface, and stay there when the last bit fails.
        let mut below = &shape.node;
        while let Node::Brush { a, .. } | Node::Noise { a, .. } = below {
            below = a;
        }
        let smooth = Program::compile(below);
        let reach = 0.25 * radius + program.moved();
        let snap = |p: Vec3| {
            let start = walk(&smooth, Vec3A::from(p));
            let end = walk(&program, start);
            if program.eval(end).abs() < program.eval(start).abs() {
                end
            } else {
                start
            }
        };
        // The line the hand follows: straight between two points, a smooth
        // curve through more.
        let line: Vec<Vec3> = if through.len() > 2 {
            let curve = spline::sample(&through, &[1.0]);
            curve.into_iter().map(|(p, _)| p).collect()
        } else {
            through.clone()
        };
        let mut along = vec![0.0f32];
        for pair in line.windows(2) {
            along.push(along[along.len() - 1] + pair[0].distance(pair[1]));
        }
        let length = along[along.len() - 1];
        let points: Vec<Vec3A> = if length <= 0.0 {
            vec![snap(line[0])]
        } else {
            // Short pieces: a bend between two of them shows as a mark.
            let most = if through.len() > 2 { 64 } else { 40 };
            let pieces = ((length / (0.4 * radius)).ceil() as usize).clamp(1, most);
            let mut at = 0;
            (0..=pieces)
                .map(|i| {
                    let target = length * i as f32 / pieces as f32;
                    while at + 2 < along.len() && along[at + 1] < target {
                        at += 1;
                    }
                    let span = (along[at + 1] - along[at]).max(1e-12);
                    let t = ((target - along[at]) / span).clamp(0.0, 1.0);
                    snap(line[at].lerp(line[at + 1], t))
                })
                .collect()
        };
        // A stroke ends like a line drawn with a lifted hand, not cut off.
        let fade = radius.min(0.2 * length);
        let mirrored = |p: &Vec3A| Vec3A::new(-p.x, p.y, p.z);
        if both {
            let side = through[0].x.signum();
            let one_side = through
                .iter()
                .all(|p| p.x * side > 1e-4 * reach.max(radius));
            let same = points
                .iter()
                .all(|p| program.eval(mirrored(p)).abs() <= reach);
            if !one_side || !same {
                let (message, help) = if one_side {
                    (
                        "`both_sides` needs a shape that is the same on the two sides, and this one is not there",
                        "apply the brush a second time, with points of the other side",
                    )
                } else {
                    (
                        "`both_sides` repeats a brush on the other side, and this one is on the middle or crosses it",
                        "leave `both_sides` out: one stroke across the middle is already on the two sides",
                    )
                };
                self.error(def, &expr.span, Diagnostic::error(message).help(help));
                return None;
            }
        }
        if points.iter().any(|p| program.eval(*p).abs() > reach) {
            self.error(
                def,
                &expr.span,
                Diagnostic::error("the brush does not reach the surface of the shape").help(
                    "anchor the stroke to the part it works on, such as `head.front` or `head.local(0.3, 0.2, 1)`",
                ),
            );
            return None;
        }
        let normal = program.normal(points[0], eps);
        // Outside its mask a brush is gone half a radius away.
        let soft = 0.5 * radius;
        if let (Some(mask), Some(value)) = (&mask, within) {
            let inside = Program::compile(mask);
            if points.iter().all(|p| inside.eval(*p) > amount.abs() + soft) {
                self.error(
                    def,
                    &value.span,
                    Diagnostic::error("the brush is nowhere inside the shape given to `within`")
                        .help("`within` keeps a brush inside a shape: name the part the stroke is on, or leave `within` out"),
                );
                return None;
            }
        }
        let stroke = |on: Node, points: &[Vec3A], normal: Vec3A, mask: Option<Node>| {
            let points = points.iter().copied().map(Vec3::from).collect();
            let node = Node::brush(on, brush, points, radius, amount, normal.into()).fading(fade);
            match mask {
                Some(mask) => node.within(mask, soft),
                None => node,
            }
        };
        let mut node = stroke(shape.node, &points, normal, mask.clone());
        if both {
            let other: Vec<Vec3A> = points.iter().map(mirrored).collect();
            node = stroke(
                node,
                &other,
                mirrored(&normal),
                mask.map(|m| m.mirrored_x()),
            );
        }
        let mut frame = shape.frame;
        frame.bounds = node.bounds();
        Some(Shape { node, frame })
    }

    /// The points of `spline[...]` in a brush: the curve its stroke follows.
    fn stroke_points(
        &mut self,
        spline: &'a Spanned<Expr>,
        kind: &str,
        def: usize,
    ) -> Option<Vec<Vec3>> {
        let example = format!(
            "{kind}(head, spline[head.surface(-0.3, -0.4, 1), head.surface(0, -0.5, 1), head.surface(0.3, -0.4, 1)], r: 0.05)"
        );
        let Expr::List(items) = &spline.node else {
            self.error(
                def,
                &spline.span,
                Diagnostic::error("`spline` is a list of points")
                    .help(format!("example: {example}")),
            );
            return None;
        };
        let points: Vec<Option<Vec3>> = items.iter().map(|item| self.point(item, def)).collect();
        let points = points.into_iter().collect::<Option<Vec<Vec3>>>()?;
        if !(2..=12).contains(&points.len()) {
            self.error(
                def,
                &spline.span,
                Diagnostic::error(format!(
                    "the `spline` of a brush needs 2 to 12 points, got {}",
                    points.len()
                ))
                .help(format!("example: {example}")),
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
        Some(points)
    }

    /// `noise`: a fine relief all over the shape.
    fn smooth(
        &mut self,
        args: &mut Args<'a>,
        expr: &'a Spanned<Expr>,
        def: usize,
    ) -> Option<Shape> {
        const EXAMPLE: &str = "smooth(head, at: head.local(0, -0.4, 1), r: 0.12)";
        let function = args.function;
        let (at, from, to) = (args.take("at"), args.take("from"), args.take("to"));
        let (r, by) = (args.take("r"), args.take("by"));
        let both = args.take_word(BOTH);
        self.finish(args, &["at", "from", "to", "r", "by"], def);
        let shape = self.only_shape(args, expr, EXAMPLE, def);
        let ends = match (at, from, to) {
            (Some(at), None, None) => self.point(at, def).map(|p| (p, p)),
            (None, Some(from), Some(to)) => self.point(from, def).zip(self.point(to, def)),
            _ => {
                self.error(
                    def,
                    &function.span,
                    Diagnostic::error(
                        "`smooth` needs `at` (one place) or `from` and `to` (along a line)",
                    )
                    .help(format!("example: {EXAMPLE}")),
                );
                None
            }
        };
        let radius = match r {
            Some(value) => self.positive_number(value, "the radius `r` of the smooth", def),
            None => {
                self.error(
                    def,
                    &function.span,
                    Diagnostic::error("`smooth` needs `r` (how far from the place it reaches)")
                        .help(format!("example: {EXAMPLE}")),
                );
                None
            }
        };
        let step = match by {
            Some(value) => self
                .positive_number(value, "`by`", def)
                .map(|n| Some((n, value))),
            None => Some(None),
        };
        let (shape, (from, to), radius, step) = (shape?, ends?, radius?, step?);
        let step = match step {
            // Wider than this the average reaches past what is smoothed and
            // eats thin parts nearby.
            Some((step, value)) if step > 0.5 * radius => {
                self.error(
                    def,
                    &value.span,
                    Diagnostic::error(format!(
                        "smoothing over {step} is too much for a place {radius} wide"
                    ))
                    .help(format!(
                        "`by` is the size of what gets smoothed away, at most half of `r`: {:.3}; for more, use a larger `r`",
                        0.5 * radius
                    )),
                );
                return None;
            }
            Some((step, _)) => step,
            None => 0.3 * radius,
        };
        if both && from.x.abs().max(to.x.abs()) < 1e-4 * radius {
            self.error(
                def,
                &expr.span,
                Diagnostic::error(
                    "`both_sides` repeats a smooth on the other side, and this one is on the middle",
                )
                .help("leave `both_sides` out: a smooth on the middle already works on the two sides"),
            );
            return None;
        }
        let mirrored = |p: Vec3| Vec3::new(-p.x, p.y, p.z);
        let mut node = Node::smooth(shape.node, from, to, radius, step);
        if both {
            node = Node::smooth(node, mirrored(from), mirrored(to), radius, step);
        }
        Some(Shape {
            node,
            frame: shape.frame,
        })
    }

    fn noise(&mut self, args: &mut Args<'a>, expr: &'a Spanned<Expr>, def: usize) -> Option<Shape> {
        const EXAMPLE: &str = "noise(rock, scale: 0.1, amp: 0.01)";
        let (scale, amp, seed) = (args.take("scale"), args.take("amp"), args.take("seed"));
        let (pattern, along) = (args.take("pattern"), args.take("along"));
        let within = args.take("within");
        self.finish(
            args,
            &["scale", "amp", "seed", "pattern", "along", "within"],
            def,
        );
        let shape = self.only_shape(args, expr, EXAMPLE, def);
        let mask = self.mask(within, def);
        let pattern = match pattern {
            Some(value) => self.pattern(value, def),
            None => Some(Pattern::Fine),
        };
        let along = match along {
            Some(value) => {
                let direction = self.direction(value, "along", def);
                if matches!(
                    pattern,
                    Some(Pattern::Fine | Pattern::Cells | Pattern::Bumps)
                ) {
                    self.error(
                        def,
                        &value.span,
                        Diagnostic::error("`along` is the direction of `stripes` and of `scales`")
                            .help(
                                "add `pattern: stripes` or `pattern: scales`, or leave `along` out",
                            ),
                    );
                    None
                } else {
                    direction
                }
            }
            None => Some(Vec3::Y),
        };
        let scale = match scale {
            Some(value) => self.positive_number(value, "`scale`", def).map(Some),
            None => Some(None),
        };
        let amp = match amp {
            Some(value) => self.number(value, def).map(|n| Some((n, value))),
            None => Some(None),
        };
        let seed = match seed {
            Some(value) => self.number(value, def),
            None => Some(0.0),
        };
        let (shape, scale, amp, seed) = (shape?, scale?, amp?, seed?);
        let (mask, pattern, along) = (mask?, pattern?, along?);
        let scale = scale.unwrap_or(0.06 * shape.frame.bounds.size().max_element());
        // A pattern has edges, steeper than the bumps of a fine relief.
        let steepest = if pattern == Pattern::Fine { 0.5 } else { 0.3 };
        let amp = match amp {
            Some((amp, value)) if amp == 0.0 || (amp < 0.0 && pattern == Pattern::Fine) => {
                self.error(
                    def,
                    &value.span,
                    Diagnostic::error(format!("`amp` is {amp}: the relief needs a height")).help(
                        "give the height of the relief, such as `amp: 0.01`; with a `pattern`, a negative one turns it inside out",
                    ),
                );
                return None;
            }
            Some((amp, value)) if amp.abs() > steepest * scale => {
                self.error(
                    def,
                    &value.span,
                    Diagnostic::error(format!(
                        "a relief {} high with bumps {scale} wide is too steep",
                        amp.abs()
                    ))
                    .help(format!(
                        "keep `amp` under {} of `scale`: at most {:.3}",
                        if pattern == Pattern::Fine {
                            "half"
                        } else {
                            "a third"
                        },
                        steepest * scale
                    )),
                );
                return None;
            }
            Some((amp, _)) => amp,
            None => 0.12 * scale,
        };
        let node = Node::noise(shape.node, scale, amp, seed.abs().min(65_535.0) as u32)
            .patterned(pattern, along);
        // Outside its mask the relief is gone one bump away.
        let node = match mask {
            Some(mask) => node.within(mask, scale),
            None => node,
        };
        let mut frame = shape.frame;
        frame.bounds = node.bounds();
        for (extreme, (_, d)) in frame.extremes.iter_mut().zip(DIRECTIONS) {
            *extreme += d * amp.abs();
        }
        Some(Shape { node, frame })
    }

    /// What a relief draws: the name after `pattern:`.
    fn pattern(&mut self, expr: &'a Spanned<Expr>, def: usize) -> Option<Pattern> {
        let found = match &expr.node {
            Expr::Ref(name) => match name.as_str() {
                "fine" => Some(Pattern::Fine),
                "cells" => Some(Pattern::Cells),
                "bumps" => Some(Pattern::Bumps),
                "stripes" => Some(Pattern::Stripes),
                "scales" => Some(Pattern::Scales),
                _ => None,
            },
            _ => None,
        };
        if found.is_none() {
            self.error(
                def,
                &expr.span,
                Diagnostic::error("`pattern` is one of cells, bumps, stripes, scales")
                    .help("write it as a name, such as `pattern: cells`"),
            );
        }
        found
    }

    /// The single shape a deformation works on.
    fn only_shape(
        &mut self,
        args: &Args<'a>,
        expr: &Spanned<Expr>,
        example: &str,
        def: usize,
    ) -> Option<Shape> {
        if args.positional.len() != 1 {
            self.error(
                def,
                &expr.span,
                Diagnostic::error(format!(
                    "`{}` takes one shape, got {}",
                    args.function.node,
                    args.positional.len()
                ))
                .help(format!("example: {example}")),
            );
            return None;
        }
        self.shape(args.positional[0], def)
    }

    /// A direction given as a point: any length but zero.
    fn direction(&mut self, expr: &'a Spanned<Expr>, name: &str, def: usize) -> Option<Vec3> {
        let direction = self.point(expr, def)?;
        if direction.length() > 1e-6 {
            return Some(direction.normalize());
        }
        self.error(
            def,
            &expr.span,
            Diagnostic::error(format!("`{name}` cannot be zero")).help(
                "use a direction: up, down, left, right, front, back, or a point such as (1, 1, 0)",
            ),
        );
        None
    }

    /// A scale of `taper`: how wide the section gets, 1 being as it is.
    fn scale(&mut self, expr: &'a Spanned<Expr>, def: usize) -> Option<f32> {
        let scale = self.number(expr, def)?;
        if (0.05..=20.0).contains(&scale) {
            return Some(scale);
        }
        self.error(
            def,
            &expr.span,
            Diagnostic::error(format!("a scale of {scale} is out of range")).help(
                "the scale goes from 0.05 to 20: 1 keeps the width, 0.5 halves it, 2 doubles it",
            ),
        );
        None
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
                if let Expr::List(_) = value.node {
                    let function = &args.function.node;
                    self.error(
                        def,
                        &value.span,
                        Diagnostic::error("only `blend` takes a `k` for each point")
                            .help(format!("give `{function}` one number: `k: 0.03`")),
                    );
                    return None;
                }
                let k = self.number(value, def)?;
                self.not_negative(k, value, def).map(Some)
            }
            None => Some(None),
        }
    }

    /// `blend(a, b, k[(point, k), ...])`: a fillet that changes around the
    /// junction.
    fn blend_points(
        &mut self,
        args: &mut Args<'a>,
        expr: &'a Spanned<Expr>,
        list: &'a Spanned<Expr>,
        inward: bool,
        def: usize,
    ) -> Option<Shape> {
        const EXAMPLE: &str = "blend(wall, drop, k[(drop.top, 0.5), (drop.bottom, 0.05)])";
        let spot = args.take("at").or(args.take("r"));
        if let Some(extra) = spot {
            self.error(
                def,
                &extra.span,
                Diagnostic::error(
                    "`k[...]` already says where the junction is soft, so `at` and `r` do not go with it",
                )
                .help("drop `at` and `r`, or give a single `k`"),
            );
        }
        self.finish(args, &["k", "at", "r"], def);
        let points = self.fillet_points(list, EXAMPLE, def).map(|mut points| {
            if inward {
                points.iter_mut().for_each(|p| p.1 = -p.1.abs());
            }
            points
        });
        let shapes = self.shapes(args, expr, EXAMPLE, def);
        let (points, shapes) = (points?, shapes?);
        if spot.is_some() {
            return None;
        }

        let pairs = || (0..points.len()).flat_map(|i| (0..i).map(move |j| (j, i)));
        let apart = |(i, j): (usize, usize)| points[i].0.distance(points[j].0);
        let widest = pairs().map(apart).fold(0.0, f32::max);
        let items = match &list.node {
            Expr::List(items) => items,
            _ => return None,
        };
        if let Some((_, second)) = pairs().find(|pair| apart(*pair) <= 1e-4 * widest) {
            self.error(
                def,
                &items[second].span,
                Diagnostic::error("two points of `k[...]` are in the same place")
                    .help("give one `k` for each place"),
            );
            return None;
        }

        let mut near = vec![false; points.len()];
        let mut steep = false;
        let mut cut = None;
        let mut thin = f32::MAX;
        let mut shapes = shapes.into_iter();
        let first = shapes.next()?;
        let joined = shapes.fold(first, |a, b| {
            thin = thin.min(thinnest(&a, &b));
            let fields = [Program::compile(&a.node), Program::compile(&b.node)];
            for (near, (p, _)) in near.iter_mut().zip(&points) {
                *near |= fields.iter().all(|f| f.eval((*p).into()).abs() <= widest);
            }
            let points = on_both_sides(&fields, &points, widest);
            // Past this the surface of the field has no safe step for a ray.
            steep |= fillet_fade(&points) > 1.0;
            if points.iter().any(|p| p.1 < 0.0) {
                note_apart(&mut cut, &fields, 0.0, &Soft::Points(points.clone()));
            }
            let node = Node::blend_points(a.node, b.node, points);
            let frame = a.frame.union(&b.frame, node.bounds());
            Shape { node, frame }
        });
        if steep {
            let slope = |(i, j): (usize, usize)| (points[i].1 - points[j].1).abs() / apart((i, j));
            let (i, j) = pairs().max_by(|a, b| slope(*a).total_cmp(&slope(*b)))?;
            let short = |v: f32| (v * 1000.0).round() / 1000.0;
            let side = |k: f32| {
                let way = if k < 0.0 { " inward" } else { "" };
                format!("{}{way}", short(k.abs()))
            };
            self.error(
                def,
                &items[j].span,
                Diagnostic::error(format!(
                    "the fillet goes from {} to {} in too short a distance ({})",
                    side(points[i].1),
                    side(points[j].1),
                    short(apart((i, j)))
                ))
                .help("move those two points apart, or bring their `k` closer"),
            );
            return None;
        }
        let size = |i: usize| points[i].1.abs();
        let widest = (0..points.len()).max_by(|i, j| size(*i).total_cmp(&size(*j)))?;
        if let Some(deep) = cut {
            let deepest = (0..points.len()).min_by(|i, j| points[*i].1.total_cmp(&points[*j].1))?;
            self.warn_of_apart(deep, &items[deepest].span, def);
        } else {
            let inward = points[widest].1 < 0.0;
            self.warn_of_wide_fillet(size(widest), inward, thin, &items[widest].span, def);
        }
        for (item, near) in items.iter().zip(near) {
            if !near {
                self.warn(
                    def,
                    &item.span,
                    Diagnostic::warning(
                        "a point of `k[...]` is far from where the parts meet, so its fillet hardly shows",
                    )
                    .help("put the points on the edge of the junction, such as `drop.top`"),
                );
            }
        }
        Some(joined)
    }

    /// A curve turned inward has cut two parts apart, or they never met: they
    /// overlap by `deep` before the cut.
    fn warn_of_apart(&mut self, deep: f32, span: &Span, def: usize) {
        let warning = if deep <= 0.0 {
            Diagnostic::warning("the parts do not overlap, so they stay apart")
                .help("move them into each other before turning their junction inward")
        } else {
            // A groove takes off a sixth of its width.
            let digits = 10f32.powi(1 - deep.log10().round() as i32);
            let most = (5.5 * deep * digits + 0.01).floor() / digits;
            Diagnostic::warning("the `inward` curve cuts the parts apart: they no longer touch")
                .help(format!(
                    "look at the result: is that what you want? If so, leave it. To keep them joined, use a `k` of {most} or less there, or push the parts deeper into each other"
                ))
        };
        self.warn(def, span, warning);
    }

    /// A fillet much wider than the parts swells them into one mass, without
    /// any limit, or eats them when it is turned inward. `thin` is the radius
    /// of the thinnest part.
    fn warn_of_wide_fillet(&mut self, k: f32, inward: bool, thin: f32, span: &Span, def: usize) {
        if k <= WIDE_FILLET * thin * 1.001 {
            return;
        }
        let short = |v: f32| {
            format!("{v:.3}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        };
        self.warn(
            def,
            span,
            Diagnostic::warning(format!(
                "a fillet of {} is too wide for these parts (the thinnest is {} thick): {}",
                short(k),
                short(2.0 * thin),
                if inward {
                    "it eats them away"
                } else {
                    "they swell into one mass"
                }
            ))
            .help(format!(
                "for a long curve, `k` from {} to {} is enough",
                short(thin),
                short(2.0 * thin)
            )),
        );
    }

    /// The items of `k[(point, k), ...]`.
    fn fillet_points(
        &mut self,
        list: &'a Spanned<Expr>,
        example: &str,
        def: usize,
    ) -> Option<Vec<(Vec3, f32)>> {
        let Expr::List(items) = &list.node else {
            return None;
        };
        let help = match items.len() {
            0 | 1 => Some((
                "needs",
                "for one fillet all around use `k: 0.1`; for one soft place, `k: 0.1, at: arm.start, r: 0.3`",
            )),
            2..=8 => None,
            _ => Some((
                "takes",
                "keep the points where the fillet changes; it is even between them",
            )),
        };
        if let Some((verb, help)) = help {
            self.error(
                def,
                &list.span,
                Diagnostic::error(format!(
                    "`k[...]` {verb} 2 to 8 points, got {}",
                    items.len()
                ))
                .help(help),
            );
            return None;
        }
        let points: Vec<Option<(Vec3, f32)>> = items
            .iter()
            .map(|item| match &item.node {
                Expr::Tuple(pair)
                    if pair.len() == 2 || (pair.len() == 3 && is_inward(&pair[2])) =>
                {
                    let point = self.point(&pair[0], def);
                    let k = self
                        .number(&pair[1], def)
                        .and_then(|k| self.not_negative(k, &pair[1], def))
                        .map(|k| if pair.len() == 3 { -k } else { k });
                    point.zip(k)
                }
                _ => {
                    self.error(
                        def,
                        &item.span,
                        Diagnostic::error("each item of `k[...]` is a point and its fillet")
                            .help(format!("example: {example}")),
                    );
                    None
                }
            })
            .collect();
        points.into_iter().collect()
    }

    /// `at` and `r` of a `blend` that is smooth in one place only.
    fn spot(&mut self, args: &mut Args<'a>, def: usize) -> Option<Option<(Vec3, f32)>> {
        match (args.take("at"), args.take("r")) {
            (None, None) => Some(None),
            (Some(at), Some(r)) => {
                let at = self.point(at, def);
                let r = self.positive_number(r, "the radius `r` of the soft spot", def);
                at.zip(r).map(Some)
            }
            (at, _) => {
                let (has, misses) = if at.is_some() {
                    ("at", "`r` (how far from `at` the junction is smooth)")
                } else {
                    ("r", "`at` (where the junction is smooth)")
                };
                let function = args.function;
                self.error(
                    def,
                    &function.span,
                    Diagnostic::error(format!("`blend` with `{has}` also needs {misses}"))
                        .help("example: blend(body, arm, k: 0.05, at: arm.start, r: 0.2)"),
                );
                None
            }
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
                .help("`k` is the size of the curve: `k: 0` is a hard junction, and `k: 0.1, inward` turns the curve into the parts"),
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

    /// `size[rx, ry, rz]`, or one number for the three: the radii of an
    /// ellipsoid, the half-sizes of a box.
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
                        "`size` has three values, found {}",
                        items.len()
                    ))
                    .help("write it as size[x, y, z]: half the width, half the height and half the depth"),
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
                        Diagnostic::error("`size` has three values, found a shape"),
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
            Diagnostic::error("the three values of `size` must be greater than zero"),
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

/// The place of the surface of a shape that is closest to `from`, moved `out`
/// along the normal there. Walks down the field, so it lands on what is
/// nearest, whatever the shape was built from.
fn on_surface(node: &Node, from: Vec3, out: f32) -> Option<Vec3> {
    let program = Program::compile(node);
    let size = node.bounds().size().max_element().max(1e-6);
    let eps = size * 1e-3;
    let mut q = Vec3A::from(from);
    let mut d = program.eval(q);
    for _ in 0..96 {
        if d.abs() < eps * 0.05 {
            break;
        }
        q -= program.normal(q, eps) * (d * program.step_scale());
        d = program.eval(q);
    }
    // A brush or a relief can leave the walk a little off: that much is fine.
    (d.abs() < eps * 2.0 + program.moved()).then(|| Vec3::from(q + program.normal(q, eps) * out))
}

/// The copies of a line turned about an axis, each a little different.
struct Fan {
    count: usize,
    /// A point of the axis.
    around: Vec3,
    /// Its direction, of length one.
    axis: Vec3,
    /// From the first copy to the last, in radians; a whole turn is a ring.
    spread: f32,
    /// How much the copies differ, 0 to 1.
    vary: f32,
    seed: u32,
    /// The line the copies start on, when they are set in a row and not
    /// turned about `around`.
    row: Option<Row>,
}

/// A line that copies start on, one after another.
struct Row {
    /// Points close together, and how far along the line each is.
    line: Vec<(Vec3, f32)>,
    /// The direction every copy keeps: a copy turns about it to follow the
    /// line, and the two sides of the line are the two sides of the plane
    /// through it and the line.
    axis: Vec3,
    /// The way the line goes, across `axis`, where the line as written
    /// starts: the copy there is the line as written.
    ahead: Vec3,
    /// Whether the copies go to one side and the other in turn.
    both: bool,
}

impl Row {
    /// `None` when the line runs along `axis` all the way.
    fn new(points: Vec<Vec3>, axis: Vec3, both: bool) -> Option<Self> {
        Self::from(points, axis, both, None)
    }

    /// The same row, for a line as written that starts at `start`.
    fn written_at(self, start: Vec3) -> Self {
        let points = self.line.iter().map(|(p, _)| *p).collect();
        Self::from(points, self.axis, self.both, Some(start)).expect("it was a row")
    }

    fn from(points: Vec<Vec3>, axis: Vec3, both: bool, start: Option<Vec3>) -> Option<Self> {
        let mut walked = 0.0;
        let mut line = Vec::with_capacity(points.len());
        for (i, point) in points.iter().enumerate() {
            if i > 0 {
                walked += (*point - points[i - 1]).length();
            }
            line.push((*point, walked));
        }
        let mut row = Row {
            line,
            axis,
            ahead: Vec3::ZERO,
            both,
        };
        let last = row.line.len() - 2;
        let nearest = start.map_or(0, |start| {
            (0..=last)
                .min_by(|a, b| {
                    let far = |i: &usize| row.line[*i].0.distance_squared(start);
                    far(a).total_cmp(&far(b))
                })
                .unwrap_or(0)
        });
        // The stretch there, or the closest one that does not go along `axis`.
        row.ahead = (0..=last)
            .filter_map(|i| Some((i, row.across(i)?)))
            .min_by_key(|(i, _)| i.abs_diff(nearest))?
            .1;
        Some(row)
    }

    fn length(&self) -> f32 {
        self.line.last().map_or(0.0, |(_, walked)| *walked)
    }

    /// The way the stretch `i` of the line goes, across `axis`; `None` where
    /// it goes along `axis`.
    fn across(&self, i: usize) -> Option<Vec3> {
        let way = (self.line[i + 1].0 - self.line[i].0).normalize_or_zero();
        let flat = way - self.axis * way.dot(self.axis);
        (flat.length() > 0.05).then(|| flat.normalize())
    }

    /// The point `walked` along the line, and what takes the line as
    /// written to the copy `copy` there: a turn about `axis` that follows
    /// the line, and for every other copy of a row with two sides, the
    /// other side of it.
    fn place(&self, walked: f32, copy: usize) -> (Vec3, impl Fn(Vec3) -> Vec3 + '_, bool) {
        let walked = walked.clamp(0.0, self.length());
        let last = self.line.len() - 2;
        let i = self
            .line
            .partition_point(|(_, so_far)| *so_far <= walked)
            .saturating_sub(1)
            .min(last);
        let ((a, from), (b, to)) = (self.line[i], self.line[i + 1]);
        let at = a.lerp(b, ((walked - from) / (to - from).max(1e-9)).clamp(0.0, 1.0));
        // Where the line goes along `axis`, the copies stay as the last
        // stretch that does not had them.
        let ahead = (0..=i)
            .rev()
            .find_map(|k| self.across(k))
            .unwrap_or(self.ahead);
        let angle = self
            .axis
            .dot(self.ahead.cross(ahead))
            .atan2(self.ahead.dot(ahead));
        let other = self.both && copy % 2 == 1;
        let (axis, side) = (self.axis, self.axis.cross(ahead));
        let moved = move |v: Vec3| {
            let v = turned(v, axis, angle);
            if other {
                v - side * (2.0 * side.dot(v))
            } else {
                v
            }
        };
        (at, moved, other)
    }
}

/// `v` turned by `angle` radians about `axis`, of length one.
fn turned(v: Vec3, axis: Vec3, angle: f32) -> Vec3 {
    let (sin, cos) = angle.sin_cos();
    v * cos + axis.cross(v) * sin + axis * (axis.dot(v) * (1.0 - cos))
}

/// A number from -1 to 1 that is always the same for the same seed, copy
/// and thing it varies.
fn chance(seed: u32, copy: u32, channel: u32) -> f32 {
    let mut x = ((seed as u64) << 40 | (copy as u64) << 8 | channel as u64)
        .wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 40) as f32 / (1u64 << 23) as f32 - 1.0
}

fn is_inward(value: &Spanned<Expr>) -> bool {
    matches!(&value.node, Expr::Ref(name) if name == INWARD)
}

/// Notes how much two parts overlap when a junction turned inward leaves them
/// apart. The joint that overlaps the least is the one to tell about.
fn note_apart(apart: &mut Option<f32>, fields: &[Program; 2], k: f32, soft: &Soft) {
    let [a, b] = fields;
    if bond(a, b, k, soft) <= 0.0 {
        let deep = bond(a, b, 0.0, &Soft::Everywhere);
        *apart = Some(apart.map_or(deep, |other| other.min(deep)));
    }
}

/// Whether a shape is the same around `at` and around its mirror image, so
/// that a soft spot on one side of a mirrored pair is meant for both.
fn same_on_both_sides(field: &Program, at: Vec3, r: f32) -> bool {
    if at.x.abs() < 1e-4 * r {
        return false;
    }
    [
        Vec3::ZERO,
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ]
    .iter()
    .all(|way| {
        let p = Vec3A::from(at + *way * (0.5 * r));
        let other = Vec3A::new(-p.x, p.y, p.z);
        (field.eval(p) - field.eval(other)).abs() < 0.02 * r
    })
}

/// The points of a fillet, with their mirror images when they are all on one
/// side of a junction that is the same on both: what is said of one cheek is
/// meant for the other. Someone who wants the two sides of a symmetric shape to
/// differ gives a point on each side, and the list stays as it is.
fn on_both_sides(fields: &[Program; 2], points: &[(Vec3, f32)], widest: f32) -> Vec<(Vec3, f32)> {
    let off: Vec<(Vec3, f32)> = points
        .iter()
        .copied()
        .filter(|(p, _)| p.x.abs() > 1e-3 * widest)
        .collect();
    let one_side = off.iter().all(|p| p.0.x > 0.0) || off.iter().all(|p| p.0.x < 0.0);
    let paired = off.iter().all(|(p, _)| {
        let r = points
            .iter()
            .map(|(other, _)| other.distance(*p))
            .filter(|d| *d > 0.0)
            .fold(f32::MAX, f32::min);
        fields.iter().all(|f| same_on_both_sides(f, *p, r))
    });
    let mut all = points.to_vec();
    if one_side && paired {
        all.extend(off.iter().map(|(p, k)| (Vec3::new(-p.x, p.y, p.z), *k)));
    }
    all
}

/// Fillet used when a blend does not say its `k`: a quarter of the thinnest
/// side, so a chain of blends does not swell the model.
fn default_k(a: &Shape, b: &Shape) -> f32 {
    0.25 * thinnest(a, b)
}

/// A fillet wider than this many times the radius of the thinnest part gets a
/// warning.
const WIDE_FILLET: f32 = 4.0;

/// Half the smallest side of the two shapes: the radius of the thinnest.
fn thinnest(a: &Shape, b: &Shape) -> f32 {
    let thin = |s: &Shape| (s.frame.bounds.size() * 0.5).min_element();
    thin(a).min(thin(b))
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
