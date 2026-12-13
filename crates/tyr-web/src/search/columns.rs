//! Search's columns: the order its headings sort the matches in (`list`'s `sort`, ADR
//! 0042), with the core's comparator for the words the index matches; the added columns'
//! order and every column's width but Title's, which takes the rest.

use std::collections::HashMap;

use leptos::prelude::*;
use serde_json::Value;
use tyr_core::api::list::sort::{self, SortValue};

use crate::state::{Row, save};

/// The names whose values the index holds for every item: words matched in it are put in
/// their order at once, before the server answers.
pub const LOCAL_SORTS: [&str; 7] = ["key", "title", "type", "status", "file", "line", "obsolete"];

/// A sort as `list` and the address take it: `NAME`, or `-NAME` descending.
pub fn sort_arg(sort: &(String, bool)) -> String {
    match sort.1 {
        true => format!("-{}", sort.0),
        false => sort.0.clone(),
    }
}

/// A sort from the address (`-NAME` descending).
pub fn parse_sort(s: &str) -> Option<(String, bool)> {
    let (name, descending) = sort::parse(s);
    sortable(name).then(|| (name.to_string(), descending))
}

/// Whether `list` can order the matches by column `name`: every one but the links.
pub fn sortable(name: &str) -> bool {
    !matches!(name, "" | "links" | "linked_from")
}

/// What a click on heading `name` sorts by: ascending, again descending, a third time
/// the list's order; another heading starts ascending.
pub fn next_sort(now: Option<&(String, bool)>, name: &str) -> Option<(String, bool)> {
    match now {
        Some((n, false)) if n == name => Some((name.to_string(), true)),
        Some((n, true)) if n == name => None,
        _ => Some((name.to_string(), false)),
    }
}

/// Each item type's values of enum field `field`, in the model's order (from the model as
/// JSON).
pub fn enum_values(model: &Value, field: &str) -> HashMap<String, Vec<String>> {
    (model["items"].as_array().into_iter().flatten())
        .filter_map(|t| {
            let f = (t["fields"].as_array().into_iter().flatten())
                .find(|f| f["name"] == field && f["type"] == "enum")?;
            let values = (f["values"].as_array().into_iter().flatten())
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            Some((t["name"].as_str()?.to_string(), values))
        })
        .collect()
}

/// A row's value of a name of [`LOCAL_SORTS`], as `list` compares it; `statuses` the
/// values of `status` by item type.
pub fn row_value(
    row: &Row,
    name: &str,
    statuses: &HashMap<String, Vec<String>>,
) -> Option<SortValue> {
    Some(match name {
        "key" => SortValue::Text(row.key.clone()?),
        "title" => SortValue::Text(row.title()),
        "type" => SortValue::Text(row.ty.clone()),
        "status" => {
            let v = row.status.as_deref()?;
            match statuses.get(&row.ty) {
                Some(values) => SortValue::ranked(values, v),
                None => SortValue::Text(v.to_string()),
            }
        }
        "file" => SortValue::place(&row.file, row.line),
        "line" => SortValue::Number(row.line as f64),
        "obsolete" => SortValue::Bool(row.obsolete),
        _ => return None,
    })
}

/// `ids` (in the index's order) sorted as `list` would by `by`, when the index holds its
/// values; false, leaving them as they are, when only the server can.
pub fn presort<'r>(
    ids: &mut Vec<String>,
    row: impl Fn(&str) -> Option<&'r Row>,
    by: &(String, bool),
    statuses: &HashMap<String, Vec<String>>,
) -> bool {
    if !LOCAL_SORTS.contains(&by.0.as_str()) {
        return false;
    }
    // Through the app's one sort (`crate::sort`), not the core's own: the wasm keeps one.
    let mut keyed: Vec<(Vec<Option<SortValue>>, String)> = (ids.drain(..))
        .map(|id| {
            (
                vec![row(&id).and_then(|r| row_value(r, &by.0, statuses))],
                id,
            )
        })
        .collect();
    let descending = [by.1];
    crate::sort::by(&mut keyed, |a, b| {
        sort::compare_keys(&a.0, &b.0, &descending)
    });
    ids.extend(keyed.into_iter().map(|(_, id)| id));
    true
}

