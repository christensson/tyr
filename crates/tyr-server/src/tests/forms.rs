//! What a browser's session writes is a form's, whatever it sends (SW-EDIT-6).

use super::*;
use serde_json::{Value, json};

const SYS: &str = "SYS-BRK-1";
const CUSTOMER: &str = "tyr/brake-customer-reqs:CUS-BRK-3";

/// Who calls: a browser with its session's cookie, or a program with the API's token.
#[derive(Clone)]
struct Caller {
    port: u16,
    login: (&'static str, String),
}

impl Caller {
    /// The result of an operation that is not refused.
    async fn call(&self, op: &str, args: Value) -> Value {
        let (me, path) = (self.clone(), format!("/api/v1/projects/_/ops/{op}"));
        let a = blocking(move || {
            let origin = format!("http://127.0.0.1:{}", me.port);
            let headers = [
                (me.login.0, me.login.1.as_str()),
                ("Origin", &origin),
                ("Content-Type", "application/json"),
            ];
            http(me.port, "POST", &path, &headers, &args.to_string())
        })
        .await;
        assert_eq!(a.status, 200, "{op}: {}", a.body);
        serde_json::from_str::<Value>(&a.body).unwrap()["result"].take()
    }
}

/// <tyr-item id="9280678a-6b13-4bdb-8e10-36a9fee2c174" type="unittest">
/// A link that a browser's session writes with `link`, of one item or of the one left of
/// several, or with `create`, alone, in a list and of a document's text, counts as reviewed
/// only with the hash that its target has, which `ops/find` gives also for an item of another
/// project; with another one, an empty one or none it is written, waits for a review, and the
/// answer says why. The same calls with the API's token are reviewed as they are, also after a
/// browser's.
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn a_browsers_link_is_reviewed_only_against_the_hash_it_names() {
    let (_d, root) = example();
    let plain = root.join("requirements/software/plain.md");
    std::fs::write(&plain, "# Plain\n\nOne.\n\nTwo.\n\nThree.\n\nFour.\n").unwrap();
    let (port, token, auth, _hub) = serve(&root).await;
    let code = auth.new_code();
    let r = blocking(move || http(port, "GET", &format!("/auth?code={code}"), &[], "")).await;
    let cookie = (r.head.lines())
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .and_then(|c| c.split(';').next());
    let browser = Caller {
        port,
        login: ("Cookie", cookie.unwrap().to_string()),
    };
    let program = Caller {
        port,
        login: ("Authorization", format!("Bearer {token}")),
    };
    let found = async |name: &str| {
        let v = browser.call("find", json!({"words": name})).await;
        assert_eq!(
            v["items"].as_array().unwrap().len(),
            v["hashes"].as_array().unwrap().len()
        );
        v["hashes"][0].as_str().unwrap().to_string()
    };
    let (sys, customer) = (found(SYS).await, found(CUSTOMER).await);
    assert_eq!(
        browser.call("show", json!({"item": SYS})).await["hash"],
        sys.as_str()
    );

    let changed = Some("it changed since you chose it");
    let not_said = Some("the form did not say which text of it you saw");
    let key = |of_type: &str| {
        if of_type == "sys_req" {
            "SYS-BRK-#"
        } else {
            "SW-BRK-#"
        }
    };
    let mut n = 0;
    for (who, read, why) in [
        (&browser, None, not_said),
        (&browser, Some(""), not_said),
        (&browser, Some("0123456789abcdef"), changed),
        (&browser, Some("right"), None),
        (&program, None, None),
        (&program, Some("0123456789abcdef"), changed),
    ] {
        let hash = |of: &str| {
            read.map(|r| {
                if r == "right" {
                    of.to_string()
                } else {
                    r.into()
                }
            })
        };
        let one = |target: &str, of: &str, of_type: &str, title: &str| {
            let mut v = json!({"type": of_type, "title": title, "text": "It turns.",
                "link": [target], "fields": {"asil": "B", "key": key(of_type)}});
            if let Some(h) = hash(of) {
                v["links_read"] = json!([h]);
            }
            v
        };
        let with = |mut v: Value, more: Value| {
            v.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            v
        };
        let sw = "requirements/software/brake-sw.md";
        let text = ["One.", "Two.", "Three.", "Four."][n.min(3)];
        let mut said: Vec<(&str, Vec<String>, String)> = Vec::new();
        let texts = |v: &Value| -> Vec<String> {
            let all = v["to_review"].as_array().cloned();
            let all = all.unwrap_or_else(|| (v.get("to_review").cloned()).into_iter().collect());
            all.iter().map(|w| w.as_str().unwrap().into()).collect()
        };
        // Each into an item of its own, whose id says what its link recorded.
        for (what, args) in [
            (
                "alone",
                with(one(SYS, &sys, "sw_req", "Alone"), json!({"file": sw})),
            ),
            (
                "elsewhere",
                with(
                    one(CUSTOMER, &customer, "sys_req", "Elsewhere"),
                    json!({"file": "requirements/system/brake.md"}),
                ),
            ),
            (
                "listed",
                json!({"file": sw, "items": [one(SYS, &sys, "sw_req", "Listed")]}),
            ),
            ("prose", {
                let mut v = with(
                    one(SYS, &sys, "sw_req", "Of a text"),
                    json!({
                    "file": "requirements/software/plain.md",
                    "prose": text}),
                );
                v.as_object_mut().unwrap().remove("text");
                v
            }),
        ] {
            if what == "prose" && n > 3 {
                continue;
            }
            let v = who.call("create", args).await;
            let v = v["created"].get(0).cloned().unwrap_or(v);
            said.push((what, texts(&v), v["id"].as_str().unwrap().into()));
        }
        for (what, from) in [("link", json!("one")), ("left of several", json!(["one"]))] {
            let bare = json!({"type": "sw_req", "title": what, "file": sw, "fields": {"asil": "B", "key": key("sw_req")}});
            let id = program.call("create", bare).await["id"].clone();
            let from = if from.is_array() {
                json!([id])
            } else {
                id.clone()
            };
            let mut args = json!({"from": from, "to": SYS, "unreviewed": false});
            if let Some(h) = hash(&sys) {
                args["to_read"] = h.into();
            }
            if what != "link" {
                args["expected"] = json!([program.call("show", json!({"item": id})).await["hash"]]);
            }
            let v = who.call("link", args).await;
            said.push((what, texts(&v), id.as_str().unwrap().into()));
        }
        n += 1;
        let list = program
            .call("review", json!({"list": true, "limit": 200}))
            .await;
        for (what, texts, id) in said {
            let case = format!("{what}, {read:?}, {}: {texts:?}", who.login.0);
            match why {
                Some(why) => assert!(texts.len() == 1 && texts[0].ends_with(why), "{case}"),
                None => assert!(texts.is_empty(), "{case}"),
            }
            let waits = list["links"]
                .as_array()
                .unwrap()
                .iter()
                .any(|l| l["item"]["id"] == *id);
            assert_eq!(waits, why.is_some(), "{case}");
        }
    }
}
