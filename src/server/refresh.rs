//! When the client is told to ask again: pulled diagnostics
//! (`workspace/diagnostic/refresh`) and what open documents display
//! (`workspace/{inlayHint,semanticTokens,codeLens}/refresh`).
//!
//! Pulled reports carry a result id made of the document version, the
//! knowledge generation and the described generation. Anything outside a
//! document that can change its diagnostics bumps the knowledge generation
//! ([`Refresh::knowledge_changed`]); the client is asked to pull again only
//! when a report went out since it was last asked.
//!
//! What an edit of one document changes for the others is acted on once
//! typing pauses ([`Refresh::moved`], [`Refresh::settled`]): a change of
//! what their lints read is a change of knowledge, a change of what they
//! display alone asks for the display refreshes and nothing else, and a
//! change of a query ([`Refresh::query_changed`]), which only reference
//! lenses count, for the lens refresh alone.

use super::client::Client;
use lsp_types::request::Request as _;

pub(super) struct Refresh {
    /// The client pulls diagnostics; nothing is pushed to it.
    pull: bool,
    /// The client supports `workspace/diagnostic/refresh`.
    refresh_support: bool,
    /// Bumped whenever knowledge outside a document changes (prefixes.ttl,
    /// the disk index, settings). Part of every pulled report's result id.
    generation: u64,
    /// A pulled report went out since the last `workspace/diagnostic/refresh`.
    reported: bool,
    /// The generation moved after a report went out: refresh at end of batch.
    refresh_needed: bool,
    /// The knowledge index's described and display generations and
    /// `queries` last acted on, and those the pause was last started for.
    seen: [u64; 3],
    armed: [u64; 3],
    /// Bumped when a query is opened, edited, closed or changed on disk.
    queries: u64,
    /// `workspace/{inlayHint,semanticTokens,codeLens}/refresh`, those the
    /// client supports.
    display_refresh: Vec<&'static str>,
    /// Knowledge changed since the last display refresh.
    display_stale: bool,
    /// A query changed since the last lens refresh.
    lenses_stale: bool,
}

impl Refresh {
    pub(super) fn new(
        pull: bool,
        refresh_support: bool,
        display_refresh: Vec<&'static str>,
    ) -> Refresh {
        Refresh {
            pull,
            refresh_support,
            generation: 0,
            reported: false,
            refresh_needed: false,
            seen: [0; 3],
            armed: [0; 3],
            queries: 0,
            display_refresh,
            display_stale: false,
            lenses_stale: false,
        }
    }

    /// The client pulls diagnostics.
    pub(super) fn pull(&self) -> bool {
        self.pull
    }

    /// Knowledge outside any one document changed: pulled reports handed
    /// out so far are stale, and so are the labels and term kinds shown in
    /// open documents.
    pub(super) fn knowledge_changed(&mut self) {
        self.generation += 1;
        if self.reported {
            self.refresh_needed = true;
        }
        self.display_stale = true;
    }

    /// A pulled report of the document at `version` goes out: its result id.
    /// `version` names the text: an open document's open and client
    /// version, or `disk` and the index's change counter.
    /// The described set is part of it: other documents' edits that change
    /// it may not have bumped the generation yet (debounced).
    pub(super) fn report_id(&mut self, version: &str, described: u64) -> String {
        self.reported = true;
        format!("{version}:{}:{described}", self.generation)
    }

    /// A SPARQL document or file changed: the reference lenses of the
    /// other documents count its uses.
    pub(super) fn query_changed(&mut self) {
        self.queries += 1;
    }

    /// The described or the display generation (`now`) moved, or a query
    /// changed, since the pause was last started: start it again. A batch
    /// that leaves them alone does not postpone it.
    pub(super) fn moved(&mut self, now: [u64; 2]) -> bool {
        let now = [now[0], now[1], self.queries];
        now != std::mem::replace(&mut self.armed, now)
    }

    /// Act on the generations `now`: true when the described generation
    /// moved since last acted on (and knowledge changed). When only the
    /// display generation did, what open documents display is stale; when
    /// only a query changed, their lenses.
    pub(super) fn settled(&mut self, now: [u64; 2]) -> bool {
        let now = [now[0], now[1], self.queries];
        let seen = std::mem::replace(&mut self.seen, now);
        self.display_stale |= now[1] != seen[1];
        self.lenses_stale |= now[2] != seen[2];
        now[0] != seen[0]
    }

