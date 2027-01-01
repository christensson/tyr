//! One headless Chrome for the browser tests, and what a test does in its windows: find a
//! control by the name a screen reader gets, press it, type, hold a write on its way, and wait
//! for a state of the page or of a file. Spoken to over its own protocol (a WebSocket).
//!
//! No step waits for a time: each waits for what comes next, and after [`LIMIT`] the test
//! fails with what was awaited and what the page showed.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tungstenite::{Message, WebSocket};

/// How long one step may take before the test fails: only a hang takes so long.
pub const LIMIT: Duration = Duration::from_secs(30);
/// Between two looks at what a step waits for.
const LOOK: Duration = Duration::from_millis(20);

/// Starts Chrome ($1) with the new profile $2 and ends it, and removes the profile, when its
/// own input ends: that is when the tests' process has ended, however it did. `timeout` passes
/// the signal on to all of Chrome's processes, and kills what doesn't heed it. Its home, its
/// temporary files and its session bus are not the user's: Chrome opens its key store and crash
/// settings there, whatever its profile. A file `ended` says that Chrome has ended.
const KEEPER: &str = r#"
trap : INT TERM HUP
mkdir "$2/tmp" "$2/home"
unset XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME XDG_STATE_HOME XDG_RUNTIME_DIR
export TMPDIR="$2/tmp" HOME="$2/home" DBUS_SESSION_BUS_ADDRESS=disabled:
(
  trap 'kill $chrome' TERM
  timeout -k 10 3600 "$1" --headless=new --user-data-dir="$2" --remote-debugging-port=0 \
    --no-first-run --no-default-browser-check --disable-background-networking \
    --disable-component-update --disable-sync --disable-extensions --disable-breakpad \
    --disable-gpu --password-store=basic --mute-audio --window-size=1600,1200 \
    --disable-background-timer-throttling --disable-renderer-backgrounding \
    --disable-backgrounding-occluded-windows about:blank \
    < /dev/null > /dev/null 2> "$2/chrome.log" &
  chrome=$!
  wait $chrome
  wait $chrome
  : > "$2/ended"
) &
kept=$!
read -r _
kill $kept
wait $kept
for _ in 1 2 3 4 5 6 7 8 9 10; do
  rm -rf "$2" && break
  sleep 0.2
done
"#;

/// The one Chrome of this run of the tests.
struct Running {
    port: u16,
    /// The path of its WebSocket.
    path: String,
    /// The shell of [`KEEPER`], whose input ends with this process.
    _keeper: Child,
}

/// Whether the text shown within `scope` (CSS) holds `text`, for the page to say.
fn holding(scope: &str, text: &str) -> String {
    format!(
        "[...document.querySelectorAll({})].some(e => e.innerText.replace(/\\s+/g, ' ').includes({}))",
        json!(scope),
        json!(text)
    )
}

/// Looks until `f` finds something; after [`LIMIT`] fails with `what` was awaited and what
/// `shown` says.
fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>, shown: impl FnOnce() -> String) -> T {
    let start = Instant::now();
    loop {
        if let Some(t) = f() {
            return t;
        }
        if start.elapsed() > LIMIT {
            panic!("waited {LIMIT:?} for {what}; there was: {}", shown());
        }
        std::thread::sleep(LOOK);
    }
}

fn running() -> &'static Running {
    // A start that failed fails every test at once.
    static CHROME: OnceLock<Result<Running, String>> = OnceLock::new();
    let r = CHROME.get_or_init(start);
    r.as_ref().unwrap_or_else(|e| panic!("{e}"))
}

