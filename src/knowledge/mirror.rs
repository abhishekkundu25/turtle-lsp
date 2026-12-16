//! A copy of the index for a thread. The main loop hands over the sources
//! (their analyses are shared, not copied); the thread keeps one copy and
//! sets only the sources that changed since it last looked.

use super::{Knowledge, Source};
use crate::analysis::Analysis;
use rustc_hash::FxHashSet;
use std::sync::Arc;

/// A thread's copy of the knowledge index.
#[derive(Default)]
pub(crate) struct Mirror {
    knowledge: Knowledge,
    /// (external, key) of every source registered.
    keys: FxHashSet<(bool, String)>,
}

impl Mirror {
    /// Make the copy hold exactly `sources` ([`Knowledge::sources`], with
    /// their keys owned): the copy. A source registered with the same
    /// analysis is left alone.
    pub(crate) fn sync(&mut self, sources: Vec<(String, Source, Arc<Analysis>)>) -> &Knowledge {
        let mut keys = FxHashSet::default();
        for (key, source, a) in sources {
            if source == Source::External {
                self.knowledge.add_external(&key, a);
            } else {
                self.knowledge.set(&key, source, a);
            }
            keys.insert((source == Source::External, key));
        }
        for (external, key) in self.keys.difference(&keys) {
            if *external {
                self.knowledge.remove_external(key);
            } else {
                self.knowledge.remove(key);
            }
        }
        self.keys = keys;
        &self.knowledge
    }
}