    /// End of a batch: ask the client for the refreshes due.
    pub(super) fn send(&mut self, client: &mut Client) {
        let lenses = lsp_types::request::CodeLensRefresh::METHOD;
        let (all, lenses_only) = (
            std::mem::take(&mut self.display_stale),
            std::mem::take(&mut self.lenses_stale),
        );
        for &m in &self.display_refresh {
            if all || (lenses_only && m == lenses) {
                client.request(m, ());
            }
        }
        if !std::mem::take(&mut self.refresh_needed) {
            return;
        }
        self.reported = false;
        if self.refresh_support {
            client.request(lsp_types::request::WorkspaceDiagnosticRefresh::METHOD, ());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::wire::{Outbox, memory};
    use lsp_server::Message;

    fn requests(rx: &Outbox) -> Vec<String> {
        rx.try_iter()
            .map(|m| match m {
                Message::Request(r) => r.method,
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn a_generation_bump_asks_for_a_refresh_only_after_a_report_went_out() {
        let (tx, rx) = memory();
        let mut client = Client::new(tx);
        let mut r = Refresh::new(true, true, vec![]);
        r.knowledge_changed();
        r.send(&mut client);
        assert!(requests(&rx).is_empty(), "no report went out yet");
        r.report_id("1", 0);
        r.send(&mut client);
        assert!(
            requests(&rx).is_empty(),
            "the generation did not move since"
        );
        r.knowledge_changed();
        r.send(&mut client);
        assert_eq!(requests(&rx), ["workspace/diagnostic/refresh"]);
        // Once asked, the client is not asked again until it pulls.
        r.knowledge_changed();
        r.send(&mut client);
        assert!(requests(&rx).is_empty());
        // A client without refresh support is never asked.
        let mut r = Refresh::new(false, false, vec![]);
        r.report_id("1", 0);
        r.knowledge_changed();
        r.send(&mut client);
        assert!(requests(&rx).is_empty());
    }

    #[test]
    fn display_refreshes_go_out_once_per_knowledge_change() {
        let (tx, rx) = memory();
        let mut client = Client::new(tx);
        let mut r = Refresh::new(false, false, vec!["workspace/inlayHint/refresh"]);
        r.send(&mut client);
        assert!(requests(&rx).is_empty());
        r.knowledge_changed();
        r.send(&mut client);
        r.send(&mut client);
        assert_eq!(requests(&rx), ["workspace/inlayHint/refresh"]);
    }

    #[test]
    fn the_pulled_result_id_changes_with_the_generation_and_the_described_generation() {
        let mut r = Refresh::new(true, true, vec![]);
        assert_eq!(r.report_id("3", 0), "3:0:0");
        assert_eq!(r.report_id("3", 0), "3:0:0");
        r.knowledge_changed();
        assert_eq!(r.report_id("3", 0), "3:1:0");
        assert_eq!(r.report_id("3", 7), "3:1:7");
        assert_eq!(r.report_id("disk", 7), "disk:1:7");
        // The pause starts once per move of the described generation, and
        // it is acted on once.
        assert!(r.moved([7, 0]) && !r.moved([7, 0]));
        assert!(r.settled([7, 0]) && !r.settled([7, 0]));
    }

    #[test]
    fn a_display_change_asks_for_the_display_refreshes_and_no_diagnostics() {
        let (tx, rx) = memory();
        let mut client = Client::new(tx);
        let mut r = Refresh::new(true, true, vec!["workspace/inlayHint/refresh"]);
        let id = r.report_id("1", 0);
        assert!(r.moved([0, 1]) && !r.moved([0, 1]));
        r.send(&mut client);
        assert!(requests(&rx).is_empty(), "not before the pause has passed");
        assert!(!r.settled([0, 1]), "no knowledge changed");
        r.send(&mut client);
        assert_eq!(requests(&rx), ["workspace/inlayHint/refresh"]);
        assert_eq!(r.report_id("1", 0), id);
        assert!(!r.settled([0, 1]));
        r.send(&mut client);
        assert!(requests(&rx).is_empty());
    }

    #[test]
    fn a_changed_query_asks_for_the_lens_refresh_alone_once_the_pause_has_passed() {
        let (tx, rx) = memory();
        let mut client = Client::new(tx);
        let display = vec!["workspace/inlayHint/refresh", "workspace/codeLens/refresh"];
        let mut r = Refresh::new(true, true, display.clone());
        r.report_id("1", 0);
        r.query_changed();
        assert!(r.moved([0, 0]) && !r.moved([0, 0]));
        r.query_changed();
        assert!(r.moved([0, 0]), "another edit starts the pause again");
        r.send(&mut client);
        assert!(requests(&rx).is_empty());
        assert!(!r.settled([0, 0]));
        r.send(&mut client);
        r.send(&mut client);
        assert_eq!(requests(&rx), ["workspace/codeLens/refresh"]);
        // With a display change, every display refresh once.
        r.query_changed();
        assert!(!r.settled([0, 1]));
        r.send(&mut client);
        assert_eq!(requests(&rx), display);
        // A client that takes no lens refresh is not asked.
        let mut r = Refresh::new(false, false, vec!["workspace/inlayHint/refresh"]);
        r.query_changed();
        r.settled([0, 0]);
        r.send(&mut client);
        assert!(requests(&rx).is_empty());
    }
}
