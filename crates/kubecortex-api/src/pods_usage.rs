//! CPU and memory in use by the pods of a list, from the metrics server (Wave 24), or, when the
//! cluster serves no metrics API, from cAdvisor through the context's Prometheus (2026-12-17). A
//! pod without a figure always has a reason: unknown is never shown as zero (rule A1).

use kubecortex_core::{PodPhase, PodRow, PodUsage, QueryErrorKind, QueryResult, ReadScope};
use std::collections::BTreeMap;

/// Why a pod's use is not known. Closed (rule A3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoUsage {
    /// The cluster has no metrics server.
    NoMetricsServer,
    /// The account may not read pod metrics.
    NoAccess,
    /// The pod does not run, so nothing is sampled.
    NotRunning,
    /// It runs, and the metrics server has no sample of it yet.
    NotSampled,
    /// The read failed; why.
    Failed(String),
    /// It runs, and the context's Prometheus has no cAdvisor series for it.
    NotMeasured,
    /// The context's Prometheus answers, but has no cAdvisor series at all.
    NotScraped,
}

/// What the metrics server said about the pods of the namespaces a list shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PodsUsage {
    /// Per read.
    answers: BTreeMap<ReadScope, Result<Uses, NoUsage>>,
    /// The Prometheus source (`namespace/service` or a URL) when the figures are cAdvisor's;
    /// `None` when they are the metrics server's.
    prometheus: Option<String>,
}

/// By namespace and name.
type Uses = BTreeMap<(String, String), PodUsage>;

impl PodsUsage {
    pub(crate) fn add(&mut self, scope: ReadScope, result: QueryResult<Vec<PodUsage>>) {
        let answer = match result {
            QueryResult::Value(read) => Ok(read
                .value
                .into_iter()
                .map(|u| {
                    let namespace = u.pod.namespace.clone().unwrap_or_default();
                    ((namespace, u.pod.name.clone()), u)
                })
                .collect()),
            QueryResult::Unsupported { .. } => Err(NoUsage::NoMetricsServer),
            QueryResult::Error(error) if error.kind == QueryErrorKind::Forbidden => {
                Err(NoUsage::NoAccess)
            }
            QueryResult::Error(error) => Err(NoUsage::Failed(error.message)),
        };
        self.answers.insert(scope, answer);
    }

    /// The figures from cAdvisor through the context's Prometheus (`source`), as one answer for
    /// every namespace.
    pub(crate) fn from_prometheus(source: String, answer: Result<Uses, NoUsage>) -> Self {
        Self {
            answers: BTreeMap::from([(ReadScope::All, answer)]),
            prometheus: Some(source),
        }
    }

    /// Whether every read said the cluster serves no metrics API.
    pub(crate) fn no_metrics_server(&self) -> bool {
        !self.answers.is_empty()
            && self
                .answers
                .values()
                .all(|a| matches!(a, Err(NoUsage::NoMetricsServer)))
    }

    /// The Prometheus source the figures came from (`namespace/service` or a URL); `None` when
    /// they are the metrics server's.
    pub fn prometheus(&self) -> Option<&str> {
        self.prometheus.as_deref()
    }

    /// When the figures were read, if any pod has one.
    pub fn sampled_at(&self) -> Option<std::time::SystemTime> {
        self.answers
            .values()
            .filter_map(|a| a.as_ref().ok())
            .flat_map(BTreeMap::values)
            .map(|u| u.at)
            .min()
    }

    /// What `pod` uses.
    ///
    /// # Errors
    /// Why that is not known.
    pub fn of(&self, pod: &PodRow) -> Result<&PodUsage, NoUsage> {
        let only = self.answers.get(&ReadScope::One(pod.namespace.clone()));
        let uses = match only.or_else(|| self.answers.get(&ReadScope::All)) {
            Some(Ok(uses)) => uses,
            Some(Err(why)) => return Err(why.clone()),
            None => return Err(NoUsage::NotSampled),
        };
        match uses.get(&(pod.namespace.clone(), pod.name.clone())) {
            Some(usage) => Ok(usage),
            None if pod.phase == PodPhase::Running && self.prometheus.is_some() => {
                Err(NoUsage::NotMeasured)
            }
            None if pod.phase == PodPhase::Running => Err(NoUsage::NotSampled),
            None => Err(NoUsage::NotRunning),
        }
    }

    /// The reason that holds for every pod, when nothing could be read.
    pub fn nothing(&self) -> Option<&NoUsage> {
        let mut all = self.answers.values().map(|a| a.as_ref().err());
        let first = all.next()??;
        all.all(|why| why == Some(first)).then_some(first)
    }
}

/// The namespace a read is limited to.
pub(crate) fn namespace_of(scope: &ReadScope) -> Option<&str> {
    match scope {
        ReadScope::All => None,
        ReadScope::One(name) => Some(name),
    }
}

#[cfg(test)]
mod tests;
