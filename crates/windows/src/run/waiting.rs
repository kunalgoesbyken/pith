use std::path::Path;

use pith_core::{WaitingStore, log, waiting_items};

use super::App;
use super::store_slot::StoreSlot;
use crate::host::vault::DpapiVault;
use crate::sources::{now, zone};

const WAITING_FILE: &str = "waiting.bin";
const NOT_SAVED: &str = "Pith could not remember that.";

pub struct Waiting {
    store: StoreSlot<WaitingStore>,
}

fn open_store(path: &Path) -> Result<WaitingStore, String> {
    WaitingStore::open(
        path.to_path_buf(),
        Box::new(DpapiVault),
        now().unsigned_abs(),
    )
}

impl Waiting {
    pub fn open(data_dir: Option<&Path>) -> Self {
        Self {
            store: StoreSlot::open(
                data_dir.map(|dir| dir.join(WAITING_FILE)),
                "waiting list",
                open_store,
            ),
        }
    }

    pub fn expire_copies(&self) {
        self.store.expire_copies();
    }

    pub fn reopen(&mut self) -> bool {
        self.store.reopen(open_store)
    }
}

impl App {
    pub(super) fn publish_waiting(&mut self) {
        let items = match self.waiting.store.as_ref() {
            Some(marks) => waiting_items(
                &self.prefs.effective(),
                &self.memories.items(),
                marks,
                (now().unsigned_abs(), zone()),
            ),
            None => Vec::new(),
        };
        self.presenter.set_waiting(items);
    }

    pub(super) fn clear_waiting(&mut self, key: &str) {
        let saved = self
            .waiting
            .store
            .as_mut()
            .map(|marks| marks.mark(key, now().unsigned_abs()));
        if let Some(Err(error)) = saved {
            log(&format!("waiting list not saved: {error}"));
            self.presenter.notify(NOT_SAVED);
        }
        self.publish_waiting();
    }

    pub(super) fn reopen_waiting(&mut self) {
        if self.waiting.reopen() {
            self.publish_waiting();
        }
    }
}
