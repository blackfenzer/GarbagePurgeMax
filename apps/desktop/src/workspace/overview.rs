//! The latest saved scan's developer caches, loaded in the background when a scan
//! finishes. The Overview page that showed them is gone; the data stays for the tabs that
//! want it.

use std::io;

use gpui_kit::{AppContext as _, Context, Task};
use scan_store::{RegenerableCache, ScanStore};

use super::{Workspace, storage};

#[derive(Default)]
pub(super) struct SavedOverview {
    // ponytail: only the UI smoke run reads this now; the Clean up tab can show the caches.
    #[cfg_attr(not(feature = "ui-smoke"), allow(dead_code))]
    pub(super) data: Option<Snapshot>,
    request: Option<Task<()>>,
}

pub(super) struct Snapshot {
    /// Shared developer caches in the latest scan, largest first.
    #[cfg_attr(not(feature = "ui-smoke"), allow(dead_code))]
    pub caches: Vec<RegenerableCache>,
}

impl SavedOverview {
    pub(super) fn load(&mut self, cx: &mut Context<Workspace>) {
        self.data = None;
        self.request = Some(cx.spawn(async move |workspace, cx| {
            let result = cx
                .background_spawn(async move { load_snapshot(&storage::open()?) })
                .await;
            let _ = workspace.update(cx, |workspace, cx| {
                match result {
                    Ok(data) => workspace.overview.data = Some(data),
                    Err(error) => log::warn!("Could not load the saved overview: {error}"),
                }
                cx.notify();
            });
        }));
    }
}

fn load_snapshot(store: &ScanStore) -> io::Result<Snapshot> {
    let latest = store.scans(1, 0).map_err(io::Error::other)?;
    let caches = latest
        .first()
        .map(|scan| store.regenerable_caches(scan.id))
        .transpose()
        .map_err(io::Error::other)?
        .unwrap_or_default();
    Ok(Snapshot { caches })
}

#[cfg(test)]
mod tests {
    use super::*;
    use scan_engine::ScanSummary;

    #[test]
    fn running_scan_does_not_replace_saved_overview() -> Result<(), Box<dyn std::error::Error>> {
        let fixture = tempfile::tempdir()?;
        let database = fixture.path().join("scans.sqlite3");
        let mut store = ScanStore::open(&database)?;
        assert!(load_snapshot(&store)?.caches.is_empty());
        store
            .begin_scan(fixture.path(), 100)?
            .finish(&ScanSummary::default(), 0)?;
        let reader = ScanStore::open(&database)?;
        let _running = store.begin_scan(&fixture.path().join("running"), 100)?;
        assert!(load_snapshot(&reader)?.caches.is_empty());
        Ok(())
    }
}
