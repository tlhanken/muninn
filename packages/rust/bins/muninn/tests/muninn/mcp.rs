//! What an agent can do with its memory tools, and what it cannot.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread;

use muninn_format::{Fact, FactDate, Labels, Page};
use muninn_vocab::{Confidence, Level, PageType, Trust, Via};
use serde_json::{Value, json};

use crate::common::Household;

const SERVE: [&str; 7] = [
    "mcp",
    "--people",
    "p_robin,a_muninn",
    "--as",
    "a_muninn",
    "--clearance",
    "private",
];

fn talk(household: &Household, requests: &[Value]) -> Vec<Value> {
    let input: String = requests
        .iter()
        .map(|request| format!("{request}\n"))
        .collect();
    let out = household.ok(&SERVE, &input);
    out.lines()
        .map(|line| serde_json::from_str(line).expect("JSON"))
        .collect()
}

fn request(id: u32, method: &str, mut params: Value) -> Value {
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn call(id: u32, tool: &str, arguments: Value) -> Value {
    request(
        id,
        "tools/call",
        json!({"name": tool, "arguments": arguments}),
    )
}

fn text(answer: &Value) -> Value {
    let text = answer["result"]["content"][0]["text"]
        .as_str()
        .expect("text");
    serde_json::from_str(text).unwrap_or_else(|_| json!(text))
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-PROTOCOL-001"))]
#[test]
fn current_clients_need_no_handshake() {
    let household = Household::new();
    let mut old = request(3, "tools/list", json!({}));
    old["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"] = json!("1900-01-01");
    let answers = talk(
        &household,
        &[
            request(1, "server/discover", json!({})),
            request(2, "tools/list", json!({})),
            old,
            request(4, "resources/list", json!({})),
        ],
    );
    assert_eq!(
        answers[0]["result"]["supportedVersions"],
        json!(["2026-07-28"])
    );
    assert_eq!(answers[0]["result"]["resultType"], "complete");
    let tools = answers[1]["result"]["tools"].as_array().expect("tools");
    let names: Vec<_> = tools.iter().map(|tool| &tool["name"]).collect();
    assert_eq!(names, ["note", "recall", "search"]);
    assert_eq!(answers[1]["result"]["cacheScope"], "public");
    assert_eq!(answers[2]["error"]["code"], -32022);
    assert_eq!(answers[2]["error"]["data"]["requested"], "1900-01-01");
    assert_eq!(answers[3]["error"]["code"], -32601);
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-PROTOCOL-002"))]
#[test]
fn older_clients_begin_with_a_handshake() {
    let household = Household::new();
    let start = |version: &str| {
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": version, "capabilities": {}, "clientInfo": {}}})
    };
    let answers = talk(
        &household,
        &[
            start("2025-06-18"),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": "two", "method": "ping"}),
            start("1900-01-01"),
        ],
    );
    assert_eq!(answers.len(), 3);
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(answers[0]["result"]["serverInfo"]["name"], "muninn");
    assert_eq!(answers[1]["id"], "two");
    assert_eq!(answers[2]["result"]["protocolVersion"], "2025-11-25");
}

#[test]
fn nonsense_gets_an_error_and_the_server_goes_on() {
    let household = Household::new();
    let input = "nonsense\n\n[]\n{\"id\": 5}\n{\"jsonrpc\":\"2.0\",\"id\":6,\"method\":\"ping\"}\n";
    let out = household.ok(&SERVE, input);
    let answers: Vec<Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).expect("JSON"))
        .collect();
    let codes: Vec<_> = answers
        .iter()
        .map(|a| a["error"]["code"].as_i64())
        .collect();
    assert_eq!(codes, [Some(-32700), Some(-32600), Some(-32600), None]);
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-TOOLS-001"))]
#[cfg_attr(any(), bloomery("MUNINN-MCP-TOOLS-002"))]
#[test]
fn an_agent_can_note_and_search_but_not_pose_as_a_person() {
    let household = Household::new();
    let answers = talk(
        &household,
        &[
            call(
                1,
                "note",
                json!({"text": "Robin likes kites", "by": "p_robin", "source": "typed"}),
            ),
            call(2, "search", json!({"query": "kites"})),
            call(3, "search", json!({"query": 7})),
            call(4, "purge", json!({})),
        ],
    );
    let found = &text(&answers[1])["entries"][0];
    assert_eq!(found["text"], "Robin likes kites");
    let marks = [&found["by"], &found["source"], &found["trusted"]];
    assert_eq!(marks, [&json!("a_muninn"), &json!("agent"), &json!(false)]);
    assert_eq!(answers[2]["error"]["code"], -32602);
    assert_eq!(answers[3]["error"]["code"], -32602);
    // The agent is told to pass its own name, and only the starter can.
    for args in [["--as", "p_robin"], ["--as", "a_other"]] {
        let command = ["mcp", "--people", "p_robin,a_muninn", args[0], args[1]];
        assert_eq!(household.run(&command, "").0, 2);
    }
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-TOOLS-003"))]
#[test]
fn recall_offers_what_is_trusted_and_known() {
    let household = Household::new();
    let saved = household.hook(&json!({
        "op": "save", "session": "earlier", "people": ["p_robin", "a_muninn"],
        "messages": [
            {"by": "p_robin", "text": "No meat for me, and kites on Sunday", "key": "k1"},
        ],
    }));
    let place = saved["stored"][0].as_str().expect("an entry");
    let labels = Labels {
        since: None,
        until: None,
        learned: FactDate::parse("2026-10-18").expect("a date"),
        by: "p_robin".to_owned(),
        via: Via::Stated,
        conf: Confidence::High,
        written_level: Some(Level::Private),
        written_trust: Some(Trust::Trusted),
        ev: vec![place.to_owned()],
        seen: None,
        replaced_by: None,
        flag: None,
    };
    let mut page = Page::create("p_robin", PageType::Person, "Robin").expect("a page");
    page.add_fact(&Fact::new("f_1".to_owned(), "Robin is a vegetarian", labels).expect("a fact"));
    let folder = household.path("home/spaces/a_muninn+p_robin/pages");
    fs::create_dir_all(&folder).expect("a folder");
    fs::write(folder.join("robin.md"), page.to_string()).expect("a page");

    let answers = talk(
        &household,
        &[
            call(1, "note", json!({"text": "Kites are dull"})),
            call(2, "recall", json!({"question": "kites?", "limit": 3})),
            call(3, "search", json!({"query": "kites"})),
            call(4, "recall", json!({"query": "kites"})),
        ],
    );
    let recalled = text(&answers[1]);
    let entries = recalled["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 1, "{recalled}");
    assert_eq!(entries[0]["id"], place);
    assert_eq!(entries[0]["trusted"], true);
    assert_eq!(recalled["profile"][0]["text"], "Robin is a vegetarian");
    // Searching finds the note too, and says nothing about who is present.
    let searched = text(&answers[2]);
    assert_eq!(searched["entries"].as_array().map(Vec::len), Some(2));
    assert_eq!(searched.get("profile"), None);
    assert_eq!(answers[3]["error"]["code"], -32602);
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-TOOLS-004"))]
#[test]
fn recall_recommends_what_fits_the_work() {
    let household = Household::new();
    let saved = household.hook(&json!({
        "op": "save", "session": "earlier", "people": ["p_robin", "a_muninn"],
        "messages": [
            {"by": "p_robin", "text": "The kiln needs a new door", "key": "k1"},
        ],
    }));
    let place = &saved["stored"][0];
    let answers = talk(
        &household,
        &[
            call(1, "recall", json!({"question": "Go on", "project": "kiln"})),
            call(
                2,
                "recall",
                json!({"question": "Go on", "earlier": ["Fix the door"]}),
            ),
            call(
                3,
                "recall",
                json!({"question": "Go on", "project": "kiln", "seen": [place]}),
            ),
            call(4, "recall", json!({"question": "Go on"})),
            call(
                5,
                "recall",
                json!({"question": "Go on", "earlier": "Fix the door"}),
            ),
            call(6, "recall", json!({"question": "Go on", "project": 5})),
            call(7, "recall", json!({"question": "Go on", "seen": [5]})),
        ],
    );
    let by_project = text(&answers[0]);
    let one = &by_project["recommended"][0];
    assert_eq!((&one["id"], &one["kind"]), (place, &json!("entry")));
    assert_eq!(one["why"], "mentions kiln");
    assert_eq!(one["text"], "The kiln needs a new door");
    assert_eq!(text(&answers[1])["recommended"][0]["id"], *place);
    for answer in &answers[2..4] {
        assert_eq!(text(answer)["recommended"], json!([]));
    }
    for answer in &answers[4..] {
        assert_eq!(answer["error"]["code"], -32602, "{answer}");
    }
}

/// A judge that finds nothing helpful. It answers one request.
fn stern_judge(household: &Household) -> thread::JoinHandle<()> {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("an address");
    let settings = format!(
        "address = \"http://{address}/v1/systemone\"\nmodel = \"stern\"\nclearance = \"private\"\n"
    );
    let path = household.path("home/registry/judge.toml");
    fs::write(path, settings).expect("settings");
    thread::spawn(move || {
        let (stream, _) = listener.accept().expect("a connection");
        let mut reader = BufReader::new(stream);
        let head = reader.by_ref().lines().map_while(Result::ok);
        let head: Vec<_> = head.take_while(|line| !line.is_empty()).collect();
        let length = head.iter().find_map(|line| {
            let line = line.to_lowercase();
            line.strip_prefix("content-length:")?.trim().parse().ok()
        });
        let mut sent = vec![0; length.expect("a length")];
        reader.read_exact(&mut sent).expect("a body");
        let body = r#"{"answers": {"1": {"type": "noul", "noul": 0.0}}}"#;
        let size = body.len();
        let reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\n\r\n{body}");
        let sent = reader.get_mut().write_all(reply.as_bytes());
        sent.expect("sent");
    })
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-JUDGE-001"))]
#[test]
fn a_judge_only_looks_at_what_is_offered() {
    let household = Household::new();
    household.hook(&json!({
        "op": "save", "session": "earlier", "people": ["p_robin", "a_muninn"],
        "messages": [{"by": "p_robin", "text": "The kite is red"}],
    }));
    let count = |answer: &Value| text(answer)["entries"].as_array().map(Vec::len);
    let recall = call(1, "recall", json!({"question": "kite"}));

    let judge = stern_judge(&household);
    assert_eq!(count(&talk(&household, &[recall.clone()])[0]), Some(0));
    judge.join().expect("the judge");

    let judge = stern_judge(&household);
    let ready = household.run(&["ready"], "").1;
    assert!(ready.contains("yes  the judge answers"), "{ready}");
    judge.join().expect("the judge");

    // Nobody answers any more, so nothing is left out.
    let search = call(2, "search", json!({"query": "kite"}));
    let answers = talk(&household, &[recall, search]);
    assert_eq!(answers.iter().map(count).collect::<Vec<_>>(), [Some(1); 2]);
    let ready = household.run(&["ready"], "").1;
    assert!(ready.contains("NO   the judge answers"), "{ready}");
}