/// Key's width: at first, at least, at most (px).
pub const KEY_W: (f64, f64, f64) = (130.0, 80.0, 400.0);
/// An added column's width: at first, at least, at most (px).
pub const COL_W: (f64, f64, f64) = (150.0, 60.0, 600.0);
/// The fixed parts of a row: the box, Title's least width, the add button's column, and
/// the gap between columns and at the right end (`--s2`).
const BOX_W: f64 = 36.0;
const TITLE_MIN: f64 = 160.0;
const ADD_W: f64 = 28.0;
const GAP: f64 = 8.0;

/// The limits of column `name`: Key's or an added column's.
pub fn limits(name: &str) -> (f64, f64, f64) {
    if name == "key" { KEY_W } else { COL_W }
}

/// Column `name`'s width: as kept, within its limits, else its first width.
pub fn width_of(widths: &HashMap<String, f64>, name: &str) -> f64 {
    let (first, least, most) = limits(name);
    widths
        .get(name)
        .map_or(first, |w| w.clamp(least, most))
        .round()
}

/// The grid's columns: the box, Key, Title taking the rest, the added columns.
pub fn grid_template(cols: &[String], widths: &HashMap<String, f64>) -> String {
    let mut t = format!(
        "{BOX_W}px {}px minmax({TITLE_MIN}px, 1fr)",
        width_of(widths, "key")
    );
    for c in cols {
        t.push_str(&format!(" {}px", width_of(widths, c)));
    }
    t
}

/// The least width of the grid's rows: wider than the matches' pane, the header and the
/// rows scroll sideways as one.
pub fn grid_min(cols: &[String], widths: &HashMap<String, f64>) -> f64 {
    let tracks = 4 + cols.len();
    BOX_W
        + width_of(widths, "key")
        + TITLE_MIN
        + cols.iter().map(|c| width_of(widths, c)).sum::<f64>()
        + ADD_W
        + GAP * tracks as f64
}

/// The widths kept (`tyr-search-widths:PROJECT`, a JSON object of name and pixels), of
/// the names `known` only when given; nothing when unreadable.
pub fn parse_widths(saved: Option<&str>, known: Option<&[String]>) -> HashMap<String, f64> {
    let mut w: HashMap<String, f64> = saved
        .and_then(|v| serde_json::from_str(v).ok())
        .unwrap_or_default();
    w.retain(|k, v| v.is_finite() && known.is_none_or(|n| n.contains(k)));
    w
}

/// `cols` with column `i` moved `by` places (−1 left, 1 right); `None` at an end.
pub fn moved(cols: &[String], i: usize, by: isize) -> Option<Vec<String>> {
    let to = i
        .checked_add_signed(by)
        .filter(|&t| t < cols.len() && i < cols.len())?;
    let mut v = cols.to_vec();
    v.swap(i, to);
    Some(v)
}

/// `cols` with column `from` moved to place `to` (as [`crate::pins::drop_at`] gives it).
pub fn moved_to(cols: &[String], from: usize, to: usize) -> Vec<String> {
    let mut v = cols.to_vec();
    if from < v.len() {
        let c = v.remove(from);
        v.insert(to.min(v.len()), c);
    }
    v
}

/// Keep the added columns (`tyr-search-cols:PROJECT`).
pub fn keep_columns(key: &str, cols: &[String]) {
    save(key, &serde_json::to_string(cols).unwrap_or_default());
}

/// Keep the widths (`tyr-search-widths:PROJECT`).
pub fn keep_widths(key: &str, widths: &HashMap<String, f64>) {
    save(key, &serde_json::to_string(widths).unwrap_or_default());
}

