//! Grading: several models side by side on one page, for a person to grade.
//! Models of the same group share a row, so that what is compared stays together.
//!
//! Whoever runs the viewer puts a sheet up with [`Viewer::ask`]: the models,
//! and the grades wanted for each. The page `/grade` draws them and sends the
//! grades back, which [`Viewer::answer`] waits for. It is the only thing a
//! page can send: the scene itself stays read-only.
//!
//! A model built on a mesh that was read is drawn with that mesh, in grey,
//! as the viewer draws it: a shirt cannot be judged without the body under
//! it. The page can leave the mesh out, which changes nothing of what it
//! sends back.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use barro_core::Revision;
use serde_json::{json, Value};
use tokio::sync::{watch, OnceCell};

use crate::{frame, same_origin, Shared, Viewer};

/// Most models on one sheet.
pub const MAX_MODELS: usize = 48;
/// Most grades asked for each model.
pub const MAX_CRITERIA: usize = 8;
/// Lowest and highest grade; halves count.
pub const SCALE: (f32, f32) = (1.0, 5.0);

const MAX_NOTE: usize = 2000;

/// One grade the person gives to every model.
#[derive(Clone, Debug)]
pub struct Criterion {
    pub name: String,
    /// What the grade means, shown next to its name.
    pub description: Option<String>,
}

/// One model on the sheet.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub name: String,
    /// What it is a version of: models of one group share a row of the page.
    pub group: Option<String>,
    pub revision: Arc<Revision>,
}

/// What the person is asked to grade.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub title: Option<String>,
    pub models: Vec<Candidate>,
    pub criteria: Vec<Criterion>,
}

/// The grades of one model, in the order of the criteria of the sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Graded {
    pub name: String,
    pub group: Option<String>,
    /// `None` where the person gave no grade.
    pub grades: Vec<Option<f32>>,
    pub note: String,
}

/// What the person sent back.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub sheet: u32,
    /// In the order of the models of the sheet.
    pub models: Vec<Graded>,
    pub comment: String,
}

struct Open {
    id: u32,
    sheet: Sheet,
    /// The mesh of each model, built when a page without a GPU asks for it.
    meshes: Vec<OnceCell<Bytes>>,
}

pub(crate) struct Grading {
    /// How many sheets there were, and the one that is up.
    open: Mutex<(u32, Option<Arc<Open>>)>,
    answer: watch::Sender<Option<Arc<Answer>>>,
}

impl Grading {
    pub(crate) fn new() -> Self {
        Self {
            open: Mutex::new((0, None)),
            answer: watch::channel(None).0,
        }
    }

    /// The grids of the meshes the models of the sheet are made of.
    pub(crate) fn fields(&self) -> Vec<Arc<barro_sdf::Field>> {
        let models = self.open().map(|open| open.sheet.models.clone());
        models
            .iter()
            .flatten()
            .flat_map(|model| model.revision.fields())
            .collect()
    }

    fn open(&self) -> Option<Arc<Open>> {
        self.open.lock().unwrap().1.clone()
    }
}

impl Viewer {
    /// The page where the sheet is graded.
    pub fn grading_url(&self) -> String {
        format!("{}/grade", self.url())
    }

    /// Puts a sheet up, in place of the one before it, and returns its
    /// number. Pages that are open show it at once.
    pub fn ask(&self, sheet: Sheet) -> u32 {
        let grading = &self.shared.grading;
        let (id, title, models) = {
            let mut open = grading.open.lock().unwrap();
            open.0 += 1;
            let id = open.0;
            let meshes = sheet.models.iter().map(|_| OnceCell::new()).collect();
            let (title, models) = (sheet.title.clone(), sheet.models.len());
            open.1 = Some(Arc::new(Open { id, sheet, meshes }));
            grading.answer.send_replace(None);
            (id, title, models)
        };
        self.shared.publish(json!({
            "type": "grading",
            "sheet": id,
            "title": title,
            "models": models,
        }));
        id
    }

    /// The number of the sheet that is up.
    pub fn asked(&self) -> Option<u32> {
        self.shared.grading.open().map(|open| open.id)
    }

    /// The grades of the sheet that is up, waiting up to `wait` for the
    /// person to send them. `None` when they have not arrived.
    pub async fn answer(&self, wait: Duration) -> Option<Arc<Answer>> {
        let mut answers = self.shared.grading.answer.subscribe();
        let arrived = tokio::time::timeout(wait, answers.wait_for(Option::is_some)).await;
        match arrived {
            Ok(Ok(answer)) => answer.clone(),
            _ => None,
        }
    }
}