// The shell of a Chrome that started ends with this process: nobody is left to wait for it.
#[allow(clippy::zombie_processes)]
fn start() -> Result<Running, String> {
    let program = crate::program::program()?;
    // Its own profile, never the user's; the shell removes it. In `/tmp` whatever `TMPDIR`
    // says: Chrome ends where the path of a socket in it is longer than 107 bytes.
    let profile = tempfile::Builder::new()
        .prefix("tyr-chrome-")
        .tempdir_in("/tmp")
        .unwrap()
        .keep();
    let mut keeper = Command::new("sh")
        .args(["-c", KEEPER, "sh"])
        .args([&program, &profile])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // Written once Chrome listens: its port, and the path of its WebSocket.
    let listens = || {
        let text = std::fs::read_to_string(profile.join("DevToolsActivePort")).ok()?;
        let (port, path) = text.trim_end().split_once('\n')?;
        let port = port.parse().ok()?;
        connect(port, path)?;
        Some((port, path.to_string()))
    };
    let begun = Instant::now();
    loop {
        if let Some((port, path)) = listens() {
            return Ok(Running {
                port,
                path,
                _keeper: keeper,
            });
        }
        let ended = profile.join("ended").exists();
        if ended || begun.elapsed() > LIMIT {
            let said = std::fs::read_to_string(profile.join("chrome.log")).unwrap_or_default();
            let what = match ended {
                true => "ended before it listened".to_string(),
                false => format!("wrote no port file in {LIMIT:?}"),
            };
            drop(keeper.stdin.take());
            let _ = keeper.wait();
            return Err(format!("{} {what}; it said: {said}", program.display()));
        }
        std::thread::sleep(LOOK);
    }
}

fn connect(port: u16, path: &str) -> Option<WebSocket<TcpStream>> {
    let stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(LIMIT)).ok()?;
    let url = format!("ws://127.0.0.1:{port}{path}");
    Some(tungstenite::client::client(url, stream).ok()?.0)
}

/// A test's own part of Chrome: cookies and storage apart from the other tests', and gone with
/// its connection.
pub struct Chrome {
    socket: RefCell<WebSocket<TcpStream>>,
    next: Cell<u64>,
    /// Events read while an answer was awaited.
    events: RefCell<VecDeque<Value>>,
    context: Value,
    /// What is awaited, for the message when Chrome no longer answers.
    awaited: RefCell<String>,
}

impl Chrome {
    pub fn new() -> Chrome {
        let r = running();
        let socket = connect(r.port, &r.path).expect("Chrome no longer answers");
        let mut chrome = Chrome {
            socket: RefCell::new(socket),
            next: Cell::new(0),
            events: RefCell::default(),
            context: Value::Null,
            awaited: RefCell::new("a page of its own".into()),
        };
        let made = chrome.ask(
            "",
            "Target.createBrowserContext",
            json!({"disposeOnDetach": true}),
        );
        chrome.context = made.unwrap()["browserContextId"].clone();
        chrome
    }

    /// Asks Chrome, in the window `session` if one is named; its refusal as the error.
    fn ask(&self, session: &str, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next.get() + 1;
        self.next.set(id);
        let mut m = json!({"id": id, "method": method, "params": params});
        if !session.is_empty() {
            m["sessionId"] = json!(session);
        }
        let sent = Message::text(m.to_string());
        self.socket.borrow_mut().send(sent).unwrap();
        loop {
            let v = self.read(method);
            if v["id"] == id {
                return match v.get("error") {
                    Some(e) => Err(format!("{method}: {e}")),
                    None => Ok(v["result"].clone()),
                };
            }
            if v.get("id").is_none() {
                self.events.borrow_mut().push_back(v);
            }
        }
    }