/// The width the cells drawn of grid column `nth` (1-based, as CSS counts) and its
/// heading need, within `name`'s limits.
fn fitted(name: &str, nth: usize) -> Option<f64> {
    use wasm_bindgen::JsCast;
    let doc = web_sys::window()?.document()?;
    let all = |sel: String| -> Vec<web_sys::Element> {
        let Ok(list) = doc.query_selector_all(&sel) else {
            return Vec::new();
        };
        (0..list.length())
            .filter_map(|i| list.item(i)?.dyn_into::<web_sys::Element>().ok())
            .collect()
    };
    // A cell is as wide as its column: its text is measured.
    let range = doc.create_range().ok()?;
    let mut most = 0.0f64;
    for cell in all(format!("#search-results .sgrid-row > :nth-child({nth})")) {
        if range.select_node_contents(&cell).is_ok() {
            most = most.max(range.get_bounding_client_rect().width());
        }
    }
    // The heading: its name and buttons, each as wide as its content, the gaps and the
    // room the edge keeps.
    for head in all(format!("#search-results .sgrid-head > :nth-child({nth})")) {
        let kids = head.children();
        let parts: Vec<f64> = (0..kids.length())
            .filter_map(|k| kids.item(k))
            .filter(|k| !k.class_list().contains("sgrid-edge"))
            .map(|k| f64::from(k.scroll_width()))
            .collect();
        let gaps = 2.0 * parts.len().saturating_sub(1) as f64;
        most = most.max(parts.iter().sum::<f64>() + gaps + 6.0);
    }
    let (_, least, max) = limits(name);
    Some((most + 4.0).clamp(least, max).ceil())
}

/// The edge at the right of heading `name` (grid column `nth`, 1-based): a separator that a
/// drag or ← → resize (Shift: further), Home sets back to its first width and a
/// double-click fits to the cells drawn ([`head_event`]).
pub fn col_edge(name: String, nth: usize, widths: RwSignal<HashMap<String, f64>>) -> AnyView {
    let (_, least, most) = limits(&name);
    let n = StoredValue::new(name.clone());
    let now = move || widths.with(|w| width_of(w, &n.read_value()));
    let shown = match name.as_str() {
        "key" => "Key".to_string(),
        n => crate::words::column_text(n),
    };
    let label = format!("Resize the column {shown}");
    let title = format!("{label} (drag, or ← →; double-click fits, Home resets)");
    view! {
        <div class="sgrid-edge" role="separator" aria-orientation="vertical" tabindex="0"
            aria-label=label title=title data-col=name data-nth=nth.to_string()
            aria-valuemin=least.to_string() aria-valuemax=most.to_string()
            aria-valuenow=move || now().to_string()
            aria-valuetext=move || format!("{} pixels", now())>
        </div>
    }
    .into_any()
}