fn no_cache(kind: &'static str, body: impl IntoResponse) -> Response {
    (
        [
            (header::CONTENT_TYPE, kind),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
        .into_response()
}

fn answer_json(answer: &Answer) -> Value {
    json!({
        "sheet": answer.sheet,
        "comment": answer.comment,
        "models": answer.models.iter().map(|m| json!({
            "name": m.name,
            "group": m.group,
            "grades": m.grades,
            "note": m.note,
        })).collect::<Vec<_>>(),
    })
}

/// The sheet that is up, or `null`.
pub(crate) async fn sheet(State(shared): State<Arc<Shared>>) -> Response {
    let Some(open) = shared.grading.open() else {
        return no_cache("application/json", "null");
    };
    let answer = shared.grading.answer.borrow().clone();
    let body = json!({
        "session": shared.session,
        "sheet": open.id,
        "title": open.sheet.title,
        "scale": [SCALE.0, SCALE.1],
        "criteria": open.sheet.criteria.iter().map(|c| json!({
            "name": c.name,
            "description": c.description,
        })).collect::<Vec<_>>(),
        "models": open.sheet.models.iter().map(|m| {
            let mut model = json!({
                "name": m.name,
                "group": m.group,
                "parts": m.revision.parts.len(),
            });
            // A model drawn with the meshes its scene read says so, and
            // where it is itself: the page looks at the model, not at the
            // whole of what is around it.
            if let (Some(_), Some(program)) = (&m.revision.reference, &m.revision.program) {
                let bounds = program.bounds();
                model["reference"] = json!(true);
                model["box"] = json!([bounds.min.to_array(), bounds.max.to_array()]);
            }
            model
        }).collect::<Vec<_>>(),
        "answer": answer.as_deref().map(answer_json),
    });
    no_cache("application/json", body.to_string())
}

const REPLACED: &str = "this sheet is no longer the one to grade: reload the page";

/// The model `index` of the sheet `id`, if that sheet is still up.
fn candidate(shared: &Shared, id: u32, index: usize) -> Option<(Arc<Open>, Arc<Revision>)> {
    let open = shared.grading.open().filter(|open| open.id == id)?;
    let revision = open.sheet.models.get(index)?.revision.clone();
    Some((open, revision))
}

/// A model as a program, with the meshes its scene read.
pub(crate) async fn sdf(
    State(shared): State<Arc<Shared>>,
    Path((id, index)): Path<(u32, usize)>,
) -> Response {
    match candidate(&shared, id, index) {
        Some((_, revision)) => no_cache(
            "application/octet-stream",
            frame::encode_sdf(index as u32, revision.shown.as_deref()),
        ),
        None => (StatusCode::NOT_FOUND, REPLACED).into_response(),
    }
}

/// The same without those meshes, for a page that leaves them out.
pub(crate) async fn alone(
    State(shared): State<Arc<Shared>>,
    Path((id, index)): Path<(u32, usize)>,
) -> Response {
    match candidate(&shared, id, index) {
        Some((_, revision)) => no_cache(
            "application/octet-stream",
            frame::encode_sdf(index as u32, revision.program.as_deref()),
        ),
        None => (StatusCode::NOT_FOUND, REPLACED).into_response(),
    }
}

pub(crate) async fn mesh(
    State(shared): State<Arc<Shared>>,
    Path((id, index)): Path<(u32, usize)>,
) -> Response {
    let Some((open, revision)) = candidate(&shared, id, index) else {
        return (StatusCode::NOT_FOUND, REPLACED).into_response();
    };
    let resolution = shared.resolution;
    let built = open.meshes[index]
        .get_or_try_init(|| async move {
            tokio::task::spawn_blocking(move || {
                Bytes::from(crate::mesh_frame(&revision, index as u32, resolution).1)
            })
            .await
        })
        .await;
    match built {
        Ok(frame) => no_cache("application/octet-stream", frame.clone()),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

fn clipped(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_default()
        .trim()
        .chars()
        .take(MAX_NOTE)
        .collect()
}

/// Reads what the page sent against the sheet it is for.
fn read(open: &Open, body: &Value) -> Result<Answer, String> {
    if body["sheet"].as_u64() != Some(open.id as u64) {
        return Err(REPLACED.to_string());
    }
    let sent = body["models"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    if sent.len() != open.sheet.models.len() {
        return Err(format!(
            "expected the grades of {} models, got {}",
            open.sheet.models.len(),
            sent.len()
        ));
    }
    let mut models = Vec::new();
    for (model, sent) in open.sheet.models.iter().zip(sent) {
        let given = sent["grades"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        if given.len() != open.sheet.criteria.len() {
            return Err(format!(
                "`{}` needs {} grades, got {}",
                model.name,
                open.sheet.criteria.len(),
                given.len()
            ));
        }
        let mut grades = Vec::new();
        for (criterion, grade) in open.sheet.criteria.iter().zip(given) {
            grades.push(match grade {
                Value::Null => None,
                grade => {
                    let value = grade.as_f64().unwrap_or(f64::NAN) as f32;
                    let on_scale = value >= SCALE.0 && value <= SCALE.1;
                    if !on_scale || (value * 2.0).fract() != 0.0 {
                        return Err(format!(
                            "`{}` of `{}` must be from {} to {} in steps of 0.5, got {grade}",
                            criterion.name, model.name, SCALE.0, SCALE.1
                        ));
                    }
                    Some(value)
                }
            });
        }
        models.push(Graded {
            name: model.name.clone(),
            group: model.group.clone(),
            grades,
            note: clipped(&sent["note"]),
        });
    }
    Ok(Answer {
        sheet: open.id,
        models,
        comment: clipped(&body["comment"]),
    })
}

/// Takes the grades from the page. Sending again replaces what was sent.
pub(crate) async fn answer(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    // A page of another site must not grade in the person's name.
    if !same_origin(&shared, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    // Held while the answer is stored, so that it cannot land on a newer sheet.
    let open = shared.grading.open.lock().unwrap();
    let Some(sheet) = &open.1 else {
        return (StatusCode::CONFLICT, REPLACED).into_response();
    };
    match read(sheet, &body) {
        Ok(answer) => {
            shared.grading.answer.send_replace(Some(Arc::new(answer)));
            StatusCode::NO_CONTENT.into_response()
        }
        Err(why) if why == REPLACED => (StatusCode::CONFLICT, why).into_response(),
        Err(why) => (StatusCode::BAD_REQUEST, why).into_response(),
    }
}
