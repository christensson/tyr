//! Visualizations of an item's text in the text pane.
//!
//! The text pane shows an item's text either as plain text, exactly as tyr read it, or
//! rendered by the first visualization that applies to the item. A visualization turns the
//! text into styled terminal lines for a given width; adding one is implementing
//! [`Visualization`] and listing it in [`visualizations`].

use ratatui::text::Line;

use tyr_core::scan::Item;

use super::markdown::MarkdownView;

pub trait Visualization: Send + Sync {
    /// Shown in the pane title, e.g. "markdown".
    fn name(&self) -> &str;
    /// Whether this visualization suits the item.
    fn applies(&self, item: &Item) -> bool;
    /// The item's text as lines no wider than `width` (wrapping is the visualization's job).
    fn render(&self, text: &str, width: u16) -> Vec<Line<'static>>;
}

/// All visualizations, most specific first.
pub fn visualizations() -> Vec<Box<dyn Visualization>> {
    vec![Box::new(MarkdownView)]
}

/// The visualization used for `item` in rendered mode, if any.
pub fn for_item(item: &Item) -> Option<Box<dyn Visualization>> {
    visualizations().into_iter().find(|v| v.applies(item))
}
