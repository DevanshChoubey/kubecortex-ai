//! Capacity for the Overview and the CPU and Memory cells of the Nodes list, from node rows and
//! metrics-server samples, or, when the cluster serves no metrics API, node-exporter through the
//! context's Prometheus (2026-12-17). The two sources are never mixed in one figure. Exact integer
//! arithmetic (rule A8); a figure that cannot be summed exactly is named, never guessed (rule A1).

use super::Api;
use super::derived::Input;
use crate::metrics::match_nodes;
use kubecortex_core::{
    Capacity, Cell, ExcludedNode, Freshness, HostUsage, NodeExporterUsage, NodeReady, NodeRow,
    NodeUsage, NodeUsageCells, QueryResult, ResultScope, Snapshot, Tone, UnmeasuredNode,
    UsageSource,
};
use std::collections::BTreeMap;

/// A node's use at or above this percent of allocatable is drawn `Warn`. A product choice, not a
/// Kubernetes fact.
const WARN_PERCENT: u128 = 80;
/// At or above this percent it is drawn `Bad`.
const BAD_PERCENT: u128 = 90;

impl Api {
    /// The CPU and Memory cells of each node in the Nodes list, keyed by node name. With no
    /// usable metrics every node gets `Cell::Unknown` naming why ("no metrics server"): never an
    /// empty cell or a zero (rule A1). A node with a sample but no reported allocatable shows the
    /// use without a percentage.
    pub fn node_usage(
        nodes: &[NodeRow],
        metrics: &QueryResult<Vec<NodeUsage>>,
    ) -> BTreeMap<String, NodeUsageCells> {
        Self::node_usage_with(nodes, metrics, None)
    }

    /// [`Api::node_usage`], falling back to `host` (node-exporter, `Api::host_usage`) when
    /// `metrics` says the cluster serves no metrics API. With `host`, the percent is of
    /// node-exporter's own cores and `MemTotal` (one source per figure); a Ready node it did not
    /// measure says [`NOT_MEASURED`] and why, and a node that is not Ready is unknown.
    pub fn node_usage_with(
        nodes: &[NodeRow],
        metrics: &QueryResult<Vec<NodeUsage>>,
        host: Option<&QueryResult<NodeExporterUsage>>,
    ) -> BTreeMap<String, NodeUsageCells> {
        let samples = match (metrics, host) {
            (QueryResult::Value(snapshot), _) => &snapshot.value,
            (QueryResult::Unsupported { .. }, Some(QueryResult::Value(host))) => {
                return host_cells(nodes, &host.value);
            }
            (QueryResult::Unsupported { .. }, Some(QueryResult::Unsupported { reason })) => {
                return all_unknown(nodes, reason);
            }
            (QueryResult::Unsupported { .. }, Some(QueryResult::Error(error))) => {
                return all_unknown(nodes, &error.to_string());
            }
            (QueryResult::Unsupported { reason }, None) => return all_unknown(nodes, reason),
            (QueryResult::Error(error), _) => return all_unknown(nodes, &error.to_string()),
        };
        nodes
            .iter()
            .map(|node| {
                let cells = if let Some(usage) = samples.iter().find(|u| u.node == node.name) {
                    let (cpu, cpu_percent) =
                        usage_cell(usage.cpu_millis, node.allocatable_cpu_millis, fmt_cpu);
                    let (memory, memory_percent) =
                        usage_cell(usage.memory_bytes, node.allocatable_memory_bytes, fmt_bytes);
                    NodeUsageCells {
                        cpu,
                        memory,
                        cpu_percent,
                        memory_percent,
                    }
                } else {
                    let unknown = || Cell::Unknown {
                        reason: "metrics-server has no sample for this node".to_owned(),
                    };
                    NodeUsageCells {
                        cpu: unknown(),
                        memory: unknown(),
                        cpu_percent: None,
                        memory_percent: None,
                    }
                };
                (node.name.clone(), cells)
            })
            .collect()
    }
}

/// The first words of a node's cell reason when the Prometheus fallback has no figure for it;
/// the screens say "not measured" (never 0) and show the rest on hover.
pub const NOT_MEASURED: &str = "not measured";

