//! The project that opened this one as its external (`tyr --project ID tui`): what its model says
//! of this one is followed while the terminal UI runs, and asked before each write (ADR 0013).

use anyhow::Result;
use tyr_core::api::Access;
use tyr_core::api::projects::Opener;
use tyr_core::disk::Stamp;

use super::App;

/// The project that opened this one, and its model file as it was last read.
pub(super) struct Follow {
    opener: Opener,
    read_at: Stamp,
}

impl Follow {
    pub(super) fn new(opener: Option<Opener>) -> Option<Follow> {
        // Never read: whatever changed since the start is seen at the first look.
        opener.map(|opener| Follow {
            opener,
            read_at: None,
        })
    }
}

impl App {
    /// Look whether the project that opened this one still lets it be changed, when its model
    /// file is another than read last, or while it does not (what refuses need not be in that
    /// file). Whether that changed; the status line says so. Not while a dialog is open.
    pub fn look_at_opener(&mut self) -> bool {
        self.may_rescan() && self.ask_opener(self.ws.read_only_why().is_some())
    }

    /// [`App::look_at_opener`] before a key acts: only for another model file.
    pub(super) fn glance_at_opener(&mut self) {
        if self.may_rescan() {
            self.ask_opener(false);
        }
    }

    /// Refuse a write that the project that opened this one does not allow now, by its model as
    /// it is: called with the write lock held.
    pub(super) fn opener_allows(&mut self) -> Result<()> {
        self.ask_opener(true);
        match self.ws.read_only_why() {
            Some(why) => Err(tyr_core::err!(ReadOnly, "{why}").into()),
            None => Ok(()),
        }
    }

    fn ask_opener(&mut self, anyway: bool) -> bool {
        let Some(f) = &mut self.opener else {
            return false;
        };
        let now = f.opener.stamp();
        if !anyway && now == f.read_at {
            return false;
        }
        f.read_at = now;
        let why = f.opener.refuses(&"tui".into());
        if why.as_deref() == self.ws.read_only_why() {
            return false;
        }
        self.ws.refuse_writes(why.clone());
        self.status = match why {
            Some(why) => why,
            // Started with `--readonly`, which stays.
            None if self.ws.access() == Access::ReadOnly => self.read_only(),
            None => "this project can be edited here now".into(),
        };
        true
    }
}
