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
        let mut child = Command::new(env!("CARGO_BIN_EXE_barro-mcp"))
            .arg("--out-dir")
            .arg(out_dir)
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
        assert!(instructions.contains("How to work") && instructions.contains("## Sculpting"));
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
    assert_eq!(names, ["eval", "export", "history", "inspect", "view"]);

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
