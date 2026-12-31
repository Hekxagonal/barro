use std::sync::Arc;
use std::time::Duration;

use barro_core::Engine;
use barro_viewer::{start, ViewerOptions};
use futures_util::StreamExt;
use serde_json::Value;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

const SCENE: &str = "a = sphere(at: (-0.4, 0, 0), r: 0.6)
b = sphere(at: (0.45, 0.1, 0), r: 0.5)
both = blend(a, b, k: 0.3)";

const OPTIONS: ViewerOptions = ViewerOptions {
    port: 0,
    resolution: 32,
};

/// What a page receives until `done` says it has seen enough. As the page
/// does, it drops by `seq` what it gets twice: a message sent while it
/// connects is also in the log it is given.
async fn listen(
    port: u16,
    mut done: impl FnMut(&[Value], &[Vec<u8>]) -> bool,
) -> (Vec<Value>, Vec<Vec<u8>>) {
    let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws"))
        .await
        .unwrap();
    let (mut texts, mut frames) = (Vec::<Value>::new(), Vec::new());
    let mut last = 0;
    while !done(&texts, &frames) {
        let message = tokio::time::timeout(Duration::from_secs(10), socket.next())
            .await
            .expect("the viewer went silent")
            .unwrap()
            .unwrap();
        match message {
            Message::Text(text) => {
                let text: Value = serde_json::from_str(text.as_str()).unwrap();
                match text["seq"].as_u64() {
                    Some(seq) if seq <= last => continue,
                    Some(seq) => last = seq,
                    None => {}
                }
                texts.push(text);
            }
            // The frames of the model as a program have their own test.
            Message::Binary(frame) if frame.starts_with(b"BARR") => frames.push(frame.to_vec()),
            _ => {}
        }
    }
    (texts, frames)
}

fn u32_at(frame: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(frame[offset..offset + 4].try_into().unwrap())
}

