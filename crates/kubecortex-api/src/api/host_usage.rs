//! Node and pod use from the context's Prometheus when the cluster serves no metrics API (owner
//! decision 2026-12-17, `design/mock/NOTES.md` "Overview capacity without metrics-server"). The
//! node figures feed the Overview's Capacity and the Nodes list (`Api::overview`,
//! `Api::node_usage_with`); the pod figures fill [`crate::PodsUsage`] in `Api::pods_usage`.
//!
//! Nothing here runs unless the source can be asked (`MetricsSourceView::can_query`). An exporter
//! with no series at all is "not scraped", never zero; the probe's verdict is not consulted for
//! node-exporter, because a node-exporter without a `node` label is still matched by `instance`.

use super::Api;
use crate::backend::ClusterBackend;
use crate::metrics::join_node_readings;
use crate::pods_usage::NoUsage;
use crate::{PodsUsage, Ticket};
use kubecortex_core::{
    ContextId, Freshness, NodeExporterUsage, ObjectRef, PodUsage, PrometheusEndpoint,
    QueryErrorKind, QueryResult, ResourceKind, ResultScope, Snapshot, UsageQuery, UsageSample,
};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::SystemTime;

/// Why the node figures are unknown when Prometheus answers with no node-exporter series.
pub const NODE_EXPORTER_NOT_SCRAPED: &str =
    "Prometheus does not scrape node-exporter (node_cpu_seconds_total has no series)";

/// What asking the context's Prometheus needs, owned so it moves into a task.
#[derive(Clone)]
pub(super) struct UsageAsk {
    backend: Arc<dyn ClusterBackend>,
    context: ContextId,
    endpoint: PrometheusEndpoint,
}

/// The source as the UI names it: `namespace/service`, or an External source's URL.
#[must_use]
pub fn source_name(endpoint: &PrometheusEndpoint) -> String {
    match &endpoint.external {
        Some(external) => external.url.clone(),
        None => format!("{}/{}", endpoint.namespace, endpoint.service),
    }
}

impl Api {
    /// The context's Prometheus, when it can be asked now.
    pub(super) fn usage_ask(&self, context: &ContextId) -> Option<UsageAsk> {
        let asker = self.asker(context)?;
        Some(UsageAsk {
            backend: asker.backend,
            context: asker.context,
            endpoint: asker.endpoint,
        })
    }

    /// node-exporter's figures per target through the context's Prometheus, for the Overview's
    /// Capacity and the Nodes list when the cluster serves no metrics API. `None` when the
    /// source cannot be asked (`metrics_source` says why). Four instant queries; node-exporter
    /// with no series is `Unsupported` ([`NODE_EXPORTER_NOT_SCRAPED`]), never zero.
    pub fn host_usage(
        &self,
        context: &ContextId,
    ) -> Option<Ticket<QueryResult<NodeExporterUsage>>> {
        let ask = self.usage_ask(context)?;
        let clock = Arc::clone(&self.clock);
        let span = tracing::info_span!("host_usage", context = %context);
        Some(self.spawn_ticket(span, async move {
            let at = clock.now();
            let mut answers = Vec::with_capacity(UsageQuery::NODE.len());
            let mut missing = Vec::new();
            for query in UsageQuery::NODE {
                match ask.instant(query).await {
                    QueryResult::Value(read) => {
                        missing.extend(read.scope.missing().unwrap_or_default());
                        answers.push((query, read.value));
                    }
                    QueryResult::Unsupported { reason } => {
                        return QueryResult::Unsupported { reason };
                    }
                    QueryResult::Error(error) => return QueryResult::Error(error),
                }
            }
            let no_cores = answers
                .iter()
                .any(|(q, samples)| *q == UsageQuery::NodeCpuCores && samples.is_empty());
            if no_cores {
                return QueryResult::Unsupported {
                    reason: NODE_EXPORTER_NOT_SCRAPED.to_owned(),
                };
            }
            missing.sort();
            let scope = if missing.is_empty() {
                ResultScope::Complete
            } else {
                ResultScope::Partial { missing }
            };
            QueryResult::Value(Snapshot {
                value: NodeExporterUsage {
                    source: source_name(&ask.endpoint),
                    at,
                    readings: join_node_readings(&answers),
                },
                freshness: Freshness::Snapshot { at },
                scope,
            })
        }))
    }
}

impl UsageAsk {
    async fn instant(&self, query: UsageQuery) -> QueryResult<Vec<UsageSample>> {
        self.backend
            .prometheus_instant(&self.context, self.endpoint.clone(), query)
            .await
    }

    /// The pods' use from cAdvisor, as one answer for every namespace: a pod with no series is
    /// not measured; cAdvisor with no series at all is not scraped.
    pub(super) async fn pods(&self, at: SystemTime) -> PodsUsage {
        let source = source_name(&self.endpoint);
        let cpu = self.instant(UsageQuery::PodCpu).await;
        let memory = self.instant(UsageQuery::PodMemory).await;
        let answer = match (cpu, memory) {
            (QueryResult::Value(cpu), QueryResult::Value(memory)) => {
                if cpu.value.is_empty() && memory.value.is_empty() {
                    Err(NoUsage::NotScraped)
                } else {
                    Ok(self.join_pods(&cpu.value, &memory.value, at))
                }
            }
            (QueryResult::Error(error), _) | (_, QueryResult::Error(error)) => {
                if error.kind == QueryErrorKind::Forbidden {
                    Err(NoUsage::NoAccess)
                } else {
                    Err(NoUsage::Failed(error.message))
                }
            }
            (QueryResult::Unsupported { reason }, _) | (_, QueryResult::Unsupported { reason }) => {
                Err(NoUsage::Failed(reason))
            }
        };
        PodsUsage::from_prometheus(source, answer)
    }

    /// A pod has a figure only when both of its series came back.
    fn join_pods(
        &self,
        cpu: &[UsageSample],
        memory: &[UsageSample],
        at: SystemTime,
    ) -> BTreeMap<(String, String), PodUsage> {
        let key = |s: &UsageSample| {
            Some((
                s.labels.get("namespace")?.clone(),
                s.labels.get("pod")?.clone(),
            ))
        };
        let memory: BTreeMap<(String, String), u64> = memory
            .iter()
            .filter_map(|s| Some((key(s)?, s.value)))
            .collect();
        cpu.iter()
            .filter_map(|s| {
                let (namespace, name) = key(s)?;
                let memory_bytes = *memory.get(&(namespace.clone(), name.clone()))?;
                let usage = PodUsage {
                    pod: ObjectRef {
                        context: self.context.clone(),
                        namespace: Some(namespace.clone()),
                        kind: ResourceKind::Pod,
                        name: name.clone(),
                    },
                    cpu_millis: s.value,
                    memory_bytes,
                    at,
                };
                Some(((namespace, name), usage))
            })
            .collect()
    }
}