/// The cells from node-exporter.
fn host_cells(nodes: &[NodeRow], host: &NodeExporterUsage) -> BTreeMap<String, NodeUsageCells> {
    let matched = match_nodes(nodes, &host.readings);
    nodes
        .iter()
        .map(|node| {
            let unknown = |reason: String| {
                let cell = || Cell::Unknown {
                    reason: reason.clone(),
                };
                NodeUsageCells {
                    cpu: cell(),
                    memory: cell(),
                    cpu_percent: None,
                    memory_percent: None,
                }
            };
            let cells = match node.ready {
                NodeReady::NotReady | NodeReady::Unknown => {
                    unknown("the node is not Ready, so it is left out".to_owned())
                }
                NodeReady::Ready => {
                    if let Some(usage) = matched.measured.get(&node.name) {
                        let (cpu, cpu_percent) = usage_cell(
                            usage.cpu_used_millis,
                            Some(usage.cpu_total_millis),
                            fmt_cpu,
                        );
                        let (memory, memory_percent) = usage_cell(
                            usage.memory_used_bytes,
                            Some(usage.memory_total_bytes),
                            fmt_bytes,
                        );
                        NodeUsageCells {
                            cpu,
                            memory,
                            cpu_percent,
                            memory_percent,
                        }
                    } else {
                        let why = matched
                            .not_measured
                            .get(&node.name)
                            .map_or("no node-exporter series", |w| w.words());
                        unknown(format!("{NOT_MEASURED}: {why}"))
                    }
                }
            };
            (node.name.clone(), cells)
        })
        .collect()
}

fn all_unknown(nodes: &[NodeRow], reason: &str) -> BTreeMap<String, NodeUsageCells> {
    nodes
        .iter()
        .map(|node| {
            let unknown = || Cell::Unknown {
                reason: reason.to_owned(),
            };
            (
                node.name.clone(),
                NodeUsageCells {
                    cpu: unknown(),
                    memory: unknown(),
                    cpu_percent: None,
                    memory_percent: None,
                },
            )
        })
        .collect()
}

/// One cell: the use, and its percent of allocatable (rounded down) when allocatable is known.
/// The percent comes back too, as the column's sort key.
fn usage_cell(
    used: u64,
    allocatable: Option<u64>,
    format: fn(u64) -> String,
) -> (Cell, Option<u32>) {
    if let Some(total) = allocatable.filter(|total| *total > 0) {
        let percent = u128::from(used) * 100 / u128::from(total);
        let cell = Cell::Status {
            tone: tone_of(used, total),
            label: format!("{} ({percent}%)", format(used)),
        };
        return (cell, u32::try_from(percent).ok());
    }
    let cell = Cell::Status {
        tone: Tone::Idle,
        label: format(used),
    };
    (cell, None)
}

/// The tone of `used` out of `total`: `Warn` from 80% and `Bad` from 90%, compared exactly
/// (`used * 100 >= 80 * total`), so 79.9% is not 80%. `Idle` when `total` is 0.
fn tone_of(used: u64, total: u64) -> Tone {
    if total == 0 {
        return Tone::Idle;
    }
    let scaled = u128::from(used) * 100;
    let total = u128::from(total);
    if scaled >= BAD_PERCENT * total {
        Tone::Bad
    } else if scaled >= WARN_PERCENT * total {
        Tone::Warn
    } else {
        Tone::Ok
    }
}

/// `used * 100 / total` rounded half up (the mock's `Math.round`), in integer arithmetic.
/// `None` when `total` is 0: there is no share of nothing.
fn percent_half_up(used: u64, total: u64) -> Option<u32> {
    let total = u128::from(total);
    if total == 0 {
        return None;
    }
    u32::try_from((u128::from(used) * 200 + total) / (2 * total)).ok()
}

/// Millicores as `420m`.
fn fmt_cpu(millis: u64) -> String {
    format!("{millis}m")
}

/// Bytes in the largest binary unit that keeps the number at least 1, with one decimal truncated
/// (display only): `6.5 GiB`, `512.0 MiB`, `900 B`.
fn fmt_bytes(bytes: u64) -> String {
    const UNITS: [(&str, u128); 3] = [("GiB", 1 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10)];
    let b = u128::from(bytes);
    for (name, size) in UNITS {
        if b >= size {
            let tenths = b * 10 / size;
            return format!("{}.{} {name}", tenths / 10, tenths % 10);
        }
    }
    format!("{bytes} B")
}