    fn read(&self, what: &str) -> Value {
        loop {
            match self.socket.borrow_mut().read() {
                Ok(Message::Text(t)) => return serde_json::from_str(&t).unwrap(),
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    panic!(
                        "waited {LIMIT:?} for Chrome's answer to {what}, while waiting for {}",
                        self.awaited.borrow()
                    )
                }
                Err(e) => panic!("Chrome ended while asked {what}: {e}"),
            }
        }
    }

    /// A new window (a tab of its own) at `url`.
    pub fn window(&self, url: &str) -> Window<'_> {
        let target = json!({"url": "about:blank", "browserContextId": self.context});
        let made = self.ask("", "Target.createTarget", target).unwrap();
        let to = json!({"targetId": made["targetId"], "flatten": true});
        let session = self.ask("", "Target.attachToTarget", to).unwrap()["sessionId"]
            .as_str()
            .unwrap()
            .to_string();
        let w = Window {
            chrome: self,
            session,
        };
        // The keyboard is in every window, also in one that isn't in front.
        w.ask(
            "Emulation.setFocusEmulationEnabled",
            json!({"enabled": true}),
        );
        w.open(url);
        w
    }
}

pub struct Window<'a> {
    chrome: &'a Chrome,
    session: String,
}

/// A write that is on its way from a window and hasn't left Chrome.
#[must_use]
pub struct Held<'a> {
    window: &'a Window<'a>,
    request: Value,
}

impl Held<'_> {
    /// Lets it go on to the server.
    pub fn release(self) {
        let w = self.window;
        w.ask("Fetch.continueRequest", json!({"requestId": self.request}));
        w.ask("Fetch.disable", json!({}));
    }
}