fn types(texts: &[Value]) -> Vec<&str> {
    texts.iter().map(|m| m["type"].as_str().unwrap()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn page_that_connects_late_gets_the_log_and_the_mesh() {
    let mut engine = Engine::new();
    let viewer = start(engine.subscribe(), OPTIONS).await.unwrap();
    engine.eval(SCENE).unwrap();
    // Let the mesh be built with no page connected.
    tokio::time::sleep(Duration::from_millis(500)).await;

    // The measures come when they are taken, after the mesh: a page waits
    // for them as long as it takes.
    let (texts, frames) = listen(viewer.addr.port(), |texts, frames| {
        !frames.is_empty() && types(texts).contains(&"inspect")
    })
    .await;
    assert_eq!(
        types(&texts),
        ["hello", "eval_started", "revision", "mesh", "inspect"]
    );
    let report = &texts[4]["report"];
    assert_eq!(report["pieces"].as_array().unwrap().len(), 1);
    assert!(report["issues"][0].as_str().unwrap().contains("flat_base"));
    let mesh = &texts[3];
    assert_eq!(mesh["rev"], 1);
    let names: Vec<&str> = mesh["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["a", "b"], "only the parts that show on the surface");

    let frame = &frames[0];
    assert_eq!(&frame[..4], b"BARR");
    assert_eq!(u32_at(frame, 4), 1);
    let (vertices, indices) = (u32_at(frame, 8) as usize, u32_at(frame, 12) as usize);
    assert!(vertices > 100 && indices % 3 == 0);
    assert_eq!(frame.len(), 16 + vertices * 32 + indices * 4);
    assert_eq!(mesh["triangles"], indices / 3);
    assert_eq!(mesh["bytes"], frame.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn connected_page_follows_evals_and_errors() {
    let mut engine = Engine::new();
    let viewer = start(engine.subscribe(), OPTIONS).await.unwrap();
    let port = viewer.addr.port();
    // The page says how many revisions it has the measures of. A revision
    // that arrives while another is measured takes its place, so each eval
    // waits for the measures of the one before, however long they take.
    let (seen, mut measured) = tokio::sync::watch::channel(0);
    let page = tokio::spawn(listen(port, move |texts, frames| {
        let inspects = types(texts).iter().filter(|t| **t == "inspect").count();
        seen.send_replace(inspects);
        frames.len() == 2 && types(texts).contains(&"error")
    }));
    tokio::time::sleep(Duration::from_millis(200)).await;

    engine.eval(SCENE).unwrap();
    measured.wait_for(|inspects| *inspects == 1).await.unwrap();
    engine
        .eval("b = sphere(at: (0.45, 0.1, 0), r: 0.9)")
        .unwrap();
    measured.wait_for(|inspects| *inspects == 2).await.unwrap();
    engine.eval("c = blend(both, nope)").unwrap_err();

    let (texts, frames) = page.await.unwrap();
    assert_eq!(
        types(&texts),
        [
            "hello",
            "eval_started",
            "revision",
            "mesh",
            "inspect",
            "eval_started",
            "revision",
            "mesh",
            "inspect",
            "eval_started",
            "error"
        ]
    );
    assert_eq!((u32_at(&frames[0], 4), u32_at(&frames[1], 4)), (1, 2));
    let error = &texts[10]["errors"][0];
    assert_eq!(error["message"], "part `nope` does not exist");
    assert_eq!(
        (error["line"].as_u64(), error["part"].as_str()),
        (Some(1), Some("c"))
    );
    let seqs: Vec<u64> = texts[1..]
        .iter()
        .map(|m| m["seq"].as_u64().unwrap())
        .collect();
    assert!(seqs.windows(2).all(|w| w[0] < w[1]));
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_newest_revision_is_meshed_after_a_burst() {
    let mut engine = Engine::new();
    let viewer = start(
        engine.subscribe(),
        ViewerOptions {
            port: 0,
            resolution: 160,
        },
    )
    .await
    .unwrap();
    for i in 1..=30 {
        engine
            .eval(&format!(
                "a = sphere(r: {})\nb = sphere(at: (1, 0, 0), r: 0.5)\nc = blend(a, b)",
                i as f32 * 0.1
            ))
            .unwrap();
    }
    tokio::time::sleep(Duration::from_millis(2500)).await;
    // The page ends on the last revision. One that connects while that
    // mesh is still being built is given an earlier one first.
    let (texts, _) = listen(viewer.addr.port(), |_, frames| {
        frames.last().is_some_and(|frame| u32_at(frame, 4) == 30)
    })
    .await;
    let meshes = types(&texts).iter().filter(|t| **t == "mesh").count();
    assert!(
        meshes < 30,
        "intermediate revisions are skipped, got {meshes} meshes"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn serves_the_page_and_refuses_other_origins() {
    let engine = Engine::new();
    let viewer = start(engine.subscribe(), OPTIONS).await.unwrap();
    let port = viewer.addr.port();

    let mut request = format!("ws://127.0.0.1:{port}/ws")
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("Origin", "https://example.com".parse().unwrap());
    assert!(tokio_tungstenite::connect_async(request).await.is_err());

    let mut request = format!("ws://127.0.0.1:{port}/ws")
        .into_client_request()
        .unwrap();
    request.headers_mut().insert(
        "Origin",
        format!("http://localhost:{port}").parse().unwrap(),
    );
    assert!(tokio_tungstenite::connect_async(request).await.is_ok());

    for (path, needle) in [
        ("/", "<title>Barro</title>"),
        ("/app.js", "OrbitControls"),
        ("/sdf.js", "createRenderer"),
        ("/sdf.wgsl", "@fragment"),
        ("/vendor/three.module.min.js", "three.core.min.js"),
    ] {
        let body = http_get(port, path).await;
        assert!(
            body.starts_with("HTTP/1.1 200"),
            "{path}: {}",
            &body[..body.len().min(80)]
        );
        assert!(body.contains(needle), "{path}");
    }
    assert!(http_get(port, "/nope.js").await.starts_with("HTTP/1.1 404"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_model_goes_out_as_a_program_before_its_mesh() {
    let mut engine = Engine::new();
    let viewer = start(
        engine.subscribe(),
        ViewerOptions {
            port: 0,
            resolution: 160,
        },
    )
    .await
    .unwrap();
    let port = viewer.addr.port();
    let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws"))
        .await
        .unwrap();
    engine
        .eval(&format!(
            "{SCENE}\nrough = noise(both, scale: 0.2, amp: 0.02)"
        ))
        .unwrap();
    let mut binaries = Vec::new();
    while binaries.len() < 2 {
        let message = tokio::time::timeout(Duration::from_secs(10), socket.next())
            .await
            .expect("the viewer went silent")
            .unwrap()
            .unwrap();
        if let Message::Binary(frame) = message {
            binaries.push(frame.to_vec());
        }
    }
    let frame = &binaries[0];
    assert_eq!(&frame[..4], b"BSDF", "the program comes first");
    assert_eq!(&binaries[1][..4], b"BARR");
    assert_eq!(u32_at(frame, 4), 1);
    let (ops, records) = (u32_at(frame, 8) as usize, u32_at(frame, 12) as usize);
    // Two spheres, their blend and the relief.
    assert_eq!((ops, records), (4, 0));
    assert_eq!(frame.len(), 64 + ops * 64 + records * 48);
    let f32_at = |offset: usize| f32::from_le_bytes(frame[offset..offset + 4].try_into().unwrap());
    assert!(
        f32_at(16) < -0.99 && f32_at(28) > 0.94,
        "the box of the model"
    );
    assert_eq!(f32_at(40), 1.0, "nothing stretches space");
    assert!(
        (f32_at(44) - 0.02).abs() < 1e-6,
        "the relief moves the surface"
    );
    assert_eq!(
        f32_at(64 + 3 * 64),
        16.0,
        "the last instruction is the relief"
    );

    let body = http_get(port, "/sdf/1").await;
    assert!(body.starts_with("HTTP/1.1 200") && body.contains("BSDF"));
    assert!(http_get(port, "/sdf/9").await.starts_with("HTTP/1.1 404"));
}

async fn http_get(port: u16, path: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    stream
        .write_all(
            format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .await
        .unwrap();
    let mut body = Vec::new();
    stream.read_to_end(&mut body).await.unwrap();
    String::from_utf8_lossy(&body).into_owned()
}

async fn http_post(port: u16, path: &str, origin: &str, body: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nOrigin: {origin}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).await.unwrap();
    String::from_utf8_lossy(&answer).into_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn models_put_up_for_grading_come_back_with_the_grades_of_the_page() {
    use barro_viewer::grading::{Candidate, Criterion, Sheet};

    let engine = Engine::new();
    let viewer = start(engine.subscribe(), OPTIONS).await.unwrap();
    let port = viewer.addr.port();
    let origin = format!("http://localhost:{port}");

    let page = http_get(port, "/grade").await;
    assert!(page.starts_with("HTTP/1.1 200") && page.contains("/grade.js"));
    assert!(http_get(port, "/grade/sheet").await.ends_with("null"));
    assert_eq!(viewer.asked(), None);

    let sheet = |scenes: &[(&str, &str)]| Sheet {
        title: Some("Two balls".to_string()),
        models: scenes
            .iter()
            .map(|(name, scene)| Candidate {
                name: name.to_string(),
                group: Some("balls".to_string()),
                revision: Engine::new().load(scene).unwrap(),
            })
            .collect(),
        criteria: vec![
            Criterion {
                name: "shape".to_string(),
                description: Some("how round it is".to_string()),
            },
            Criterion {
                name: "finish".to_string(),
                description: None,
            },
        ],
    };
    let id = viewer.ask(sheet(&[("small", "a = sphere(r: 0.3)"), ("joined", SCENE)]));
    assert_eq!(viewer.asked(), Some(id));

    // The page learns of it, reads what to show and gets each model both ways.
    let (texts, _) = listen(port, |texts, _| types(texts).contains(&"grading")).await;
    assert_eq!(texts.last().unwrap()["models"], 2);
    let body = http_get(port, "/grade/sheet").await;
    let json: Value = serde_json::from_str(&body[body.find('{').unwrap()..]).unwrap();
    assert_eq!(json["sheet"], id);
    assert_eq!(json["models"][1]["name"], "joined");
    assert_eq!(json["models"][1]["group"], "balls");
    assert_eq!(json["criteria"][0]["description"], "how round it is");
    assert!(json["answer"].is_null());
    let program = http_get(port, &format!("/grade/sdf/{id}/1")).await;
    assert!(program.starts_with("HTTP/1.1 200") && program.contains("BSDF"));
    let mesh = http_get(port, &format!("/grade/mesh/{id}/0")).await;
    assert!(mesh.starts_with("HTTP/1.1 200") && mesh.contains("BARR"));
    let missing = http_get(port, &format!("/grade/sdf/{id}/2")).await;
    assert!(missing.starts_with("HTTP/1.1 404"));

    // Nothing sent yet; then what does not fit the sheet is refused.
    assert_eq!(viewer.answer(Duration::from_millis(50)).await, None);
    let grades = |sheet: u32, first: &str| {
        format!(
            r#"{{"sheet":{sheet},"comment":" both fine ","models":[{{"grades":[{first},null],"note":"too small"}},{{"grades":[3.5,2],"note":""}}]}}"#
        )
    };
    let elsewhere = http_post(
        port,
        "/grade/answer",
        "https://example.com",
        &grades(id, "4"),
    )
    .await;
    assert!(elsewhere.starts_with("HTTP/1.1 403"), "{elsewhere}");
    let off_scale = http_post(port, "/grade/answer", &origin, &grades(id, "7")).await;
    assert!(
        off_scale.starts_with("HTTP/1.1 400") && off_scale.contains("`shape` of `small`"),
        "{off_scale}"
    );
    let other_sheet = http_post(port, "/grade/answer", &origin, &grades(id + 1, "4")).await;
    assert!(other_sheet.starts_with("HTTP/1.1 409"), "{other_sheet}");
    assert_eq!(viewer.answer(Duration::from_millis(50)).await, None);

    // Whoever waits gets the grades as soon as the page sends them.
    let waiting = tokio::spawn({
        let viewer = viewer.clone();
        async move { viewer.answer(Duration::from_secs(10)).await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    let sent = http_post(port, "/grade/answer", &origin, &grades(id, "4")).await;
    assert!(sent.starts_with("HTTP/1.1 204"), "{sent}");
    let answer = waiting.await.unwrap().expect("the grades arrived");
    assert_eq!(answer.sheet, id);
    assert_eq!(answer.comment, "both fine");
    assert_eq!(answer.models[0].name, "small");
    assert_eq!(answer.models[0].grades, [Some(4.0), None]);
    assert_eq!(answer.models[0].note, "too small");
    assert_eq!(answer.models[1].grades, [Some(3.5), Some(2.0)]);
    // A page opened later shows what was sent.
    let body = http_get(port, "/grade/sheet").await;
    assert!(body.contains(r#""grades":[3.5,2.0]"#), "{body}");

    // Other models start over: the old answer is gone, and so is the old sheet.
    let next = viewer.ask(sheet(&[("small", "a = sphere(r: 0.3)")]));
    assert!(next > id);
    assert_eq!(viewer.answer(Duration::from_millis(50)).await, None);
    let stale = http_post(port, "/grade/answer", &origin, &grades(id, "4")).await;
    assert!(stale.starts_with("HTTP/1.1 409"), "{stale}");
    let gone = http_get(port, &format!("/grade/sdf/{id}/0")).await;
    assert!(gone.starts_with("HTTP/1.1 404"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_revision_can_still_be_asked_for() {
    let mut engine = Engine::new();
    let viewer = start(engine.subscribe(), OPTIONS).await.unwrap();
    let port = viewer.addr.port();
    // A burst: the first revision is never meshed on its own.
    engine.eval(SCENE).unwrap();
    engine
        .eval("b = sphere(at: (0.45, 0.1, 0), r: 0.9)")
        .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;

    let old = http_get(port, "/inspect/1").await;
    assert!(old.starts_with("HTTP/1.1 200"), "{old}");
    let new = http_get(port, "/inspect/2").await;
    let volume = |body: &str| {
        let json: Value = serde_json::from_str(&body[body.find('{').unwrap()..]).unwrap();
        json["report"]["volume"].as_f64().unwrap()
    };
    assert!(volume(&new) > volume(&old) * 1.5, "the second is bigger");

    let mesh = http_get(port, "/mesh/1").await;
    assert!(mesh.starts_with("HTTP/1.1 200") && mesh.contains("BARR"));
    assert!(http_get(port, "/mesh/9").await.starts_with("HTTP/1.1 404"));
    assert!(http_get(port, "/mesh/x").await.starts_with("HTTP/1.1 400"));
}

#[test]
fn the_shader_of_the_page_is_valid() {
    let source = include_str!("../assets/sdf.wgsl");
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
}

/// Reads any file as a ball as tall as asked.
struct Balls;

impl barro_core::Meshes for Balls {
    fn load(
        &self,
        file: &str,
        placing: &barro_core::Placing,
    ) -> Result<barro_core::LoadedMesh, String> {
        use barro_sdf::{Field, Vec3};
        let radius = 0.5 * placing.height.unwrap_or(2.0);
        let side = 41usize;
        let cell = 2.5 * radius / (side - 1) as f32;
        let origin = Vec3::splat(-0.5 * (side - 1) as f32 * cell);
        let mut values = Vec::with_capacity(side * side * side);
        for z in 0..side {
            for y in 0..side {
                for x in 0..side {
                    let p = origin + Vec3::new(x as f32, y as f32, z as f32) * cell;
                    values.push(p.length() - radius);
                }
            }
        }
        Ok(barro_core::LoadedMesh::new(
            Arc::new(Field::new(origin, cell, [side as u32; 3], values)),
            file.to_string(),
            84,
            "01234567".to_string(),
            12,
            1000.0,
            Vec3::Z,
            [2.0 * radius; 3],
            Vec::new(),
        ))
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thin_wall_gets_a_finer_mesh_and_one_too_thin_for_it_is_said() {
    let mut engine = Engine::new();
    let viewer = start(engine.subscribe(), OPTIONS).await.unwrap();
    let port = viewer.addr.port();
    // The mesh message of each scene, in turn: one at a time, so that none
    // is skipped.
    let mut meshed = async |scene: &str| -> Value {
        let rev = engine.eval(scene).unwrap().id;
        let of_rev = |m: &Value| m["type"] == "mesh" && m["rev"] == rev;
        let (texts, _) = listen(port, |texts, _| texts.iter().any(of_rev)).await;
        texts.into_iter().find(of_rev).unwrap()
    };
    let cell = |m: &Value| m["cell"].as_f64().unwrap();

    // A ball is meshed as asked: 32 cells along it.
    let ball = meshed("a = sphere(r: 0.5)").await;
    assert!((cell(&ball) - 1.0 / 32.0).abs() < 1e-6, "{ball}");
    assert!(ball["coarse"].is_null(), "{ball}");

    // A shell 0.04 thick is 1.3 of those cells, which comes out with holes:
    // it is meshed again with three cells in its wall, and nothing is said.
    let shell = meshed("a = carve(sphere(r: 0.5), sphere(r: 0.46), k: 0)").await;
    assert!(
        cell(&shell) < 0.04 / 2.9 && cell(&shell) > 0.04 / 3.3,
        "{shell}"
    );
    assert!(shell["coarse"].is_null(), "{shell}");
    assert!(
        shell["triangles"].as_u64() > ball["triangles"].as_u64().map(|n| 6 * n),
        "{shell}"
    );

    // One 0.01 thick would need six times the cells for its holes to go,
    // which is more than a preview gets: it is meshed as asked, and the page
    // is told the wall and the cell.
    let film = meshed("a = carve(sphere(r: 0.5), sphere(r: 0.49), k: 0)").await;
    assert!((cell(&film) - 1.0 / 32.0).abs() < 1e-6, "{film}");
    let wall = film["coarse"]["wall"].as_f64().expect("a wall");
    assert!(wall > 0.005 && wall < 0.016, "{film}");
    assert_eq!(film["coarse"]["cell"], film["cell"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_samples_of_a_mesh_are_asked_for_apart_and_once() {
    let mut engine = Engine::with_meshes(Arc::new(Balls));
    let viewer = start(engine.subscribe(), OPTIONS).await.unwrap();
    let port = viewer.addr.port();
    let length = |response: &str| -> usize {
        let line = response
            .lines()
            .find(|line| line.to_ascii_lowercase().starts_with("content-length:"))
            .expect("a length");
        line[15..].trim().parse().unwrap()
    };
    let first = engine
        .eval("body = mesh(\"body.stl\", height: 1)\nhat = sphere(at: body.top, r: 0.2)")
        .unwrap();
    let second = engine.eval("hat = sphere(at: body.top, r: 0.3)").unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;

    // The program names the grid, in a frame of a few hundred bytes, and
    // the next one on the same mesh names the same.
    let (fields, again) = (first.fields(), second.fields());
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].id(), again[0].id());
    for revision in [1, 2] {
        let program = http_get(port, &format!("/sdf/{revision}")).await;
        assert!(program.starts_with("HTTP/1.1 200"), "{program}");
        assert!(length(&program) < 1024, "{}", length(&program));
    }
    // Its samples are sixteen bits each, in whole blocks, under a name the
    // page can keep for good.
    let name = format!("{:016x}", fields[0].id());
    let samples = http_get(port, &format!("/grid/{name}")).await;
    assert!(samples.starts_with("HTTP/1.1 200"), "{}", &samples[..80]);
    assert_eq!(length(&samples), (41usize * 41 * 41).div_ceil(1024) * 2048);
    assert!(samples.to_ascii_lowercase().contains("immutable"));
    let unknown = http_get(port, "/grid/0123456789abcdef").await;
    assert!(unknown.starts_with("HTTP/1.1 404"), "{unknown}");
}
