//! The real binary over stdin and stdout, in both protocol eras.

use marks_core::profiles::{Library, ProfileSeed};
use marks_core::store::{NewBookmark, lock};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

const ERA_NEW: &str = "2026-07-28";
const ERA_OLD: &str = "2025-11-25";
const SEED: ProfileSeed = ProfileSeed {
    name: "Personal",
    initials: "PE",
};

/// A folder of its own for the database and its profiles, deleted on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("marks-cli-mcp-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }

    fn db(&self) -> PathBuf {
        self.0.join("marks.db")
    }

    fn library(&self) -> Library {
        Library::open(&self.db(), &SEED).unwrap()
    }

    fn marks(&self, locale: &str, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_marks"));
        command
            .env("MARKS_DB", self.db())
            .env("MARKS_LOCALE", locale)
            .args(args);
        command
    }

    /// Creates the database, if missing, with one bookmark more.
    fn add(&self, url: &str, title: &str, tag: &str) {
        let out = self
            .marks("en", &["add", url, "--title", title, "--tag", tag])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A running `marks mcp` and the client's side of the conversation.
struct Session {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    last_id: i64,
    /// Whether requests carry the new era's `_meta`.
    meta: bool,
}

impl Session {
    fn start(dir: &TempDir, locale: &str, args: &[&str]) -> Self {
        let mut child = dir
            .marks(locale, args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            stdin: child.stdin.take().unwrap(),
            stdout: BufReader::new(child.stdout.take().unwrap()),
            child,
            last_id: 0,
            meta: true,
        }
    }

    fn new(dir: &TempDir) -> Self {
        Self::start(dir, "en", &["mcp"])
    }

    fn send(&mut self, message: &Value) {
        writeln!(self.stdin, "{message}").unwrap();
    }

    /// The answer to one request. Every line read must be JSON: anything else breaks a client.
    fn request(&mut self, method: &str, mut params: Value) -> Value {
        self.last_id += 1;
        if self.meta {
            params["_meta"] = json!({
                "io.modelcontextprotocol/protocolVersion": ERA_NEW,
                "io.modelcontextprotocol/clientInfo": {"name": "test", "version": "1"},
                "io.modelcontextprotocol/clientCapabilities": {},
            });
        }
        self.send(
            &json!({"jsonrpc": "2.0", "id": self.last_id, "method": method, "params": params}),
        );
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        let answer: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line:?}"));
        assert_eq!(answer["id"], self.last_id, "{answer}");
        answer
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        let answer = self.request("tools/call", json!({"name": tool, "arguments": arguments}));
        assert!(answer["result"].is_object(), "{answer}");
        answer["result"].clone()
    }

    /// The structured content of a call that must work.
    fn ok(&mut self, tool: &str, arguments: Value) -> Value {
        let result = self.call(tool, arguments);
        assert_eq!(result["isError"], false, "{result}");
        result["structuredContent"].clone()
    }

    /// The text of a call that must fail.
    fn err(&mut self, tool: &str, arguments: Value) -> String {
        let result = self.call(tool, arguments);
        assert_eq!(result["isError"], true, "{result}");
        result["content"][0]["text"].as_str().unwrap().to_string()
    }

    /// Closes stdin: nothing else on stdout or stderr, and exit code 0.
    fn finish(mut self) {
        drop(self.stdin);
        let (mut out, mut err) = (String::new(), String::new());
        self.stdout.read_to_string(&mut out).unwrap();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut err)
            .unwrap();
        assert_eq!((out.as_str(), err.as_str()), ("", ""));
        assert_eq!(self.child.wait().unwrap().code(), Some(0));
    }
}

#[test]
fn speaks_both_protocol_eras() {
    let dir = TempDir::new("eras");
    dir.add("https://example.com/a", "Rust ownership", "rust");

    let mut new = Session::new(&dir);
    let answer = new.request("server/discover", json!({}));
    let versions = answer["result"]["supportedVersions"].as_array().unwrap();
    assert!(versions.contains(&json!(ERA_NEW)), "{answer}");
    assert_eq!(new.ok("list_tags", json!({}))["total"], 1);
    new.finish();

    let mut old = Session::new(&dir);
    old.meta = false;
    let answer = old.request(
        "initialize",
        json!({
            "protocolVersion": ERA_OLD,
            "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"},
        }),
    );
    assert_eq!(answer["result"]["protocolVersion"], ERA_OLD, "{answer}");
    assert_eq!(answer["result"]["serverInfo"]["name"], "marks", "{answer}");
    old.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    assert_eq!(old.ok("list_tags", json!({}))["total"], 1);
    old.finish();
}

#[test]
fn lists_exactly_three_read_only_tools() {
    let dir = TempDir::new("tools");
    let mut s = Session::new(&dir);
    let answer = s.request("tools/list", json!({}));
    let mut tools = answer["result"]["tools"].as_array().unwrap().clone();
    tools.sort_by_key(|t| t["name"].to_string());
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["list_tags", "read_bookmark", "search_bookmarks"]);
    for tool in &tools {
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{tool}");
        assert!(tool["description"].as_str().unwrap().len() > 20, "{tool}");
        assert_eq!(tool["inputSchema"]["additionalProperties"], false, "{tool}");
        // Some clients refuse an object schema without it, even for a tool with no input.
        assert!(tool["inputSchema"]["properties"].is_object(), "{tool}");
    }
    let limit = &tools[2]["inputSchema"]["properties"]["limit"];
    assert_eq!(
        (&limit["minimum"], &limit["maximum"], &limit["default"]),
        (&json!(1), &json!(50), &json!(10)),
        "{limit}"
    );
    s.finish();
}

