//! The SRE agent's finding types: what a deterministic detector saw, how serious it is, and the
//! readings behind it (rules A1, A2, C5, A8). Moved here from the removed SRE twin in Wave 31 so
//! the detectors of the SRE agent can reuse them. Every type is closed (rule A3) and
//! serialisable, and nothing here holds a Secret value (rule D7).

/// The SRE agent is being built and is not part of this release (owner decision 2026-12-17):
/// every entry point says "In progress", and its detectors, triage and sending do not run. The
/// one switch: `false` turns the agent back on everywhere. `kubecortex_api::Api` starts from it
/// (tests turn the agent on per `Api` to keep its behaviour covered).
pub const AGENT_IN_PROGRESS: bool = true;

/// The words for an entry point of the SRE agent while [`AGENT_IN_PROGRESS`] holds.
pub const IN_PROGRESS_WORDS: &str =
    "In progress: the SRE agent is being built and is not part of this release";

mod finding;
mod input;
mod issue;
#[cfg(test)]
mod tests;
mod triage;

pub use finding::{
    DetectorKind, Finding, FindingFilter, FindingKey, FindingState, Reading, ReadingUnit,
    ReadingValue, Severity, TwinFindings,
};
pub use input::{
    ApiServiceState, BudgetState, CertificateStatus, ChangeEvent, ChangeSource, DeletingObject,
    EventRate, Input, OomSighting, OperatorCondition, OperatorKind, PodController, PodUsage,
    Presence, ReferenceCheck, ReferenceKind, RestartBaseline, ServiceLoadBalancer, SupportEntry,
    VolumePhase, VolumeState, WorkloadConfig,
};
pub use issue::{
    ChannelPush, GroupKind, Issue, IssueId, IssueState, MuteRule, MuteScope, PickedUp, SentMark,
    SnoozeFor, WhatChanged,
};
pub use triage::{ExplainAnswer, Triage, TriageBasis, TriageNeed, TriageResult, TriageVerdict};