impl Window<'_> {
    fn ask(&self, method: &str, params: Value) -> Value {
        let r = self.chrome.ask(&self.session, method, params);
        r.unwrap_or_else(|e| panic!("{e}"))
    }

    pub fn open(&self, url: &str) {
        self.ask("Page.navigate", json!({"url": url}));
    }

    /// What `js` gives; `None` also while a page is still coming.
    fn js(&self, js: &str) -> Option<Value> {
        let args = json!({"expression": js, "returnByValue": true});
        let r = self.chrome.ask(&self.session, "Runtime.evaluate", args);
        r.ok()?["result"].get("value").cloned()
    }

    /// Whether `js` holds.
    fn holds(&self, js: &str) -> bool {
        self.js(js) == Some(json!(true))
    }

    fn shown(&self) -> String {
        let text = self.js("location.href + '\\n' + document.body.innerText");
        let text = text.and_then(|v| Some(v.as_str()?.to_string()));
        text.unwrap_or_else(|| "no page".into())
    }

    /// Waits until `f` finds `what`.
    fn until<T>(&self, what: &str, f: impl FnMut() -> Option<T>) -> T {
        *self.chrome.awaited.borrow_mut() = what.to_string();
        until(what, f, || self.shown())
    }

    /// Waits until the text shown within `scope` (CSS) holds `text`.
    pub fn shows(&self, scope: &str, text: &str) {
        self.until(&format!("“{text}” in {scope}"), || {
            self.holds(&holding(scope, text)).then_some(())
        });
    }

    /// Waits until `scope`, still there, holds `text` no more.
    pub fn drops(&self, scope: &str, text: &str) {
        let js = format!(
            "!!document.querySelector({}) && !{}",
            json!(scope),
            holding(scope, text)
        );
        self.until(&format!("no “{text}” in {scope}"), || {
            self.holds(&js).then_some(())
        });
    }

    /// The one control of `role` within `scope` whose name, as a screen reader gets it, is
    /// `name`, as an object of the page; `None` while there is none, or more than one.
    fn find(&self, scope: &str, role: &str, name: &str) -> Option<Value> {
        let ask = |method, params| self.chrome.ask(&self.session, method, params).ok();
        let js = json!({"expression": format!("document.querySelector({})", json!(scope))});
        let within = ask("Runtime.evaluate", js)?["result"]["objectId"].clone();
        let query = json!({"objectId": within.as_str()?, "role": role, "accessibleName": name});
        let found = ask("Accessibility.queryAXTree", query)?;
        let mut nodes = (found["nodes"].as_array()?.iter()).filter(|n| n["ignored"] != true);
        let (Some(node), None) = (nodes.next(), nodes.next()) else {
            return None;
        };
        let node = json!({"backendNodeId": node["backendDOMNodeId"]});
        Some(ask("DOM.resolveNode", node)?["object"]["objectId"].clone())
    }

    /// Runs `body` on that control once it is there and can be used; `body` says whether it
    /// did. One step of the page, so that nothing is drawn anew in between.
    fn on(&self, scope: &str, role: &str, name: &str, body: &str) {
        let f = format!(
            "function() {{ if (!this.isConnected || this.disabled) return false; this.focus(); \
             if (document.activeElement !== this) return false; {body} return true; }}"
        );
        self.until(&format!("the {role} “{name}” in {scope}"), || {
            let on = self.find(scope, role, name)?;
            let args = json!({"objectId": on, "functionDeclaration": f, "returnByValue": true});
            let call = self
                .chrome
                .ask(&self.session, "Runtime.callFunctionOn", args);
            (call.ok()?["result"]["value"] == true).then_some(())
        });
    }

    /// Presses the button `name` within `scope`.
    pub fn press(&self, scope: &str, name: &str) {
        self.on(scope, "button", name, "this.click();");
    }

    /// Types `text` over what the text box `name` holds, as the keyboard does.
    pub fn fill(&self, scope: &str, role: &str, name: &str, text: &str) {
        let all = "this.select ? this.select() : getSelection().selectAllChildren(this);";
        self.on(scope, role, name, all);
        self.ask("Input.insertText", json!({"text": text}));
    }

    /// Presses Enter where the keyboard is.
    pub fn enter(&self) {
        for (kind, text) in [("keyDown", "\r"), ("keyUp", "")] {
            let key = json!({"type": kind, "key": "Enter", "code": "Enter", "text": text,
                "windowsVirtualKeyCode": 13});
            self.ask("Input.dispatchKeyEvent", key);
        }
    }

    /// Presses the letter `key` where the keyboard is, with Shift where it is a capital.
    pub fn letter(&self, key: char) {
        let code = format!("Key{}", key.to_ascii_uppercase());
        let shift = if key.is_ascii_uppercase() { 8 } else { 0 };
        for (kind, text) in [("keyDown", key.to_string()), ("keyUp", String::new())] {
            let key = json!({"type": kind, "key": key, "code": code, "text": text,
                "modifiers": shift, "windowsVirtualKeyCode": key.to_ascii_uppercase() as u32});
            self.ask("Input.dispatchKeyEvent", key);
        }
    }

    /// Waits until the keyboard is on the control named `name`.
    pub fn keyboard_on(&self, name: &str) {
        let js = format!(
            "document.activeElement?.innerText?.trim() === {}",
            json!(name)
        );
        self.until(&format!("the keyboard on “{name}”"), || {
            self.holds(&js).then_some(())
        });
    }

    /// Does `press`, and keeps the call of `op` it makes from leaving until it is released:
    /// what happens on the disk in between happens after the press and before the write.
    pub fn hold(&self, op: &str, press: impl FnOnce()) -> Held<'_> {
        let pattern = json!([{"urlPattern": format!("*/ops/{op}")}]);
        self.ask("Fetch.enable", json!({"patterns": pattern}));
        press();
        let request = self.until(&format!("the call of {op}"), || {
            // Answers bring the events before them.
            self.ask("Runtime.evaluate", json!({"expression": "0"}));
            let mut events = self.chrome.events.borrow_mut();
            let at = events.iter().position(|e| {
                e["method"] == "Fetch.requestPaused" && e["sessionId"] == *self.session
            })?;
            Some(events.remove(at)?["params"]["requestId"].clone())
        });
        Held {
            window: self,
            request,
        }
    }

    /// Waits until `file` holds what `is` looks for.
    pub fn file(&self, file: &Path, what: &str, is: impl Fn(&str) -> bool) {
        let read = || std::fs::read_to_string(file).unwrap_or_default();
        until(
            &format!("{what} in the file"),
            || is(&read()).then_some(()),
            || format!("{}\n--- and on the page ---\n{}", read(), self.shown()),
        );
    }
}
