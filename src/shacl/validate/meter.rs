//! What a validation spends, and where it stops: the [`Sink`] its results
//! go into, and the steps and cancel polls of a [`Run`].
//!
//! A loop over a focus node's values is [`Run::each`], the one way to read
//! [`Values`]: it polls the cancel check and stops once the sink is full or
//! validation halted. A loop linear in its values only polls ([`Run::poll`]),
//! so a large valid workspace is not cut short; one whose work can exceed
//! its values (a pair of values, a node's triples, a class hierarchy) also
//! spends steps ([`Run::charge`]).

use super::{FailureKind, Run, ShapeIx, ValidationResult};
use crate::rdf::graph::Id;
use std::rc::Rc;

/// Steps between two polls of the cancel check.
pub(super) const POLL_EVERY: u64 = 4096;

/// The nodes a constraint loops over: a focus node's values, or a row of
/// the graph. Read only through [`Run::each`].
pub(super) struct Values(Rc<[Id]>);

impl Values {
    pub(super) fn new(nodes: impl Into<Rc<[Id]>>) -> Values {
        Values(nodes.into())
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn contains(&self, x: Id) -> bool {
        self.0.contains(&x)
    }
}

/// Where a check's results go, and how many more it takes: the result
/// budget and one more (which says there are more), or one for a nested
/// check that asks only whether there is any.
pub(super) struct Sink<'o> {
    out: &'o mut Vec<ValidationResult>,
    room: usize,
    /// Results known already (a dataset's, from the shared graph's run):
    /// taken, but neither kept nor counted against the room.
    known: Option<&'o dyn Fn(&ValidationResult) -> bool>,
    /// The known results taken.
    met: usize,
}

impl<'o> Sink<'o> {
    pub(super) fn new(out: &'o mut Vec<ValidationResult>, room: usize) -> Sink<'o> {
        Sink {
            out,
            room,
            known: None,
            met: 0,
        }
    }

    /// The sink, leaving out the results `known` names.
    pub(super) fn known(self, known: Option<&'o dyn Fn(&ValidationResult) -> bool>) -> Sink<'o> {
        Sink { known, ..self }
    }

    /// Whether `r` is already known from the shared graph's run.
    pub(super) fn is_known(&self, r: &ValidationResult) -> bool {
        self.known.is_some_and(|k| k(r))
    }

    /// Notes `n` known results taken.
    pub(super) fn take_known(&mut self, n: usize) {
        #[cfg(test)]
        super::RESULTS_MADE.with(|c| c.set(c.get() + n));
        self.met += n;
    }

    /// Pushes a result already checked not to be in `known`.
    pub(super) fn push_new(&mut self, r: ValidationResult) {
        #[cfg(test)]
        super::RESULTS_MADE.with(|c| c.set(c.get() + 1));
        if self.room > 0 {
            self.room -= 1;
            self.out.push(r);
        }
    }

    pub(super) fn push(&mut self, r: ValidationResult) {
        if self.is_known(&r) {
            self.take_known(1);
        } else {
            self.push_new(r);
        }
    }

    /// The results taken so far.
    pub(super) fn taken(&self) -> usize {
        self.out.len() + self.met
    }

    /// The results it takes still.
    pub(super) fn room(&self) -> usize {
        self.room
    }

    /// It takes no more: the check stops.
    pub(super) fn full(&self) -> bool {
        self.room == 0
    }
}

impl Run<'_, '_, '_> {
    /// Whether validation must stop: cancelled, out of steps, or the root
    /// focus node out of shape checks.
    pub(super) fn halted(&self) -> bool {
        self.halt
    }

    /// `cancel` said so: everything stops.
    pub(super) fn stop(&mut self) {
        self.stopped = true;
        self.halt = true;
    }

    /// Counts `n` units of work toward the next poll of the cancel check.
    pub(super) fn poll(&mut self, n: u64) {
        self.since_poll += n;
        if self.since_poll >= POLL_EVERY {
            self.since_poll = 0;
            if (self.cancel)() {
                self.stop();
            }
        }
    }

    /// Counts `n` steps for the shape being checked (else the root being
    /// validated), and polls.
    pub(super) fn charge(&mut self, n: usize) {
        let at = self.stack.last().map_or(self.root, |&(si, _)| si);
        self.spend(n as u64, at);
    }

    /// Counts `n` steps made for shape `at`, and polls; once the budget is
    /// spent everything stops, with a failure on `at`.
    pub(super) fn spend(&mut self, n: u64, at: ShapeIx) {
        self.steps = self.steps.saturating_sub(n);
        self.poll(n);
        if self.steps == 0 && !self.exhausted {
            self.exhausted = true;
            self.halt = true;
            let node = self.shapes[at as usize].node;
            self.fail_with(
                node,
                None,
                format!(
                    "validation took more than {} steps (of property paths and constraints), the limit for one validation: this shape and the ones after it are not fully validated",
                    self.budget.steps
                ),
                FailureKind::Cut,
            );
        }
    }

    /// Counts one shape check of the root focus node being validated, and
    /// polls; once its allowance is spent that focus node is cut, with a
    /// failure on its root shape. Shape-valued constraints that check a
    /// shape directly (`sh:property`) keep no answer, so checks can grow
    /// exponentially without a path step.
    pub(super) fn spend_check(&mut self) {
        self.checks = self.checks.saturating_sub(1);
        self.poll(1);
        if self.checks == 0 && !self.cut {
            self.cut = true;
            self.halt = true;
            let node = self.shapes[self.root as usize].node;
            self.fail_with(
                node,
                None,
                format!(
                    "validating one focus node took more than {} shape checks (sh:node, sh:property, sh:and ... through the data), the limit for one focus node: this shape is not fully validated",
                    self.budget.checks
                ),
                FailureKind::Cut,
            );
        }
    }

    /// `f` on each of `values`, polling, until validation halts or `sink`
    /// is full.
    pub(super) fn each(
        &mut self,
        values: &Values,
        sink: &mut Sink,
        mut f: impl FnMut(&mut Self, Id, &mut Sink),
    ) {
        for &x in values.0.iter() {
            self.poll(1);
            if self.halted() || sink.full() {
                return;
            }
            f(self, x, sink);
        }
    }
}
