//! The Barro engine.
//!
//! Holds the scene (the named definitions kept between one `eval` and the
//! next), creates a revision per successful `eval` and publishes what happens
//! on an event channel. It knows nothing about MCP, the CLI or the viewer:
//! they all drive or listen to this same code.

use std::sync::Arc;
use std::time::Instant;

pub use barro_lang::Target;
use barro_lang::{build_with, parse, Definition, Diagnostic, Statement};
pub use barro_lang::{LoadedMesh, MeshInfo, Meshes, Placing};
use barro_sdf::{Aabb, Node, Program};
use tokio::sync::broadcast;

pub use barro_lang::{Diagnostic as EngineDiagnostic, Severity};

/// A state of the scene that evaluated without errors.
#[derive(Clone, Debug)]
pub struct Revision {
    /// 1 for the first successful eval, then 2, 3...
    pub id: u32,
    /// The whole scene as a script: sending it to an empty engine rebuilds it.
    pub scene: String,
    /// What the scene is made for: a `target` line of a script sets it.
    pub target: Target,
    /// Name of every part; a `PartId` of the program indexes this list.
    pub parts: Vec<String>,
    /// The parts no other part uses. With exactly one, it is the model.
    pub roots: Vec<String>,
    /// The compiled model; `None` when the scene has no shape.
    pub program: Option<Arc<Program>>,
    /// The parts that are a mesh made elsewhere: built on and measured
    /// against, never a piece of the model.
    pub references: Vec<String>,
    /// The references, compiled; `None` when the scene has none.
    pub reference: Option<Arc<Program>>,
    /// The model and the references together, to look at: the model alone
    /// when there is no reference.
    pub shown: Option<Arc<Program>>,
    /// The meshes the scene read.
    pub meshes: Vec<MeshInfo>,
    /// The shape of each part; `None` for numbers and points.
    pub nodes: Vec<Option<Node>>,
    /// Parts the eval that made this revision defined, redefined or removed.
    pub changed: Vec<String>,
    pub warnings: Vec<Diagnostic>,
    /// Time spent parsing, resolving and compiling, in milliseconds.
    pub eval_ms: f64,
}

impl Revision {
    /// The program to show or export: the whole model, or one named part.
    pub fn program_of(&self, part: Option<&str>) -> Result<Arc<Program>, Box<Diagnostic>> {
        match part {
            Some(name) => Ok(Arc::new(Program::compile(self.node_of(name)?))),
            None => self.program.clone().ok_or_else(|| {
                Box::new(match self.references.first() {
                    Some(name) => Diagnostic::error(
                        "the scene has a reference and no model yet",
                    )
                    .help(format!(
                        "model on it, such as `hat = sphere(at: {name}.top, r: 0.2)`: a mesh that was read is never the model"
                    )),
                    None => Diagnostic::error("the scene has no shape yet")
                        .help("define one first, such as `body = sphere(r: 0.5)`"),
                })
            }),
        }
    }

    /// The program to look at: the model with the meshes it is built on, or
    /// one named part.
    pub fn shown_of(&self, part: Option<&str>) -> Result<Arc<Program>, Box<Diagnostic>> {
        match (part, &self.shown) {
            (None, Some(shown)) => Ok(shown.clone()),
            _ => self.program_of(part),
        }
    }

    /// The meshes to measure `part`, or the whole model, against: none when
    /// the scene read none, or when the part is one of them.
    pub fn against(&self, part: Option<&str>) -> Option<&Program> {
        let itself = part.is_some_and(|part| self.references.iter().any(|name| name == part));
        self.reference.as_deref().filter(|_| !itself)
    }

    /// Where a named part is, to look at it closely: see [`Node::region`].
    pub fn region_of(&self, name: &str) -> Result<Aabb, Box<Diagnostic>> {
        Ok(self.node_of(name)?.region())
    }

    fn node_of(&self, name: &str) -> Result<&Node, Box<Diagnostic>> {
        match self.parts.iter().position(|p| p == name) {
            Some(i) => match &self.nodes[i] {
                Some(node) => Ok(node),
                None => Err(Box::new(Diagnostic::error(format!(
                    "`{name}` is a number or a point, not a shape"
                )))),
            },
            None => Err(Box::new(
                Diagnostic::error(format!("part `{name}` does not exist"))
                    .help(format!("parts: {}", self.parts.join(", "))),
            )),
        }
    }
}

