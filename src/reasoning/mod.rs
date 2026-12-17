//! Reasoning over the workspace with TurbOWL, an OWL 2 RL reasoner
//! (`turtle.reasoning.rules`: `off`, `default` or `complete`).
//!
//! - [`Base`] (`base.rs`): the workspace's triples, imports included, as
//!   TurbOWL reads them, each mapped back to its document, range and line.
//! - [`Shared`] (`state.rs`): the result of the run whose findings the
//!   server shows (the reasoner after it, its base and the explainer's
//!   cache), and a finished run's result until the server shows it or
//!   drops the run; and the read hover makes, a term's inferred types with
//!   their proofs ([`Shared::inferred_types`]), which waits at most a given
//!   time.
//! - [`Worker`] and [`run_inline`] (`worker.rs`): the reasoning thread, one
//!   run at a time, the newest job first, panics caught, as SHACL
//!   validation's; `run_inline` for the embedded server. A run stops when
//!   newer work trips its job's [`Cancel`] and at its time limit, leaving
//!   the previous result ([`Stopped`]).
//! - `diagnostics.rs`: what a run shows in the documents.
//! - [`infer`] (`infer.rs`): what TurbOWL infers from a query's documents,
//!   in the query graph's terms, for a query over inferred triples.
//! - `proof.rs`: a [`Proof`] as hover markdown, a nested list ([`Names`]
//!   says how the hover writes IRIs and places; [`Shown`], what the proofs
//!   of one hover have written, which a later one refers to).
//! - `turtle.rs`: how hover and diagnostics write a proof's terms and base
//!   triples: short names, `[]` for a blank node, an RDF list as one
//!   `( … )`.
//!
//! With reasoning off nothing here is built: the server holds no
//! [`Shared`] and starts no thread.
//!
//! TurbOWL's types stay inside this module: callers see the IRIs, the
//! [`Origin`]s, the LSP diagnostics and the [`Proof`] type, whose contents
//! only this module reads.

mod base;
mod diagnostics;
mod infer;
mod proof;
mod state;
mod turtle;
mod worker;

use base::Base;
pub(crate) use base::Origin;
pub(crate) use diagnostics::{ByUri, SKIPPED_CODE};
pub(crate) use infer::{Closure, Halt, base_order, infer};
pub(crate) use proof::{Names, Shown};
pub(crate) use state::{Budget, Inferred, NoProof};
pub(crate) use state::{HOVER_WAIT, Proof, Shared, Types};
pub(crate) use worker::{Cancel, Job, Outcome, Stopped, Worker, project_prefixes, run_inline};

use crate::settings::Reasoning;

/// TurbOWL's switches for `rules`; `None` when reasoning is off.
fn rules(rules: Reasoning) -> Option<turbowl::Switches> {
    match rules {
        Reasoning::Off => None,
        Reasoning::Default => Some(turbowl::Switches::default()),
        Reasoning::Complete => Some(turbowl::Switches::complete()),
    }
}
