//! Derived fields (ADR 0026).

use super::*;

/// The brake example with a document field `domain`, an item field `sequence` and three
/// derived fields on software requirements: a key-like `ref`, a number and a text.
fn derived_example() -> Example {
    let ex = example();
    let model = ex.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let text = text
        .replace(
            "      - {name: latency_ms, type: {type: float, min: 0}}\n",
            concat!(
                "      - {name: latency_ms, type: {type: float, min: 0}}\n",
                "      - {name: sequence, type: int}\n",
                "      - {name: ref, derive: 'COMB-{doc.domain}-{pad(sequence, 3)}', unique: true}\n",
                "      - {name: budget, type: float, derive: '{latency_ms * 2 + sequence}'}\n",
                "      - {name: label, derive: '{asil + \"/\" + status}'}\n",
            ),
        )
        .replace(
            "    - {name: owner, type: string}\n",
            "    - {name: owner, type: string}\n    - {name: domain, type: string}\n",
        );
    std::fs::write(&model, text).unwrap();
    let p = ex.path();
    assert_eq!(
        tyr(
            p,
            &["set", "requirements/software/brake-sw.md", "domain=BRK"]
        )
        .code,
        0
    );
    assert_eq!(tyr(p, &["set", "SW-BRK-1", "sequence=7"]).code, 0);
    assert_eq!(tyr(p, &["set", "SW-BRK-2", "sequence=12"]).code, 0);
    ex
}

/// <tyr-item id="3a8e5c1f-9b2d-4e70-8f46-2c7d1a9e5b03" type="integrationtest">
/// Derived values are read like stored ones: by `list` (select and query), `show` (JSON
/// `derived`, text `name =`) and `tyr model`; a change to the document's field changes them
/// without a change to the items.
/// <tyr-link type="verifies" target="05c2220d-d174-437a-a0d3-4c2d3b1c4648"></tyr-link>
/// </tyr-item>
#[test]
fn derived_values_read_like_stored_ones() {
    let ex = derived_example();
    let p = ex.path();
    let r = tyr(
        p,
        &[
            "list",
            "--type",
            "sw_req",
            "--select",
            "key,ref,budget,label",
        ],
    );
    assert_eq!(
        r.stdout, "SW-BRK-1\tCOMB-BRK-007\t27.0\tD/approved\nSW-BRK-2\tCOMB-BRK-012\t-\tB/draft\n",
        "{}",
        r.stderr
    );
    let r = tyr(p, &["list", "--query", "budget > 20.0", "--select", "key"]);
    assert_eq!(r.stdout, "SW-BRK-1\n");
    let j = tyr(p, &["show", "SW-BRK-1", "--format", "json"]).json();
    assert_eq!(j["fields"]["ref"], json!("COMB-BRK-007"));
    assert_eq!(j["derived"], json!(["ref", "budget", "label"]));
    let r = tyr(p, &["show", "SW-BRK-1"]);
    assert!(
        r.stdout.contains("\n  ref =       COMB-BRK-007\n"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("\n  sequence:   7\n"), "{}", r.stdout);
    let r = tyr(p, &["model"]);
    assert!(
        r.stdout
            .contains("ref: derived: COMB-{doc.domain}-{pad(sequence, 3)} (unique)"),
        "{}",
        r.stdout
    );
    let before = read(p, "requirements/software/brake-sw.md");
    tyr(
        p,
        &["set", "requirements/software/brake-sw.md", "domain=CHS"],
    );
    let after = read(p, "requirements/software/brake-sw.md");
    assert_eq!(
        before.replace("domain=\"BRK\"", "domain=\"CHS\""),
        after,
        "only the document's field changed"
    );
    let r = tyr(
        p,
        &[
            "list",
            "--query",
            "ref.startsWith(\"COMB-CHS\")",
            "--select",
            "ref",
        ],
    );
    assert_eq!(r.stdout, "COMB-CHS-007\nCOMB-CHS-012\n");
    let r = tyr(p, &["info"]);
    assert!(r.stdout.contains(", derived values "), "{}", r.stdout);
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("0 errors"), "{}", r.stdout);
    // A reference may name an item by a derived key; writing its id instead changes no
    // review fingerprint, so a reviewed link stays as it is.
    let r = tyr(
        p,
        &[
            "set",
            "SW-BRK-1",
            "--replace",
            "within 10 ms",
            "--with",
            "within 10 ms, as <tyr-ref target=\"COMB-CHS-012\"/> needs",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    tyr(p, &["review", "1cb97a70", "--to", "SW-BRK-1"]);
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("names SW-BRK-2 by key"), "{}", r.stdout);
    tyr(p, &["check", "--fix"]);
    assert!(
        read(p, "requirements/software/brake-sw.md")
            .contains("<tyr-ref target=\"53f01fb8-6050-41b0-82f1-4868135b4f67\">[SW-BRK-2]")
    );
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("to SW-BRK-1 is suspect"), "{}", r.stdout);
}

