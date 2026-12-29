//! The text of `tyr init`.

use super::*;

impl Text for InitResult {
    fn text(&self, _s: &Styles) -> String {
        let mut msg = match (&self.path, &self.index) {
            (Some(m), None) => format!("created {m}\n"),
            (model, Some(i)) => {
                // Named from the index's directory: `software/reqs/tyr-model.yaml`.
                let top = std::path::Path::new(i)
                    .parent()
                    .unwrap_or(std::path::Path::new(""));
                let rel = |p: &str| {
                    let r = std::path::Path::new(p)
                        .strip_prefix(top)
                        .unwrap_or(std::path::Path::new(p));
                    r.components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/")
                };
                match model {
                    Some(m) => format!("created {} and {} in {}\n", rel(m), rel(i), top.display()),
                    None => format!(
                        "created {} in {}: it opens the project in {}\n",
                        rel(i),
                        top.display(),
                        self.opens.as_deref().unwrap_or_default()
                    ),
                }
            }
            (None, None) => String::new(),
        };
        if self.vcs.is_some() {
            msg.push_str("found a git repository: `vcs: git` is set, for impact, log, diff and report --base\n");
        }
        if let Some(p) = &self.split_from {
            msg.push_str(&format!(
                "note: this directory was part of the project at {p}; it is now a separate project\n"
            ));
        }
        if self.path.is_some() {
            msg.push_str(
                "next: edit the model (`tyr model --schema` describes every key), then create items and check\n",
            );
        } else {
            msg.push_str("next: `tyr check` here checks that project\n");
        }
        msg
    }
}