/// The capacity of the nodes that count. `None` while the metrics or the node list have not
/// answered. See [`Capacity`] for which nodes count.
pub(super) fn capacity(
    nodes: &Input<'_, NodeRow>,
    metrics: Option<&QueryResult<Vec<NodeUsage>>>,
    host: Option<&QueryResult<NodeExporterUsage>>,
) -> Option<QueryResult<Capacity>> {
    let metrics = metrics?;
    let usage = match (metrics, host) {
        (QueryResult::Value(snapshot), _) => snapshot,
        (QueryResult::Unsupported { .. }, Some(QueryResult::Value(host))) => {
            let node_list = match node_list(nodes)? {
                Ok(list) => list,
                Err(why) => return Some(why),
            };
            return Some(sum_host(node_list, host));
        }
        (QueryResult::Unsupported { .. }, Some(QueryResult::Unsupported { reason }))
        | (QueryResult::Unsupported { reason }, None) => {
            return Some(QueryResult::Unsupported {
                reason: reason.clone(),
            });
        }
        (QueryResult::Unsupported { .. }, Some(QueryResult::Error(error)))
        | (QueryResult::Error(error), _) => return Some(QueryResult::Error(error.clone())),
    };
    let node_list = match node_list(nodes)? {
        Ok(list) => list,
        Err(why) => return Some(why),
    };
    Some(sum_capacity(node_list, usage))
}

/// The node list, `None` while it has not answered, or why capacity cannot be summed without it.
fn node_list<'a>(
    nodes: &'a Input<'_, NodeRow>,
) -> Option<Result<&'a Snapshot<Vec<NodeRow>>, QueryResult<Capacity>>> {
    Some(match nodes {
        Input::NotWatched | Input::Connecting => return None,
        Input::Result(QueryResult::Value(snapshot)) => Ok(snapshot),
        Input::Result(QueryResult::Unsupported { reason }) => Err(unsupported(format!(
            "capacity needs the node list: {reason}"
        ))),
        Input::Result(QueryResult::Error(error)) => Err(unsupported(format!(
            "capacity needs the node list, which failed: {error}"
        ))),
    })
}

/// Sums the Ready nodes node-exporter measured, over its own totals.
fn sum_host(
    node_list: &Snapshot<Vec<NodeRow>>,
    host: &Snapshot<NodeExporterUsage>,
) -> QueryResult<Capacity> {
    let matched = match_nodes(&node_list.value, &host.value.readings);
    let mut sums = Sums::default();
    let mut excluded = Vec::new();
    let mut not_measured = Vec::new();
    let mut ordered: Vec<&NodeRow> = node_list.value.iter().collect();
    ordered.sort_by(|a, b| a.name.cmp(&b.name));
    for node in ordered {
        match node.ready {
            NodeReady::NotReady | NodeReady::Unknown => excluded.push(ExcludedNode {
                node: node.name.clone(),
                ready: node.ready,
            }),
            NodeReady::Ready => match matched.measured.get(&node.name) {
                Some(usage) => {
                    if sums.add_host(usage, host.value.at).is_none() {
                        return unsupported("the capacity sums overflow 64 bits".to_owned());
                    }
                }
                None => not_measured.push(UnmeasuredNode {
                    node: node.name.clone(),
                    why: matched
                        .not_measured
                        .get(&node.name)
                        .copied()
                        .unwrap_or(kubecortex_core::NotMeasured::NoSeries),
                }),
            },
        }
    }
    let Some(sampled_at) = sums.sampled_at else {
        let named: Vec<&str> = not_measured.iter().map(|n| n.node.as_str()).collect();
        return unsupported(format!(
            "node-exporter has no figures for any Ready node (not measured: {})",
            named.join(", ")
        ));
    };
    let mut missing = host.scope.missing().unwrap_or_default();
    missing.extend(
        node_list
            .scope
            .missing()
            .unwrap_or_default()
            .iter()
            .map(|what| format!("nodes: {what}")),
    );
    missing.sort();
    let scope = if missing.is_empty() {
        ResultScope::Complete
    } else {
        ResultScope::Partial { missing }
    };
    QueryResult::Value(Snapshot {
        value: Capacity {
            cpu_used_millis: sums.cpu_used,
            cpu_allocatable_millis: sums.cpu_total,
            memory_used_bytes: sums.mem_used,
            memory_allocatable_bytes: sums.mem_total,
            cpu_percent: percent_half_up(sums.cpu_used, sums.cpu_total),
            memory_percent: percent_half_up(sums.mem_used, sums.mem_total),
            cpu_tone: tone_of(sums.cpu_used, sums.cpu_total),
            memory_tone: tone_of(sums.mem_used, sums.mem_total),
            nodes_counted: sums.nodes,
            excluded,
            not_measured,
            source: UsageSource::Prometheus {
                source: host.value.source.clone(),
            },
            sampled_at,
        },
        freshness: node_list
            .freshness
            .least_fresh(host.freshness)
            .least_fresh(Freshness::Snapshot { at: sampled_at }),
        scope,
    })
}

