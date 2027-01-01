//! Talks to the real server over stdio, as an MCP client does.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Client {
    fn start(out_dir: &std::path::Path) -> Client {
        Client::start_with(out_dir, &[])
    }

    fn start_with(out_dir: &std::path::Path, more: &[&str]) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_barro-mcp"))
            .arg("--out-dir")
            .arg(out_dir)
            .args(more)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the server starts");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut client = Client {
            child,
            stdin,
            stdout,
            next_id: 0,
        };
        let init = client.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "test", "version": "0"}
            }),
        );
        assert_eq!(init["serverInfo"]["name"], "barro");
        let instructions = init["instructions"].as_str().unwrap();
        assert!(
            instructions.contains("How to work")
                && instructions.contains("- \"brushes\": `inflate`")
        );
        client.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        client
    }

    fn send(&mut self, message: &Value) {
        writeln!(self.stdin, "{message}").unwrap();
        self.stdin.flush().unwrap();
    }

    /// Sends a request and returns its `result`. Every line the server writes
    /// to stdout must be a JSON-RPC message.
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            assert!(
                self.stdout.read_line(&mut line).unwrap() > 0,
                "server closed"
            );
            let message: Value = serde_json::from_str(&line).expect("stdout only carries JSON");
            if message["id"] == id {
                assert!(message["error"].is_null(), "{message}");
                return message["result"].clone();
            }
        }
    }

    /// Calls a tool; returns (is_error, text of the answer, number of images).
    fn call(&mut self, tool: &str, arguments: Value) -> (bool, String, usize) {
        let result = self.request("tools/call", json!({"name": tool, "arguments": arguments}));
        let content = result["content"].as_array().unwrap();
        let text: Vec<&str> = content.iter().filter_map(|c| c["text"].as_str()).collect();
        let images = content.iter().filter(|c| c["type"] == "image").count();
        (result["isError"] == true, text.join("\n"), images)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn an_agent_can_model_look_and_export() {
    let dir = std::env::temp_dir().join(format!("barro-mcp-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut client = Client::start(&dir);

    let tools = client.request("tools/list", json!({}));
    let mut names: Vec<&str> = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    names.sort();
    let eval = tools["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "eval")
        .unwrap();
    let description = eval["description"].as_str().unwrap();
    assert!(
        description.contains("# Barro language") && description.contains("## Anchors"),
        "{description}"
    );
    assert_eq!(
        names,
        [
            "eval",
            "export",
            "guide",
            "history",
            "inspect",
            "reference",
            "view"
        ]
    );

    let (error, text, _) = client.call("view", json!({}));
    assert!(error && text.contains("the scene is empty"), "{text}");

    // An error says where and how to fix, and leaves the scene alone.
    let (error, text, _) = client.call(
        "eval",
        json!({"script": "a = sphere(r: 1)\nb = sphere(at: a.topp, r: 0.2)"}),
    );
    assert!(error, "{text}");
    assert!(
        text.contains("line 2") && text.contains("part `b`"),
        "{text}"
    );
    assert!(
        text.contains("did you mean `top`?") && text.contains("did not change"),
        "{text}"
    );

    let (error, text, images) = client.call(
        "eval",
        json!({"script": "a = sphere(r: 1)\nb = sphere(at: a.top, r: 0.5)\nboth = blend(a, b)", "view": true}),
    );
    assert!(
        !error && text.contains("revision 1: model `both`"),
        "{text}"
    );
    assert!(
        text.contains("wide (X)") && text.contains("parts: a, b, both"),
        "{text}"
    );
    assert_eq!(images, 1);
    let saved = std::fs::read_to_string(dir.join("scene.barro")).unwrap();
    assert!(
        saved.contains("both = blend(a, b)"),
        "the scene is saved after every eval: {saved}"
    );

    let (error, text, images) = client.call("view", json!({"part": "b", "size": 128}));
    assert!(!error && images == 1 && text.contains("part `b`"), "{text}");
    let (error, text, images) = client.call("view", json!({"focus": "b", "size": 128}));
    assert!(!error && images == 1, "{text}");
    assert!(
        text.contains("close on `b`") && text.contains("times closer"),
        "{text}"
    );
    let (error, text, _) = client.call("view", json!({"focus": "nose"}));
    assert!(
        error && text.contains("part `nose` does not exist"),
        "{text}"
    );

    // The file lands in the output folder whatever name is asked.
    let (error, text, _) = client.call(
        "export",
        json!({"format": "stl", "height_mm": 50, "name": "../escape", "resolution": 48}),
    );
    assert!(
        !error && text.contains("watertight") && !text.contains("NOT"),
        "{text}"
    );
    assert!(text.contains("x 50.0 mm"), "{text}");
    assert!(!text.contains("nobody has looked"), "{text}");
    assert!(dir.join("___escape.stl").is_file(), "{text}");
    assert!(!dir.parent().unwrap().join("escape.stl").exists());

    // A budget of triangles thins the mesh and says so.
    let (error, text, _) = client.call(
        "export",
        json!({"format": "obj", "height_mm": 50, "name": "thin", "triangles": 1500}),
    );
    assert!(
        !error && text.contains("(thinned from ") && text.contains("watertight"),
        "{text}"
    );
    let count: usize = text
        .split(" triangles")
        .next()
        .and_then(|before| before.rsplit(['\n', ' ']).next())
        .and_then(|n| n.parse().ok())
        .expect("a number of triangles");
    assert!(count <= 1500, "{text}");

    // Measuring: two round balls do not sit on the bed, and say so.
    let (error, text, _) = client.call("inspect", json!({"height_mm": 50}));
    assert!(!error && text.starts_with("1 thing to fix:"), "{text}");
    assert!(text.contains("flat_base"), "{text}");
    // What the person who prints should know comes after what to fix.
    assert!(
        text.contains("\nnote: prints with supports under "),
        "{text}"
    );
    let report: Value = serde_json::from_str(text.lines().last().unwrap()).expect("ends in JSON");
    assert_eq!(report["size_mm"][1], 50.0);
    assert_eq!(report["pieces"].as_array().unwrap().len(), 1);

    let (error, text, images) = client.call("view", json!({"mode": "parts", "size": 128}));
    assert!(
        !error && images == 1 && text.contains("a = orange, b = blue"),
        "{text}"
    );
    let (error, text, _) = client.call("view", json!({"mode": "xray"}));
    assert!(error && text.contains("\"silhouette\""), "{text}");

    // History: a change, its diff, and the way back.
    let (error, text, _) = client.call("eval", json!({"script": "b = sphere(at: a.top, r: 0.9)"}));
    assert!(!error && text.contains("revision 2"), "{text}");
    let (error, text, _) = client.call("history", json!({}));
    assert!(
        !error && text.contains("2 (current)") && text.contains("changed: b"),
        "{text}"
    );
    let (error, text, images) = client.call("history", json!({"action": "diff"}));
    assert!(!error && images == 1, "{text}");
    assert!(
        text.contains("from revision 1 to revision 2") && text.contains("redefined: b"),
        "{text}"
    );
    assert!(text.contains("volume:") && text.contains("(+"), "{text}");
    let (error, text, _) = client.call("history", json!({"action": "revert", "revision": 1}));
    assert!(
        !error && text.contains("revision 3: model `both`"),
        "{text}"
    );
    let (error, text, _) = client.call("history", json!({"action": "revert", "revision": 9}));
    assert!(error && text.contains("revisions go from 1 to 3"), "{text}");

    // The scene of revision 1 was seen, so going back to it needs no new look;
    // a change nobody looked at is said at export.
    let export = json!({"format": "stl", "height_mm": 50, "resolution": 48});
    let (_, text, _) = client.call("export", export.clone());
    assert!(!text.contains("nobody has looked"), "{text}");
    client.call("eval", json!({"script": "flat = flat_base(both, y: -0.8)"}));
    let (error, text, _) = client.call("export", export.clone());
    assert!(
        !error && text.contains("nobody has looked at revision 4"),
        "{text}"
    );
    // A model ready to print is asked for a review of its shape, once.
    let (_, text, _) = client.call("inspect", json!({"height_mm": 50}));
    assert!(
        text.starts_with("nothing to fix for printing\nbefore exporting, review the shape"),
        "{text}"
    );
    let (_, text, _) = client.call("inspect", json!({"height_mm": 50}));
    assert!(
        text.starts_with("nothing to fix for printing (this does not say"),
        "{text}"
    );
    client.call("view", json!({"size": 128}));
    let (_, text, _) = client.call("export", export);
    assert!(!text.contains("nobody has looked"), "{text}");

    // Every call is in the session log, which the agent evaluation reads.
    let log = std::fs::read_to_string(dir.join("session.jsonl")).unwrap();
    let entries: Vec<Value> = log
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let evals: Vec<&Value> = entries.iter().filter(|e| e["tool"] == "eval").collect();
    assert_eq!(evals.len(), 4);
    assert!(evals[0]["input"]["script"]
        .as_str()
        .unwrap()
        .contains("a.topp"));
    assert_eq!(evals.iter().filter(|e| e["ok"] == true).count(), 3);
    let looks = entries.iter().filter(|e| e["images"] != 0).count();
    assert!(looks >= 3, "every image the agent got is counted: {log}");

    let (error, text, _) = client.call("export", json!({"format": "step", "height_mm": 50}));
    assert!(error && text.contains("\"3mf\""), "{text}");

    drop(client);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_agent_can_export_each_part_in_place_and_by_the_size_of_a_cell() {
    let dir = std::env::temp_dir().join(format!("barro-mcp-parts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut client = Client::start(&dir);
    let scene = "head = sphere(r: 0.5)\nhat = ellipsoid(at: (0, 0.8, 0), size[0.2, 0.1, 0.2])";
    let (error, text, _) = client.call("eval", json!({"script": scene}));
    assert!(!error, "{text}");

    // Each shape as an object of its own, at the scale of the whole model
    // (1.4 tall here): one file in a format that holds several.
    let (error, text, _) = client.call(
        "export",
        json!({"format": "glb", "height_mm": 140, "each_part": true, "cell_mm": 1}),
    );
    assert!(!error, "{text}");
    assert!(dir.join("parts.glb").is_file(), "{text}");
    assert!(
        text.contains("part `head`: 100.0 x 100.0 x 100.0 mm"),
        "{text}"
    );
    assert!(text.contains("part `hat`: 40.0 x 40.0 x 20.0 mm"), "{text}");
    assert!(text.contains("2 parts in place, at "), "{text}");
    // One file for each in STL.
    let (error, text, _) = client.call(
        "export",
        json!({"format": "stl", "height_mm": 150, "each_part": true, "name": "kit"}),
    );
    assert!(!error, "{text}");
    assert!(
        dir.join("kit-head.stl").is_file() && dir.join("kit-hat.stl").is_file(),
        "{text}"
    );
    // One part where it is in the model, against the same part by itself.
    let one = json!({"format": "stl", "height_mm": 150, "part": "hat"});
    let (error, text, _) = client.call("export", one);
    assert!(
        !error && text.contains("300.0 x 300.0 x 150.0 mm"),
        "{text}"
    );
    let (error, text, _) = client.call(
        "export",
        json!({"format": "stl", "height_mm": 140, "part": "hat", "in_place": true}),
    );
    assert!(
        !error
            && text.contains("part `hat`: 40.0 x 40.0 x 20.0 mm")
            && text.contains("1 part in place"),
        "{text}"
    );

    // What does not go together, and a cell too small for the piece, say
    // what to give instead.
    for (arguments, said) in [
        (
            json!({"format": "stl", "height_mm": 150, "cell_mm": 1, "resolution": 100}),
            "give one of them",
        ),
        (
            json!({"format": "stl", "height_mm": 150, "each_part": true, "part": "hat"}),
            "`part` with `in_place: true`",
        ),
        (
            json!({"format": "stl", "height_mm": 150, "in_place": true}),
            "`in_place` needs the `part`",
        ),
        (
            json!({"format": "stl", "height_mm": 150, "each_part": true, "with_mesh": true}),
            "leave `with_mesh` out",
        ),
        (
            json!({"format": "stl", "height_mm": 150, "cell_mm": 0}),
            "greater than zero",
        ),
        (
            json!({"format": "stl", "height_mm": 150, "each_part": true, "cell_mm": 0.001}),
            "`head`",
        ),
    ] {
        let (error, text, _) = client.call("export", arguments);
        assert!(error && text.contains(said), "{said}: {text}");
    }
    // A scene that is one shape has one part, and the answer says so.
    let (error, text, _) = client.call("eval", json!({"script": "both = blend(head, hat)"}));
    assert!(!error, "{text}");
    let (error, text, _) = client.call(
        "export",
        json!({"format": "obj", "height_mm": 150, "each_part": true}),
    );
    assert!(
        !error && text.contains("the scene is one shape, `both`"),
        "{text}"
    );

    drop(client);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the grading page does when the user presses the button.
fn send_grades(port: u16, body: &Value) -> String {
    use std::io::Read;
    let body = body.to_string();
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        stream,
        "POST /grade/answer HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

#[test]
fn an_agent_can_ask_the_user_to_grade_models() {
    let dir = std::env::temp_dir().join(format!("barro-mcp-grade-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut client = Client::start_with(&dir, &["--viewer", "--port", "0"]);

    let tools = client.request("tools/list", json!({}));
    let tools = tools["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "grade"), "{tools:?}");

    let (error, text, _) = client.call("grade", json!({}));
    assert!(
        error && text.contains("no models on the grading page"),
        "{text}"
    );

    // One model from a file of the output folder, one from a script.
    std::fs::write(dir.join("ball.barro"), "ball = sphere(r: 0.5)\n").unwrap();
    let grades = json!([
        {"name": "shape", "description": "how much it looks like a ball"},
        {"name": "finish"}
    ]);
    let (error, text, _) = client.call(
        "grade",
        json!({
            "models": [
                {"name": "plain", "file": "ball.barro"},
                {"name": "broken", "script": "a = sphere(r: 1)\nb = sphere(at: a.topp, r: 0.2)"}
            ],
            "grades": grades
        }),
    );
    assert!(error, "{text}");
    assert!(
        text.contains("model `broken` does not build") && text.contains("did you mean `top`?"),
        "{text}"
    );
    assert!(text.contains("nothing was put on the page"), "{text}");
    let (error, text, _) = client.call(
        "grade",
        json!({"models": [{"name": "lost", "file": "nowhere.barro"}], "grades": grades}),
    );
    assert!(
        error && text.contains("could not read the file of model `lost`"),
        "{text}"
    );

    let (error, text, _) = client.call(
        "grade",
        json!({
            "title": "Balls",
            "models": [
                {"name": "plain", "file": "ball.barro"},
                {"name": "double", "group": "snowman", "script": "a = sphere(r: 1)\nb = sphere(at: a.top, r: 0.5)\nboth = blend(a, b)"}
            ],
            "grades": grades
        }),
    );
    assert!(
        !error && text.starts_with("2 models are to grade at http://localhost:"),
        "{text}"
    );
    assert!(text.contains("call `grade` without `models`"), "{text}");
    let port: u16 = text
        .split("http://localhost:")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .and_then(|port| port.parse().ok())
        .expect("the address of the page");

    let (error, text, _) = client.call("grade", json!({"wait_s": 0}));
    assert!(
        !error && text.contains("has not sent the grades yet"),
        "{text}"
    );

    let sent = send_grades(
        port,
        &json!({
            "sheet": 1,
            "comment": "the second one",
            "models": [
                {"grades": [4, null], "note": ""},
                {"grades": [4.5, 3], "note": "a snowman"}
            ]
        }),
    );
    assert!(sent.starts_with("HTTP/1.1 204"), "{sent}");

    let (error, text, _) = client.call("grade", json!({}));
    assert!(
        !error && text.starts_with("the user graded 2 models"),
        "{text}"
    );
    assert!(text.contains("plain: shape 4, finish not graded"), "{text}");
    assert!(
        text.contains("snowman / double: shape 4.5, finish 3\n  note: a snowman"),
        "{text}"
    );
    assert!(text.contains("comment: the second one"), "{text}");
    let json: Value = serde_json::from_str(text.lines().last().unwrap()).expect("ends in JSON");
    assert_eq!(json["models"][1]["grades"]["shape"], 4.5);
    assert_eq!(json["models"][1]["group"], "snowman");
    assert!(json["models"][0]["grades"]["finish"].is_null());

    let log = std::fs::read_to_string(dir.join("session.jsonl")).unwrap();
    assert!(log.contains(r#""tool":"grade""#), "{log}");
}

/// What a page gets from an address of the viewer: the status line and the
/// bytes after the headers.
fn fetch(port: u16, path: &str) -> (String, Vec<u8>) {
    use std::io::Read;
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    let end = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let status = String::from_utf8_lossy(&answer[..end]);
    let status = status.lines().next().unwrap_or_default().to_string();
    (status, answer[end + 4..].to_vec())
}

#[test]
fn the_grading_page_gets_the_mesh_a_model_was_built_on() {
    let dir = std::env::temp_dir().join(format!("barro-mcp-grade-mesh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut client = Client::start_with(&dir, &["--viewer", "--port", "0"]);

    // A body made elsewhere, in the output folder, and a copy of it under
    // another name beside a scene in a folder of its own.
    let body = "torso = ellipsoid(size[0.4, 0.7, 0.3])\nhead = sphere(at: torso.top, r: 0.3)\nbody = blend(torso, head, k: 0.1)";
    let (error, text, _) = client.call("eval", json!({"script": body}));
    assert!(!error, "{text}");
    let (error, text, _) = client.call("export", json!({"format": "stl", "height_mm": 170}));
    assert!(!error && dir.join("body.stl").is_file(), "{text}");
    let kit = dir.join("kit");
    std::fs::create_dir_all(&kit).unwrap();
    std::fs::copy(dir.join("body.stl"), kit.join("torso.stl")).unwrap();
    let hat = |file: &str| {
        format!("body = mesh(\"{file}\", height: 1.7)\nhat = sphere(at: body.top, r: 0.2)")
    };
    std::fs::write(kit.join("hat.barro"), hat("torso.stl")).unwrap();
    let grades = json!([{"name": "fit"}]);

    // A scene given as a script has no folder of its own: its meshes are
    // read from the output folder, where `torso.stl` is not.
    let (error, text, _) = client.call(
        "grade",
        json!({"models": [{"name": "lost", "script": hat("torso.stl")}], "grades": grades}),
    );
    assert!(
        error
            && text.contains("model `lost` does not build")
            && text.contains("there is no file `torso.stl`"),
        "{text}"
    );

    // A scene in a file reads them from the folder it is in.
    let (error, text, _) = client.call(
        "grade",
        json!({
            "models": [
                {"name": "from a file", "file": kit.join("hat.barro")},
                {"name": "from a script", "script": hat("body.stl")},
                {"name": "plain", "script": "ball = sphere(r: 0.5)"}
            ],
            "grades": grades
        }),
    );
    assert!(
        !error && text.starts_with("3 models are to grade at http://localhost:"),
        "{text}"
    );
    let port: u16 = text
        .split("http://localhost:")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .and_then(|port| port.parse().ok())
        .expect("the address of the page");

    // The sheet says which models are drawn with a mesh, and where the
    // model itself is: the hat, not the body under it.
    let (status, sheet) = fetch(port, "/grade/sheet");
    assert!(status.contains("200"), "{status}");
    let sheet: Value = serde_json::from_slice(&sheet).unwrap();
    for model in 0..2 {
        let model = &sheet["models"][model];
        assert_eq!(model["reference"], true, "{model}");
        let (low, high) = (&model["box"][0], &model["box"][1]);
        let tall = high[1].as_f64().unwrap() - low[1].as_f64().unwrap();
        assert!((tall - 0.4).abs() < 1e-3, "{model}");
        assert!(low[1].as_f64().unwrap() > 1.4, "{model}");
    }
    let plain = sheet["models"][2].as_object().unwrap();
    assert!(!plain.contains_key("reference") && !plain.contains_key("box"));

    // The program of such a model names the grid of its mesh, whose samples
    // the page asks for apart, once; without the mesh it names none.
    let word = |frame: &[u8], at: usize| u32::from_le_bytes(frame[at..at + 4].try_into().unwrap());
    let number = |frame: &[u8], at: usize| f32::from_bits(word(frame, at));
    let mut names = Vec::new();
    for model in 0..2 {
        let (status, whole) = fetch(port, &format!("/grade/sdf/1/{model}"));
        assert!(
            status.contains("200") && whole.starts_with(b"BSDF"),
            "{status}"
        );
        assert_eq!(number(&whole, 16 + 4 * 11), 1.0);
        // The box of what is drawn starts at the feet of the body.
        assert!(number(&whole, 16 + 4).abs() < 0.02);
        let table = 64 + word(&whole, 8) as usize * 64 + word(&whole, 12) as usize * 48;
        names.push(format!(
            "{:08x}{:08x}",
            word(&whole, table + 4),
            word(&whole, table)
        ));
        let (status, alone) = fetch(port, &format!("/grade/alone/1/{model}"));
        assert!(
            status.contains("200") && alone.starts_with(b"BSDF"),
            "{status}"
        );
        assert_eq!(number(&alone, 16 + 4 * 11), 0.0);
        assert!(number(&alone, 16 + 4) > 1.4);

        // The mesh for a page without a GPU has both, the triangles of the
        // model first, and says how many of them there are.
        let (status, mesh) = fetch(port, &format!("/grade/mesh/1/{model}"));
        assert!(
            status.contains("200") && mesh.starts_with(b"BARR"),
            "{status}"
        );
        let (vertices, indices) = (word(&mesh, 8) as usize, word(&mesh, 12) as usize);
        assert_eq!(mesh.len(), 16 + vertices * 36 + indices * 4 + 4);
        let own = word(&mesh, mesh.len() - 4) as usize;
        assert!(
            own > 300 && own.is_multiple_of(3) && indices - own > 300,
            "{own} of {indices}"
        );
    }
    // The same file under two names is the same samples.
    assert_eq!(names[0], names[1]);
    let (status, samples) = fetch(port, &format!("/grid/{}", names[0]));
    assert!(status.contains("200") && samples.len() > 10_000, "{status}");

    // A model that reads no mesh is sent as it always was.
    let (_, whole) = fetch(port, "/grade/sdf/1/2");
    let (_, alone) = fetch(port, "/grade/alone/1/2");
    assert_eq!(whole, alone);
    let (_, mesh) = fetch(port, "/grade/mesh/1/2");
    let (vertices, indices) = (word(&mesh, 8) as usize, word(&mesh, 12) as usize);
    assert_eq!(mesh.len(), 16 + vertices * 32 + indices * 4);

    drop(client);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A sheet of a figure with a head and a snout: front, right side and back,
/// grey on white.
fn write_sheet(path: &std::path::Path) {
    let mut sheet = image::RgbImage::from_pixel(900, 400, image::Rgb([255, 255, 255]));
    let mut disc = |cx: i64, cy: i64, radius: i64| {
        for y in cy - radius..=cy + radius {
            for x in cx - radius..=cx + radius {
                if (x - cx).pow(2) + (y - cy).pow(2) <= radius * radius {
                    sheet.put_pixel(x as u32, y as u32, image::Rgb([120, 120, 120]));
                }
            }
        }
    };
    // Body 100 across, head 60 across on top of it, snout to the left of the
    // side view.
    for cx in [150, 450, 750] {
        disc(cx, 270, 100);
        disc(cx, 130, 60);
    }
    disc(395, 140, 25);
    sheet.save(path).unwrap();
}

#[test]
fn an_agent_can_compare_the_model_with_pictures() {
    let dir = std::env::temp_dir().join(format!("barro-mcp-reference-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut client = Client::start(&dir);
    write_sheet(&dir.join("sheet.png"));
    client.call(
        "eval",
        json!({"script": "body = sphere(at: (0, 1, 0), r: 1)\nhead = sphere(at: (0, 2.4, 0), r: 0.6)\nfigure = blend(body, head, k: 0.05)"}),
    );

    // Nothing is set, and nothing can be compared.
    let (error, text, _) = client.call("reference", json!({}));
    assert!(!error && text.contains("no reference is set"), "{text}");
    let (error, text, _) = client.call("view", json!({"mode": "match"}));
    assert!(
        error && text.contains("error: no reference is set"),
        "{text}"
    );
    assert!(text.contains("fix: look at a picture first"), "{text}");

    // Errors of the picture and of the call.
    let (error, text, _) = client.call("reference", json!({"file": "nothing.png"}));
    assert!(
        error && text.contains("error: no picture at nothing.png"),
        "{text}"
    );
    assert!(text.contains("ask them to save it and say where"), "{text}");
    std::fs::write(dir.join("notes.png"), "not a picture").unwrap();
    let (error, text, _) = client.call("reference", json!({"file": "notes.png"}));
    assert!(
        error && text.contains("is not a PNG or JPEG picture"),
        "{text}"
    );
    let (error, text, _) = client.call(
        "reference",
        json!({"file": "sheet.png", "views": ["front", "right", "back"]}),
    );
    assert!(
        error && text.contains("needs `checked: true` and `views`"),
        "{text}"
    );
    let (error, text, _) = client.call(
        "reference",
        json!({"file": "sheet.png", "checked": true, "views": ["front", "right"]}),
    );
    assert!(
        error && text.contains("sheet.png has 3 figures and `views` names 2"),
        "{text}"
    );

    // The look shows the picture and the check, and sets nothing.
    let (error, text, images) = client.call("reference", json!({"file": "sheet.png"}));
    assert!(!error && images == 1, "{text}");
    assert!(
        text.contains("sheet.png, 900 x 400: 3 figures on a plain background")
            && text.contains("Nothing is set yet")
            && text.contains("they are 3D renders"),
        "{text}"
    );
    let (_, text, _) = client.call("reference", json!({}));
    assert!(text.contains("no reference is set"), "{text}");

    // Two views are not a set.
    let (error, text, images) = client.call(
        "reference",
        json!({"file": "sheet.png", "checked": true, "views": ["front", "right", "skip"]}),
    );
    assert!(!error && images == 1, "{text}");
    assert!(
        text.contains("2 of at least 3 views set: front, right. Add a left or a back view."),
        "{text}"
    );
    let (error, text, _) = client.call("view", json!({"mode": "match"}));
    assert!(
        error && text.contains("the reference has 2 views (front, right) and needs 3"),
        "{text}"
    );

    // The whole set, with its proportions.
    let (error, text, images) = client.call(
        "reference",
        json!({"file": "sheet.png", "checked": true, "views": ["front", "right", "back"]}),
    );
    assert!(!error && images == 1, "{text}");
    assert!(
        text.contains("The set is whole (front, right, back)"),
        "{text}"
    );
    assert!(text.contains("front: 0.67 as wide as it is tall"), "{text}");
    assert!(
        text.contains("right: 0.67 as deep") && text.contains("depth at each tenth"),
        "{text}"
    );
    assert!(dir.join("reference-right.png").is_file());

    // The model lacks the snout: the side view says so, the front does not.
    let (error, text, images) = client.call("view", json!({"mode": "match"}));
    assert!(!error && images == 1, "{text}");
    assert!(text.contains("overlap: front 0.9"), "{text}");
    assert!(
        text.contains("right\n  y ") && text.contains("missing, near `head`, towards the front"),
        "{text}"
    );
    let (error, text, _) = client.call("view", json!({"mode": "match", "focus": "head"}));
    assert!(error && text.contains("compares the whole model"), "{text}");
    let (error, text, _) = client.call("view", json!({"mode": "sketch"}));
    assert!(
        error && text.contains("\"curvature\" or \"match\""),
        "{text}"
    );

    let (error, text, _) = client.call("reference", json!({"clear": true}));
    assert!(!error && text.contains("cleared"), "{text}");
    let (error, _, _) = client.call("view", json!({"mode": "match"}));
    assert!(error);

    // The session log has the calls, like every other tool.
    let log = std::fs::read_to_string(dir.join("session.jsonl")).unwrap();
    assert!(log.contains("\"tool\":\"reference\""), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_agent_reads_a_group_of_operations_when_it_needs_it() {
    let dir = std::env::temp_dir().join(format!("barro-mcp-guide-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut client = Client::start(&dir);

    // Without a topic, the groups; with one that does not exist, the groups too.
    let (error, text, _) = client.call("guide", json!({}));
    assert!(
        !error && text.contains("\"junctions\"") && text.contains("\"relief\""),
        "{text}"
    );
    let (error, text, _) = client.call("guide", json!({"topic": "sculpting"}));
    assert!(
        error && text.contains("no group `sculpting`") && text.contains("\"brushes\""),
        "{text}"
    );

    // An error in an operation of a group not read yet says where to read.
    let wrong = "a = sphere(r: 1)\nb = crease(a, r: 0.1)";
    let (error, text, _) = client.call("eval", json!({"script": wrong}));
    assert!(
        error && text.contains("guide(topic: \"brushes\")"),
        "{text}"
    );
    let (error, text, _) = client.call(
        "eval",
        json!({"script": "a = sphere(r: 1)\nb = sphere(at: a.topp, r: 1)"}),
    );
    assert!(error && !text.contains("guide("), "{text}");

    // A joined model with many parts and no sculpting is told once.
    let mut scene = String::from("p0 = sphere(r: 1)\n");
    for i in 1..8 {
        scene += &format!(
            "p{i} = sphere(at: p0.local({}, 0.5, 0.5), r: 0.3)\n",
            i as f32 / 8.0
        );
    }
    scene += "m = blend(p0, p1, p2, p3, p4, p5, p6, p7, k: 0.05)";
    let (error, text, _) = client.call("eval", json!({"script": scene}));
    assert!(
        !error && text.contains("guide(topic: \"brushes\")"),
        "{text}"
    );
    let (error, text, _) =
        client.call("eval", json!({"script": "p7 = sphere(at: p0.top, r: 0.3)"}));
    assert!(!error && !text.contains("guide("), "{text}");

    // The guide is the section of the reference, whole; once read, errors stop pointing to it.
    let (error, text, _) = client.call("guide", json!({"topic": "Brushes"}));
    assert!(
        !error
            && text.starts_with("## Brushes")
            && text.contains("both_sides")
            && text.contains("face   = crease("),
        "{text}"
    );
    assert!(!text.contains("## Relief"), "{text}");
    let (error, text, _) = client.call("eval", json!({"script": wrong}));
    assert!(error && !text.contains("guide("), "{text}");
}

#[test]
fn a_scene_for_display_is_not_checked_for_printing() {
    let dir = std::env::temp_dir().join(format!("barro-mcp-target-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut client = Client::start(&dir);

    // A round ball does not sit on the bed.
    let (error, text, _) = client.call("eval", json!({"script": "a = sphere(r: 1)"}));
    assert!(!error, "{text}");
    let (_, text, _) = client.call("inspect", json!({"height_mm": 50}));
    assert!(text.starts_with("1 thing to fix:"), "{text}");

    // Said to be for display, it has nothing to fix, and the answer says why.
    let (error, text, _) = client.call("eval", json!({"script": "target display"}));
    assert!(!error, "{text}");
    let (error, text, _) = client.call("inspect", json!({"height_mm": 50}));
    assert!(
        !error && text.starts_with("nothing to fix (the scene says `target display`"),
        "{text}"
    );
    let report: Value = serde_json::from_str(text.lines().last().unwrap()).expect("ends in JSON");
    assert_eq!(report["print_checks"], false);
    assert_eq!(report["size_mm"][1], 50.0);

    let (error, text, _) = client.call("eval", json!({"script": "target game"}));
    assert!(error && text.contains("unknown target `game`"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_agent_can_build_on_a_mesh_made_elsewhere() {
    let dir = std::env::temp_dir().join(format!("barro-mcp-mesh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut client = Client::start(&dir);

    // A body made elsewhere: here, one this server wrote.
    let body = "torso = ellipsoid(size[0.4, 0.7, 0.3])\nhead = sphere(at: torso.top, r: 0.3)\nbody = blend(torso, head, k: 0.1)";
    let (error, text, _) = client.call("eval", json!({"script": body}));
    assert!(!error, "{text}");
    let (error, text, _) = client.call("export", json!({"format": "stl", "height_mm": 170}));
    assert!(!error && dir.join("body.stl").is_file(), "{text}");

    // Read back, it is a reference and not a model.
    let scene = "body = mesh(\"body.stl\", height: 1.7)";
    let (error, text, _) = client.call("eval", json!({"script": scene, "replace": true}));
    assert!(!error, "{text}");
    assert!(
        text.contains("a mesh to build on and no model yet")
            && text.contains("mesh `body`:")
            && text.contains("whose Z is up")
            && text.contains("1.70 tall"),
        "{text}"
    );
    let (error, text, _) = client.call("export", json!({"format": "stl", "height_mm": 170}));
    assert!(
        error && text.contains("a reference and no model yet"),
        "{text}"
    );

    // Parts go on it by its anchors and on its surface.
    let hat = "hat = sphere(at: body.top, r: 0.2)\nbelt = sweep(spline[(-0.5, 0.7, 0), (0, 0.7, 0.5), (0.5, 0.7, 0)], radius: 0.03, width[0.1, 0.1], on: body)\nlook = blend(hat, belt, k: 0)";
    let (error, text, _) = client.call("eval", json!({"script": hat}));
    assert!(!error && text.contains("model `look`"), "{text}");
    let (error, text, images) = client.call("view", json!({}));
    assert!(!error && images == 1, "{text}");
    assert!(text.contains("Grey is what `mesh` read (body)"), "{text}");
    let (error, text, _) = client.call("view", json!({"mesh": false}));
    assert!(!error && !text.contains("Grey is what"), "{text}");
    let (_, text, _) = client.call("view", json!({"mode": "parts"}));
    assert!(
        text.contains("hat = ") && !text.contains("body = "),
        "{text}"
    );

    // What is measured and written is the model alone.
    let (error, text, _) = client.call("inspect", json!({"height_mm": 40}));
    assert!(!error, "{text}");
    let report: Value = serde_json::from_str(text.lines().last().unwrap()).expect("ends in JSON");
    assert_eq!(report["size_mm"][1], 40.0, "{text}");
    // And against the mesh: the hat is stuck into the head.
    assert_eq!(report["fit"]["against"], json!(["body"]));
    assert!(
        report["fit"]["intrusion"].as_f64().unwrap() > 0.15,
        "{text}"
    );
    assert!(
        text.contains("into `body`") && text.contains("in `hat`"),
        "{text}"
    );
    let (error, text, _) = client.call("export", json!({"format": "stl", "height_mm": 40}));
    assert!(!error && dir.join("look.stl").is_file(), "{text}");
    assert!(text.contains("body is not in the file"), "{text}");
    let alone = std::fs::metadata(dir.join("look.stl")).unwrap().len();
    // Asked for, the mesh goes with it, as it is kept here.
    let (error, text, _) = client.call(
        "export",
        json!({"format": "stl", "height_mm": 40, "name": "both", "with_mesh": true}),
    );
    assert!(
        !error && text.contains("the file also holds body"),
        "{text}"
    );
    assert!(std::fs::metadata(dir.join("both.stl")).unwrap().len() > alone);

    // A mesh that says its real size gives the millimetres: the body is
    // 1700 mm for its 1.7, so a unit is a metre and no height is asked for.
    let sized = "body = mesh(\"body.stl\", height: 1.7, mm: 1700)";
    let (error, text, _) = client.call("eval", json!({"script": sized}));
    assert!(!error && text.contains("1 unit is 1000"), "{text}");
    let (error, text, _) = client.call("inspect", json!({}));
    assert!(
        !error && text.contains("the millimetres come from `body`"),
        "{text}"
    );
    let report: Value = serde_json::from_str(text.lines().last().unwrap()).expect("ends in JSON");
    assert_eq!(report["mm_per_unit"], 1000.0, "{text}");
    let tall = report["size_mm"][1].as_f64().unwrap();
    assert!(
        report["fit"]["intrusion_mm"].as_f64().unwrap() > 150.0,
        "{text}"
    );
    let (error, text, _) = client.call("export", json!({"format": "stl", "name": "sized"}));
    assert!(!error && dir.join("sized.stl").is_file(), "{text}");
    // The file is as tall as was measured, less what its grid loses.
    let written: f64 = text
        .split(" mm (width")
        .next()
        .and_then(|before| before.rsplit(' ').next()?.parse().ok())
        .expect("a height");
    assert!((written - tall).abs() < 0.005 * tall, "{text}");
    // A height given as well that is the same is fine; another is refused.
    let (error, text, _) = client.call(
        "inspect",
        json!({"height_mm": (tall * 10.0).round() / 10.0}),
    );
    assert!(!error, "{text}");
    for tool in ["inspect", "export"] {
        let (error, text, _) = client.call(tool, json!({"format": "stl", "height_mm": 40}));
        assert!(
            error && text.contains("`height_mm` is 40") && text.contains("leave `height_mm` out"),
            "{text}"
        );
    }
    // A piece of it read apart is in finer cells, in the same place and at
    // the same size, and what is made on it is measured in those cells.
    let (error, text, _) = client.call("inspect", json!({}));
    assert!(!error, "{text}");
    let report: Value = serde_json::from_str(text.lines().last().unwrap()).expect("ends in JSON");
    let coarse = report["fit"]["precision_mm"].as_f64().unwrap();
    let piece = "zone = sphere(at: body.local(0, 1, 0), r: 0.2)\nhead = mesh(\"body.stl\", height: 1.7, mm: 1700, only: zone)\ncap = carve(keep(offset(head, by: 0.03), inside: zone), offset(head, by: 0.005), k: 0)";
    let (error, text, _) = client.call(
        "eval",
        json!({"script": format!("{sized}\n{piece}"), "replace": true}),
    );
    assert!(
        !error && text.contains("mesh `head`:") && text.contains("only the box from ("),
        "{text}"
    );
    let (error, text, _) = client.call("inspect", json!({}));
    assert!(!error, "{text}");
    let report: Value = serde_json::from_str(text.lines().last().unwrap()).expect("ends in JSON");
    let fine = report["fit"]["precision_mm"].as_f64().unwrap();
    assert!(fine < 0.4 * coarse, "{fine} of {coarse}: {text}");
    let gap = report["fit"]["clearance_mm"].as_f64().unwrap();
    assert!((gap - 5.0).abs() < fine.max(1.0), "{gap}: {text}");
    let (error, text, _) = client.call(
        "eval",
        json!({"script": "zone = sphere(at: (5, 5, 5), r: 0.2)"}),
    );
    assert!(error && text.contains("misses the mesh"), "{text}");
    let (error, text, _) = client.call("eval", json!({"script": sized, "replace": true}));
    assert!(!error, "{text}");

    // A mesh is a file of this machine, of a kind that is read: the answer
    // says where the name is and what to give instead.
    for (name, said) in [
        (
            "//server/share/body.stl",
            "a path of the network or of a device",
        ),
        ("https://example.com/body.glb", "is an address (`https:`)"),
        ("body.fbx", "STL, OBJ and GLB are read"),
    ] {
        let script = format!("far = mesh(\"{name}\")");
        let (error, text, _) = client.call("eval", json!({"script": script}));
        assert!(
            error && text.contains(said) && text.contains("line 1") && text.contains("`far`"),
            "{name}: {text}"
        );
    }

    // Without a mesh that says it, the height is still needed.
    let (error, text, _) = client.call(
        "eval",
        json!({"script": "body = mesh(\"body.stl\", height: 1.7)"}),
    );
    assert!(!error, "{text}");
    let (error, text, _) = client.call("export", json!({"format": "stl"}));
    assert!(error && text.contains("`height_mm` is missing"), "{text}");

    let (error, text, _) = client.call("eval", json!({"script": "arm = mesh(\"arm.stl\")"}));
    assert!(
        error && text.contains("there is no file `arm.stl`"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