/// <tyr-item id="c7f2a9d4-1e6b-4038-95ac-7b3e0d2f8c61" type="integrationtest">
/// Derived fields are never written: `set` and `create` refuse them with the fields to
/// set instead; `check` reports a written one (`--fix` removes it, but not from two items with
/// one id), one that cannot be computed and a derived unique value two items share.
/// <tyr-link type="verifies" target="9286a9e8-96a3-4909-a4e0-a84845168d3f"></tyr-link>
/// <tyr-link type="verifies" target="eaede578-f54c-499c-a81b-9114fd9d7c3f"></tyr-link>
/// </tyr-item>
#[test]
fn derived_fields_are_never_written() {
    let ex = derived_example();
    let p = ex.path();
    let r = tyr(p, &["set", "SW-BRK-1", "ref=X"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains(
            "field 'ref' is derived (COMB-{doc.domain}-{pad(sequence, 3)}), never written; set the document's domain or sequence instead"
        ),
        "{}",
        r.stderr
    );
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/brake-sw.md",
            "--title",
            "T",
            "-f",
            "asil=A",
            "-f",
            "key=SW-BRK-9",
            "-f",
            "budget=1",
        ],
    );
    assert!(
        r.stderr.contains("field 'budget' is derived"),
        "{}",
        r.stderr
    );

    // Written by hand: an error, which --fix removes.
    let f = "requirements/software/brake-sw.md";
    let text = read(p, f).replace(
        "type=\"sw_req\" asil=\"B\" status=\"draft\"",
        "type=\"sw_req\" asil=\"B\" status=\"draft\" label=\"x\"",
    );
    // Which of two items with one id is meant is not known: both stay as they are.
    let (one, two) = (
        "8b8e724f-75cb-4fca-b665-e6c6a4643fa8\"",
        "53f01fb8-6050-41b0-82f1-4868135b4f67\"",
    );
    let twice = text.replace(one, &format!("{two} label=\"y\""));
    assert_ne!(twice, text);
    std::fs::write(path(p, f), &twice).unwrap();
    let r = tyr(p, &["check", "--fix"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains("error[duplicate-id]"), "{}", r.stdout);
    assert_eq!(read(p, f), twice);

    std::fs::write(path(p, f), &text).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("error[written-derived-field]: SW-BRK-2: field 'label' is derived ({asil + \"/\" + status}): the value written here is ignored; remove it"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["check", "--fix"]);
    assert!(
        r.stdout.contains(&format!(
            "{f}: removed 1 value written under a derived field's name"
        )),
        "{}",
        r.stdout
    );
    assert!(!read(p, f).contains("label="));

    // The same derived unique value twice; and one that cannot be computed.
    tyr(p, &["set", "SW-BRK-2", "sequence=7"]);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("error[duplicate-unique-value]: SW-BRK-2: derived field 'ref' must be unique, but 'COMB-BRK-007' is also used by 8b8e724f at"),
        "{}",
        r.stdout
    );
    let model = path(p, "tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap().replace(
        "'{latency_ms * 2 + sequence}'",
        "'{latency_ms / (sequence - 7.0)}'",
    );
    std::fs::write(&model, m).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("SW-BRK-1: derived field 'budget' "),
        "{}",
        r.stdout
    );
}