fn unsupported(reason: String) -> QueryResult<Capacity> {
    QueryResult::Unsupported { reason }
}

/// Sums the nodes that count.
fn sum_capacity(
    node_list: &Snapshot<Vec<NodeRow>>,
    usage: &Snapshot<Vec<NodeUsage>>,
) -> QueryResult<Capacity> {
    let mut sums = Sums::default();
    let mut excluded = Vec::new();
    let mut missing = Vec::new();
    let mut ordered: Vec<&NodeRow> = node_list.value.iter().collect();
    ordered.sort_by(|a, b| a.name.cmp(&b.name));
    for node in ordered {
        match node.ready {
            NodeReady::NotReady | NodeReady::Unknown => excluded.push(ExcludedNode {
                node: node.name.clone(),
                ready: node.ready,
            }),
            NodeReady::Ready => {
                let sample = usage.value.iter().find(|u| u.node == node.name);
                match (
                    sample,
                    node.allocatable_cpu_millis,
                    node.allocatable_memory_bytes,
                ) {
                    (Some(u), Some(cpu), Some(mem)) => {
                        if sums.add(u, cpu, mem).is_none() {
                            return unsupported("the capacity sums overflow 64 bits".to_owned());
                        }
                    }
                    (None, _, _) => missing.push(format!("node {}: no usage sample", node.name)),
                    (Some(_), None, _) | (Some(_), _, None) => {
                        missing.push(format!("node {}: allocatable not reported", node.name));
                    }
                }
            }
        }
    }
    let left_out = node_list.scope.missing().unwrap_or_default();
    missing.extend(left_out.iter().map(|what| format!("nodes: {what}")));
    let Some(sampled_at) = sums.sampled_at else {
        return unsupported(
            "no ready node has both a usage sample and reported allocatable".to_owned(),
        );
    };
    missing.sort();
    let scope = if missing.is_empty() {
        ResultScope::Complete
    } else {
        ResultScope::Partial { missing }
    };
    QueryResult::Value(Snapshot {
        value: Capacity {
            cpu_used_millis: sums.cpu_used,
            cpu_allocatable_millis: sums.cpu_total,
            memory_used_bytes: sums.mem_used,
            memory_allocatable_bytes: sums.mem_total,
            cpu_percent: percent_half_up(sums.cpu_used, sums.cpu_total),
            memory_percent: percent_half_up(sums.mem_used, sums.mem_total),
            cpu_tone: tone_of(sums.cpu_used, sums.cpu_total),
            memory_tone: tone_of(sums.mem_used, sums.mem_total),
            nodes_counted: sums.nodes,
            excluded,
            not_measured: Vec::new(),
            source: UsageSource::MetricsServer,
            sampled_at,
        },
        freshness: node_list
            .freshness
            .least_fresh(usage.freshness)
            .least_fresh(Freshness::Snapshot { at: sampled_at }),
        scope,
    })
}

/// Running exact sums.
#[derive(Default)]
struct Sums {
    cpu_used: u64,
    cpu_total: u64,
    mem_used: u64,
    mem_total: u64,
    nodes: u32,
    sampled_at: Option<std::time::SystemTime>,
}

impl Sums {
    /// Adds one node; `None` when a sum would overflow.
    fn add(&mut self, usage: &NodeUsage, cpu_total: u64, mem_total: u64) -> Option<()> {
        self.cpu_used = self.cpu_used.checked_add(usage.cpu_millis)?;
        self.cpu_total = self.cpu_total.checked_add(cpu_total)?;
        self.mem_used = self.mem_used.checked_add(usage.memory_bytes)?;
        self.mem_total = self.mem_total.checked_add(mem_total)?;
        self.nodes = self.nodes.checked_add(1)?;
        self.sampled_at = Some(self.sampled_at.map_or(usage.at, |t| t.min(usage.at)));
        Some(())
    }

    /// Adds one node node-exporter measured at `at`; `None` when a sum would overflow.
    fn add_host(&mut self, usage: &HostUsage, at: std::time::SystemTime) -> Option<()> {
        self.cpu_used = self.cpu_used.checked_add(usage.cpu_used_millis)?;
        self.cpu_total = self.cpu_total.checked_add(usage.cpu_total_millis)?;
        self.mem_used = self.mem_used.checked_add(usage.memory_used_bytes)?;
        self.mem_total = self.mem_total.checked_add(usage.memory_total_bytes)?;
        self.nodes = self.nodes.checked_add(1)?;
        self.sampled_at = Some(self.sampled_at.map_or(at, |t| t.min(at)));
        Some(())
    }
}