/// The events of the headings, taken once for the whole window before anything else
/// (one handler, not one per heading: the wasm stays small): an edge resizes its column,
/// a heading of an added column drags it to another place.
pub fn listen_to_headings() {
    use wasm_bindgen::JsCast;
    thread_local!(static ONCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    let Some(w) = web_sys::window().filter(|_| !ONCE.replace(true)) else {
        return;
    };
    let cb = wasm_bindgen::closure::Closure::<dyn Fn(web_sys::Event)>::new(head_event);
    for t in [
        "pointerdown",
        "pointermove",
        "pointerup",
        "pointercancel",
        "lostpointercapture",
        "dblclick",
        "keydown",
        "click",
        "dragstart",
        "dragover",
        "drop",
        "dragend",
    ] {
        let _ = w.add_event_listener_with_callback_and_bool(t, cb.as_ref().unchecked_ref(), true);
    }
    cb.forget();
}

/// The column being resized: its edge, name, the pointer's start and the width then.
type Resize = (web_sys::Element, String, i32, f64);

thread_local! {
    static RESIZE: std::cell::RefCell<Option<Resize>> = const { std::cell::RefCell::new(None) };
}

fn head_event(ev: web_sys::Event) {
    use wasm_bindgen::JsCast;
    let kind = ev.type_();
    let st = super::state();
    let set = |name: &str, w: f64| {
        let (_, least, most) = limits(name);
        let w = w.clamp(least, most).round();
        st.widths.update(|ws| {
            ws.insert(name.to_string(), w);
        });
    };
    let keep = || {
        st.widths
            .with_untracked(|w| keep_widths(&super::widths_key(), w))
    };
    let now = |name: &str| st.widths.with_untracked(|w| width_of(w, name));
    // A resize under way takes the pointer's moves and end, wherever they are.
    let resizing = RESIZE.with_borrow(|r| r.as_ref().map(|(_, n, x, w)| (n.clone(), *x, *w)));
    if let Some((name, x, w)) = resizing {
        match kind.as_str() {
            "pointermove" => {
                if let Some(p) = ev.dyn_ref::<web_sys::PointerEvent>() {
                    set(&name, w + f64::from(p.client_x() - x));
                }
                return;
            }
            "pointerup" | "pointercancel" | "lostpointercapture" => {
                if let Some((edge, ..)) = RESIZE.with_borrow_mut(Option::take) {
                    let _ = edge.class_list().remove_1("dragging");
                }
                crate::panes::resizing(false, false);
                keep();
                return;
            }
            _ => {}
        }
    }
    if kind == "pointermove" {
        return;
    }
    let Some(target) = ev
        .target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
    else {
        return;
    };
    let near = |sel: &str| target.closest(sel).ok().flatten();
    if let Some(edge) = near("#search-results .sgrid-edge") {
        let name = edge.get_attribute("data-col").unwrap_or_default();
        let nth: usize = (edge.get_attribute("data-nth"))
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
        match kind.as_str() {
            "pointerdown" => {
                let Some(p) = ev.dyn_ref::<web_sys::PointerEvent>() else {
                    return;
                };
                if p.button() != 0 {
                    return;
                }
                ev.prevent_default();
                let _ = edge.set_pointer_capture(p.pointer_id());
                let _ = edge.class_list().add_1("dragging");
                let from = (p.client_x(), now(&name));
                RESIZE.with_borrow_mut(|r| *r = Some((edge, name, from.0, from.1)));
                crate::panes::resizing(true, false);
            }
            "dblclick" => {
                if let Some(w) = fitted(&name, nth) {
                    set(&name, w);
                    keep();
                }
            }
            "keydown" => {
                let Some(k) = ev.dyn_ref::<web_sys::KeyboardEvent>() else {
                    return;
                };
                let step = if k.shift_key() { 64.0 } else { 16.0 };
                let d = match k.key().as_str() {
                    "ArrowLeft" => -step,
                    "ArrowRight" => step,
                    "Home" => limits(&name).0 - now(&name),
                    _ => return,
                };
                ev.prevent_default();
                set(&name, now(&name) + d);
                keep();
            }
            "click" => {}
            _ => return,
        }
        ev.stop_propagation();
        return;
    }
    // Moving an added column: its heading dragged over another one's.
    let Some(col) = near("#search-results .sgrid-head .sgrid-col[data-k]") else {
        return;
    };
    let k: usize = (col.get_attribute("data-k"))
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    let Some(d) = ev.dyn_ref::<web_sys::DragEvent>() else {
        return;
    };
    match kind.as_str() {
        "dragstart" => {
            if let Some(dt) = d.data_transfer() {
                let _ = dt.set_data("text/plain", "tyr-column");
                dt.set_effect_allowed("move");
            }
            st.drag.set_value(Some(k));
        }
        "dragend" => {
            st.drag.set_value(None);
            st.drop.set(None);
        }
        "dragover" => {
            let Some(from) = st.drag.get_value() else {
                return;
            };
            let b = col.get_bounding_client_rect();
            let after = f64::from(d.client_x()) > b.left() + b.width() / 2.0;
            if crate::pins::drop_at(from, k, after).is_some() {
                ev.prevent_default();
                if st.drop.with_untracked(|x| *x != Some((k, after))) {
                    st.drop.set(Some((k, after)));
                }
            } else if st.drop.with_untracked(Option::is_some) {
                st.drop.set(None);
            }
        }
        "drop" => {
            let (Some(from), Some((over, after))) = (st.drag.get_value(), st.drop.get_untracked())
            else {
                return;
            };
            ev.prevent_default();
            st.drag.set_value(None);
            st.drop.set(None);
            if let Some(to) = crate::pins::drop_at(from, over, after) {
                super::set_columns(moved_to(&st.columns.get_untracked(), from, to));
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="8c2e5f17-04a9-4b6d-9e31-7a5d0c8b2f64" type="unittest">
    /// A heading sorts ascending, again descending, a third time back to the list's
    /// order, another heading ascending; the sort reads and writes as `-NAME`, and the
    /// words the index matched are put in the order `list` gives: an enum in the model's
    /// order, keys with their digits as numbers, items without a value last.
    /// <tyr-link type="verifies" target="031db0d1-3758-488a-8f72-c084b1ab4078"></tyr-link>
    /// </tyr-item>
    #[test]
    fn headings_sort_as_list_does() {
        let asc = Some(("status".to_string(), false));
        let desc = Some(("status".to_string(), true));
        assert_eq!(next_sort(None, "status"), asc);
        assert_eq!(next_sort(asc.as_ref(), "status"), desc);
        assert_eq!(next_sort(desc.as_ref(), "status"), None);
        assert_eq!(next_sort(desc.as_ref(), "key"), Some(("key".into(), false)));
        assert_eq!(parse_sort("-status"), desc);
        assert_eq!(parse_sort("status"), asc);
        assert_eq!(parse_sort("-"), None);
        assert_eq!(parse_sort("-links"), None);
        assert_eq!(sort_arg(&("status".into(), true)), "-status");

        let model = serde_json::json!({"items": [{"name": "req", "fields": [
            {"name": "status", "type": "enum", "values": ["draft", "review", "approved"]}]}]});
        let statuses = enum_values(&model, "status");
        let row = |id: &str, key: Option<&str>, status: Option<&str>| {
            let mut r = Row::test(id, key.unwrap_or_default(), "a.md", 1, &[]);
            r.key = key.map(str::to_string);
            r.ty = "req".into();
            r.status = status.map(str::to_string);
            r
        };
        let rows = [
            row("1", Some("R-10"), Some("approved")),
            row("2", Some("R-2"), Some("draft")),
            row("3", None, Some("review")),
            row("4", Some("R-1"), None),
            row("5", Some("R-3"), Some("draft")),
        ];
        let find = |id: &str| rows.iter().find(|r| r.id == id);
        let sorted = |by: (&str, bool)| {
            let mut ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
            assert!(presort(
                &mut ids,
                find,
                &(by.0.to_string(), by.1),
                &statuses
            ));
            ids.concat()
        };
        assert_eq!(sorted(("status", false)), "25314");
        assert_eq!(sorted(("status", true)), "13254");
        assert_eq!(sorted(("key", false)), "42513");
        let mut ids = vec!["1".to_string()];
        assert!(!presort(&mut ids, find, &("asil".into(), false), &statuses));
    }

    /// <tyr-item id="e5a91c3d-7b28-4f06-a4d1-3c8f6e2b0d97" type="unittest">
    /// The grid's columns are the box, Key, Title taking the rest and the added columns at
    /// their kept widths within limits (first widths when none or unreadable is kept, a
    /// name the model lacks dropped); its least width sums them, so that a wide grid
    /// scrolls sideways as one; a column moves left and right but not past an end, and to
    /// where a drop puts it; the CSS gives the header and the rows that least width.
    /// <tyr-link type="verifies" target="031db0d1-3758-488a-8f72-c084b1ab4078"></tyr-link>
    /// </tyr-item>
    #[test]
    fn columns_move_and_resize() {
        let cols: Vec<String> = ["status", "asil"].map(String::from).to_vec();
        let none = HashMap::new();
        assert_eq!(
            grid_template(&cols, &none),
            "36px 130px minmax(160px, 1fr) 150px 150px"
        );
        assert_eq!(
            grid_min(&cols, &none),
            36.0 + 130.0 + 160.0 + 300.0 + 28.0 + 6.0 * 8.0
        );
        let known: Vec<String> = ["key", "status", "asil"].map(String::from).to_vec();
        let w = parse_widths(
            Some(r#"{"key": 1000, "status": 10, "asil": 222.4, "gone": 90}"#),
            Some(&known),
        );
        assert_eq!(w.len(), 3);
        assert_eq!(
            grid_template(&cols, &w),
            "36px 400px minmax(160px, 1fr) 60px 222px"
        );
        assert!(parse_widths(Some("not json"), None).is_empty());
        assert_eq!(parse_widths(Some(r#"{"gone": 90}"#), None).len(), 1);
        let three: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(moved(&three, 0, 1).unwrap(), ["b", "a", "c"]);
        assert_eq!(moved(&three, 2, -1).unwrap(), ["a", "c", "b"]);
        assert_eq!(moved(&three, 0, -1), None);
        assert_eq!(moved(&three, 2, 1), None);
        assert_eq!(moved_to(&three, 2, 0), ["c", "a", "b"]);
        assert_eq!(moved_to(&three, 0, 2), ["b", "c", "a"]);
        let css = include_str!("../../static/tyr.css");
        assert!(css.contains(".sgrid-head, .sgrid-rows { min-width: var(--grid-min, 0); }"));
    }
}
