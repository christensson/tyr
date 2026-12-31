//! The tests of the first page.

use tyr_core::api::how_far::Counted;

use super::*;

/// <tyr-item id="ff4d364b-8053-42ea-ab17-95b2f448b94f" type="unittest">
/// Each number of the first page is a link with an address of its own, which read back opens the
/// place it names: Search with the query as it is, Check's problems, coverage or results, or
/// Review, each in the project the page is of; a number of a run names the rows it counts.
/// <tyr-link type="verifies" target="cf4f121b-5a57-48ab-ba0a-a46ad6781227"></tyr-link>
/// <tyr-link type="verifies" target="afbdabbf-57bc-4d50-a06e-cfd9671693ff"></tyr-link>
/// </tyr-item>
#[test]
fn each_number_has_an_address() {
    let ids = ["demo/v007".to_string()];
    let query = r#"type == "sw_req" && !("status" in fields)"#;
    let of = |open: Open| {
        let to = opens(&open, "demo/v007");
        let url = to.url();
        let (path, search) = url.split_at(url.find('?').unwrap_or(url.len()));
        assert_eq!(Route::parse(path, search, &ids, "x"), to, "{url}");
        (to.persp, to.q, to.view, url)
    };
    let (persp, q, _, _) = of(Open::Search(query.into()));
    assert_eq!((persp, q.as_deref()), (Persp::Search, Some(query)));
    for (open, url) in [
        (Open::Problems, "/p/demo/v007/check"),
        (Open::Coverage, "/p/demo/v007/check?view=coverage"),
        (Open::Results(None), "/p/demo/v007/check?view=results"),
        (
            Open::Results(Counted::read("2|not concluded||Test results")),
            "/p/demo/v007/check?q=2%7Cnot%20concluded%7C%7CTest%20results&view=results",
        ),
        (Open::Review, "/p/demo/v007/review"),
    ] {
        assert_eq!(of(open).3, url);
    }
    // Check shows the view its address names.
    let check = include_str!("../check.rs");
    assert!(check.contains("(view(RESULTS), view(COVERAGE))"));
}

/// <tyr-item id="a871f0f4-592c-42a6-8e00-6b937810d464" type="unittest">
/// The first page draws what the core said, with no word of a run or a count of its own, and
/// never the answer about another project or other files; an answer to an earlier question than
/// the present one gets the doubt that the results of a run get.
/// <tyr-link type="verifies" target="afbdabbf-57bc-4d50-a06e-cfd9671693ff"></tyr-link>
/// </tyr-item>
#[test]
fn the_first_page_draws_what_the_core_said() {
    let code = include_str!("../overview.rs");
    for word in ["not run", "Covered", "Decided", "judged", "out of date"] {
        assert!(!code.contains(word), "{word}");
    }
    let other = "if now.with(|n| results::about(n) != results::about(asked)) => None";
    assert!(code.contains(other));
    let lines = &code[code.find("let lines = memo").unwrap()..];
    let lines = &lines[..lines.find("let info = memo").unwrap()];
    assert!(lines.contains("results::doubt(asked, n,") && lines.contains(".later(page.at,"));
}