/// What differs between the scenes of two revisions, by part name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// Parts whose own definition is different.
    pub redefined: Vec<String>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.redefined.is_empty()
    }

    /// From the scene of `from` to the scene of `to`.
    pub fn between(from: &Revision, to: &Revision) -> Changes {
        let definitions = |revision: &Revision| -> Vec<(String, String)> {
            parse(&revision.scene)
                .definitions()
                .iter()
                .map(|d| {
                    // Spacing and comments are not a change.
                    let text: String = d.text().split_whitespace().collect();
                    (d.name.node.clone(), text)
                })
                .collect()
        };
        let (old, new) = (definitions(from), definitions(to));
        let mut changes = Changes::default();
        for (name, text) in &new {
            match old.iter().find(|(n, _)| n == name) {
                None => changes.added.push(name.clone()),
                Some((_, before)) if before != text => changes.redefined.push(name.clone()),
                Some(_) => {}
            }
        }
        for (name, _) in &old {
            if !new.iter().any(|(n, _)| n == name) {
                changes.removed.push(name.clone());
            }
        }
        changes
    }
}

/// What the engine publishes. Listeners (the viewer) only read.
#[derive(Clone, Debug)]
pub enum Event {
    EvalStarted {
        script: String,
    },
    /// The eval was applied and created a revision.
    RevisionCreated {
        script: String,
        /// Parts the script defined or redefined.
        changed: Vec<String>,
        revision: Arc<Revision>,
    },
    /// The eval was rolled back; the scene is as it was before.
    EvalFailed {
        script: String,
        errors: Vec<Diagnostic>,
    },
}

/// Capacity of the event channel. A listener that falls further behind than
/// this loses the oldest events, never blocks the engine.
const EVENT_CAPACITY: usize = 256;