#[test]
fn searches_and_reads() {
    let dir = TempDir::new("read");
    dir.add("https://example.com/a", "Rust ownership", "rust");
    // No other process has it open: a write would reach the file itself, not only the WAL.
    let before = std::fs::read(dir.db()).unwrap();
    let mut s = Session::new(&dir);
    let found = s.ok("search_bookmarks", json!({"query": "rust"}));
    assert_eq!(found["profile"], "Personal");
    assert_eq!(found["results"].as_array().unwrap().len(), 1, "{found}");
    // Out of range, the limit goes to the nearest end.
    for limit in [-1, 0, 500] {
        let found = s.ok("search_bookmarks", json!({"query": "rust", "limit": limit}));
        assert_eq!(found["results"].as_array().unwrap().len(), 1, "{limit}");
    }
    let id = &found["results"][0]["id"];
    let result = s.call("read_bookmark", json!({"id": id}));
    let page = &result["structuredContent"];
    assert!(
        page["markdown"]
            .as_str()
            .unwrap()
            .contains("Rust ownership"),
        "{page}"
    );
    assert_eq!(page["next_offset"], Value::Null);
    let text = result["content"][0]["text"].as_str().unwrap();
    assert_eq!(&serde_json::from_str::<Value>(text).unwrap(), page);
    s.finish();
    assert!(
        std::fs::read(dir.db()).unwrap() == before,
        "the file changed"
    );
}

#[test]
fn errors_are_tool_results() {
    let dir = TempDir::new("errors");
    dir.add("https://example.com/a", "Rust ownership", "rust");
    let mut s = Session::new(&dir);
    let missing = s.err("read_bookmark", json!({"id": 99}));
    assert!(missing.contains("bookmark not found"), "{missing}");
    let no_query = s.err("search_bookmarks", json!({}));
    assert!(no_query.contains("query"), "{no_query}");
    for (tool, arguments) in [
        ("search_bookmarks", json!({"query": "rust", "profile": "x"})),
        ("read_bookmark", json!({"id": 1, "profile": "x"})),
        ("list_tags", json!({"profile": "x"})),
    ] {
        let extra = s.err(tool, arguments);
        assert!(extra.contains("profile"), "{extra}");
    }
    s.finish();

    let mut es = Session::start(&dir, "es", &["mcp"]);
    let missing = es.err("read_bookmark", json!({"id": 99}));
    assert!(missing.contains("bookmark no encontrado"), "{missing}");
    es.finish();
}

#[test]
fn starts_without_a_database() {
    let dir = TempDir::new("missing");
    let mut s = Session::new(&dir);
    assert!(s.request("server/discover", json!({}))["result"].is_object());
    let err = s.err("list_tags", json!({}));
    assert!(err.contains("Open marks once"), "{err}");
    s.finish();
    assert!(!dir.0.exists());
}

#[test]
fn profile_is_fixed_by_the_command_line() {
    let dir = TempDir::new("profile");
    dir.add("https://example.com/home", "casa", "home");
    {
        let library = dir.library();
        let work = library.create("Work", "WO").unwrap().id;
        let store = library.store(work).unwrap();
        lock(&store)
            .unwrap()
            .add(NewBookmark {
                url: "https://example.com/work".into(),
                title: Some("oficina".into()),
                ..Default::default()
            })
            .unwrap();
    }
    let mut s = Session::start(&dir, "en", &["mcp", "--profile", "Work"]);
    let found = s.ok("search_bookmarks", json!({"query": "oficina"}));
    assert_eq!(found["profile"], "Work");
    assert_eq!(found["results"].as_array().unwrap().len(), 1);
    let other = s.ok("search_bookmarks", json!({"query": "casa"}));
    assert_eq!(other["results"], json!([]));
    s.finish();

    let mut s = Session::start(&dir, "en", &["mcp", "--profile", "Nope"]);
    let err = s.err("list_tags", json!({}));
    assert!(err.contains("profile not found"), "{err}");
    s.finish();
}

#[test]
fn each_call_opens_the_database_again() {
    let dir = TempDir::new("reopen");
    let other = TempDir::new("reopen-other");
    dir.add("https://example.com/a", "antes", "old");
    other.add("https://example.com/b", "despues", "new");
    let remove = || {
        for name in ["marks.db", "marks.db-wal", "marks.db-shm"] {
            let _ = std::fs::remove_file(dir.0.join(name));
        }
    };
    let mut s = Session::new(&dir);
    assert_eq!(s.ok("list_tags", json!({}))["tags"][0]["tag"], "old");
    remove();
    std::fs::copy(other.db(), dir.db()).unwrap();
    assert_eq!(s.ok("list_tags", json!({}))["tags"][0]["tag"], "new");
    remove();
    let err = s.err("list_tags", json!({}));
    assert!(err.contains("Open marks once"), "{err}");
    s.finish();
}

#[test]
fn closing_stdin_ends_it() {
    let dir = TempDir::new("close");
    Session::new(&dir).finish();
}
