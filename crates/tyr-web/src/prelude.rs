//! Leptos's prelude, with what this app has in place of parts of it: [`part`] for a
//! `{move || …}` in a view, and its own `collect_view`.
//! Leptos copies its code for every closure and every type of view it draws, 2 to 4 KB
//! each; through these it is there once. Every file takes the prelude from here.

pub use crate::effects::{CollectView, part};
pub use leptos::prelude::*;