pub struct Engine {
    /// Reads the files of `mesh(...)`: whoever runs the engine gives it, as
    /// the engine itself never touches the disk.
    meshes: Option<Arc<dyn Meshes>>,
    scene: Vec<Definition>,
    target: Target,
    revisions: Vec<Arc<Revision>>,
    events: broadcast::Sender<Event>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self {
            meshes: None,
            scene: Vec::new(),
            target: Target::default(),
            revisions: Vec::new(),
            events: broadcast::channel(EVENT_CAPACITY).0,
        }
    }

    /// An engine whose scenes can read meshes made elsewhere, through
    /// `meshes`.
    pub fn with_meshes(meshes: Arc<dyn Meshes>) -> Self {
        Self {
            meshes: Some(meshes),
            ..Self::new()
        }
    }

    /// Subscribes to the events of the engine, from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// Runs a script on the current scene. A name that already exists is
    /// redefined and everything that depends on it is recomputed. All or
    /// nothing: on any error the scene does not change.
    pub fn eval(&mut self, script: &str) -> Result<Arc<Revision>, Vec<Diagnostic>> {
        let base = self.scene.clone();
        self.apply(script, base, self.target)
    }

    /// Replaces the whole scene by a script, as when a `.barro` file is
    /// opened. All or nothing, like [`Engine::eval`].
    pub fn load(&mut self, script: &str) -> Result<Arc<Revision>, Vec<Diagnostic>> {
        self.apply(script, Vec::new(), Target::default())
    }

    /// The latest revision, if any eval succeeded yet.
    pub fn current(&self) -> Option<&Arc<Revision>> {
        self.revisions.last()
    }

    pub fn revisions(&self) -> &[Arc<Revision>] {
        &self.revisions
    }

    /// The revision with this id, if it exists.
    pub fn revision(&self, id: u32) -> Result<&Arc<Revision>, Box<Diagnostic>> {
        (id as usize)
            .checked_sub(1)
            .and_then(|i| self.revisions.get(i))
            .ok_or_else(|| {
                let help = match self.revisions.len() {
                    0 => "there is no revision yet: run a script first".to_string(),
                    1 => "the only revision is 1".to_string(),
                    n => format!("revisions go from 1 to {n}"),
                };
                Box::new(Diagnostic::error(format!("revision {id} does not exist")).help(help))
            })
    }

    /// Makes the scene what it was at revision `id`. History is never
    /// rewritten: this creates a new revision with that scene, so going back
    /// can itself be undone.
    pub fn revert(&mut self, id: u32) -> Result<Arc<Revision>, Vec<Diagnostic>> {
        let scene = self.revision(id).map_err(|e| vec![*e])?.scene.clone();
        self.load(&scene)
    }

    fn apply(
        &mut self,
        script: &str,
        mut scene: Vec<Definition>,
        mut target: Target,
    ) -> Result<Arc<Revision>, Vec<Diagnostic>> {
        let started = Instant::now();
        self.publish(Event::EvalStarted {
            script: script.to_string(),
        });

        let parsed = parse(script);
        let mut changed: Vec<String> = Vec::new();
        let mut warnings = Vec::new();
        let result = if !parsed.errors.is_empty() {
            Err(parsed.errors)
        } else {
            let mut failed = Vec::new();
            for statement in parsed.statements {
                let definition = match statement {
                    Statement::Define(definition) => definition,
                    Statement::Target(line) => {
                        match Target::from_name(&line.value.node) {
                            Some(named) => target = named,
                            None => failed.push(
                                Diagnostic::error(format!(
                                    "unknown target `{}`",
                                    line.value.node
                                ))
                                .help(
                                    "write `target print` for a piece to 3D print (the default) or `target display` for a model only to be looked at",
                                )
                                .at(&line.source, line.value.span.clone()),
                            ),
                        }
                        continue;
                    }
                    Statement::Remove(removal) => {
                        let going: Vec<&str> =
                            removal.names.iter().map(|n| n.node.as_str()).collect();
                        for name in &removal.names {
                            if !scene.iter().any(|d| d.name.node == name.node) {
                                failed.push(
                                    Diagnostic::error(format!(
                                        "cannot remove `{}`: there is no such part",
                                        name.node
                                    ))
                                    .at(&removal.source, name.span.clone()),
                                );
                            } else if let Some(user) = scene.iter().find(|d| {
                                d.uses(&name.node) && !going.contains(&d.name.node.as_str())
                            }) {
                                failed.push(
                                    Diagnostic::error(format!(
                                        "cannot remove `{}`: `{}` uses it",
                                        name.node, user.name.node
                                    ))
                                    .help(format!("redefine or remove `{}` first", user.name.node))
                                    .at(&removal.source, name.span.clone()),
                                );
                            }
                        }
                        scene.retain(|d| !going.contains(&d.name.node.as_str()));
                        continue;
                    }
                };
                let name = definition.name.node.clone();
                if changed.contains(&name) {
                    warnings.push(
                        Diagnostic::warning(format!(
                            "`{name}` is defined more than once in this script; the last one wins"
                        ))
                        .part(name.clone())
                        .at(&definition.source, definition.name.span.clone()),
                    );
                } else {
                    changed.push(name.clone());
                }
                // Redefining keeps the place of the part in the scene, so its
                // id (and its colour in the viewer) does not change.
                match scene.iter_mut().find(|d| d.name.node == name) {
                    Some(existing) => *existing = definition,
                    None => scene.push(definition),
                }
            }
            if failed.is_empty() {
                build_with(&scene, self.meshes.as_deref())
            } else {
                Err(failed)
            }
        };

        match result {
            Ok(model) => {
                warnings.extend(model.warnings);
                let program = model.root.as_ref().map(|n| Arc::new(Program::compile(n)));
                let reference = model
                    .reference
                    .as_ref()
                    .map(|n| Arc::new(Program::compile(n)));
                let shown = match (&model.root, &model.reference) {
                    (Some(root), Some(reference)) => Some(Arc::new(Program::compile(
                        &Node::blend(root.clone(), reference.clone(), 0.0),
                    ))),
                    (None, Some(_)) => reference.clone(),
                    _ => program.clone(),
                };
                let revision = Arc::new(Revision {
                    id: self.revisions.len() as u32 + 1,
                    // The default is not written, so a scene that never
                    // named a target reads as it always did.
                    scene: (target != Target::default())
                        .then(|| format!("target {}", target.name()))
                        .into_iter()
                        .chain(scene.iter().map(|d| d.text().trim_end().to_string()))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    target,
                    parts: model.parts,
                    roots: model.roots,
                    program,
                    references: model.references,
                    reference,
                    shown,
                    meshes: model.meshes,
                    nodes: model.nodes,
                    changed: changed.clone(),
                    warnings,
                    eval_ms: started.elapsed().as_secs_f64() * 1000.0,
                });
                self.scene = scene;
                self.target = target;
                self.revisions.push(revision.clone());
                self.publish(Event::RevisionCreated {
                    script: script.to_string(),
                    changed,
                    revision: revision.clone(),
                });
                Ok(revision)
            }
            Err(errors) => {
                self.publish(Event::EvalFailed {
                    script: script.to_string(),
                    errors: errors.clone(),
                });
                Err(errors)
            }
        }
    }

    fn publish(&self, event: Event) {
        // Nobody listening is the normal headless case.
        let _ = self.events.send(event);
    }
}
