//! The Prometheus fallback for node and pod use when the cluster serves no metrics API (owner
//! decision 2026-12-17; `design/mock/NOTES.md` "Overview capacity without metrics-server"): the
//! one table that turns a [`UsageQuery`] into `PromQL`, the conversion of an instant answer into
//! exact integers, the join of the four node answers per node-exporter target, and the matching
//! of targets to Nodes.
//!
//! Matching, in order, per Node: a `node` label equal to its name; else `instance` equal to its
//! name; else the host part of `instance` (port removed) equal to its `InternalIP`. A Node with
//! no target, with more than one, or with a figure missing is not measured and named, never 0
//! (rule A1). Targets that match no Node are ignored.

use kubecortex_core::{
    HostUsage, NodeExporterReading, NodeRow, NotMeasured, QueryResult, ResultScope, SampleValue,
    UsageQuery, UsageSample, parse_sample_scaled,
};
use kubecortex_kube::prometheus::{InstantAnswer, SkipReason};
use std::collections::BTreeMap;

/// The `PromQL` for `query`. The rate window is the same 5 m the charts use at their shortest.
/// Provenance: `derived` from the Prometheus query functions documentation
/// (<https://prometheus.io/docs/prometheus/latest/querying/functions/>, 2026-12-17) and the
/// node-exporter and cAdvisor metric names the charts already ask for.
#[must_use]
pub(crate) fn usage_promql(query: UsageQuery) -> &'static str {
    match query {
        UsageQuery::NodeCpuCores => {
            r#"count without (cpu, mode) (node_cpu_seconds_total{mode="idle"})"#
        }
        UsageQuery::NodeCpuUsed => {
            r#"count without (cpu, mode) (node_cpu_seconds_total{mode="idle"}) - sum without (cpu, mode) (rate(node_cpu_seconds_total{mode="idle"}[5m]))"#
        }
        UsageQuery::NodeMemoryTotal => "node_memory_MemTotal_bytes",
        UsageQuery::NodeMemoryUsed => "node_memory_MemTotal_bytes - node_memory_MemAvailable_bytes",
        UsageQuery::PodCpu => {
            r#"sum by (namespace, pod) (rate(container_cpu_usage_seconds_total{container!="",container!="POD"}[5m]))"#
        }
        UsageQuery::PodMemory => {
            r#"sum by (namespace, pod) (container_memory_working_set_bytes{container!="",container!="POD"})"#
        }
    }
}

/// `{label="value",...}`, the way a left-out sample is named.
fn named(labels: &BTreeMap<String, String>) -> String {
    let inner: Vec<String> = labels
        .iter()
        .map(|(k, v)| format!("{k}=\"{}\"", v.escape_debug()))
        .collect();
    format!("{{{}}}", inner.join(","))
}

/// An instant answer in `query`'s unit, and one line per sample left out (not finite, not
/// readable, negative), sorted. Values are rounded up (rule A8); `__name__` is dropped so the
/// four node answers join on the target's labels.
#[must_use]
pub(crate) fn convert_usage(
    query: UsageQuery,
    answer: &InstantAnswer,
) -> (Vec<UsageSample>, Vec<String>) {
    let scale = query.unit().scale();
    let mut samples = Vec::new();
    let mut missing = Vec::new();
    let strip = |labels: &BTreeMap<String, String>| {
        let mut l = labels.clone();
        l.remove("__name__");
        l
    };
    for sample in &answer.samples {
        let labels = strip(&sample.labels);
        match parse_sample_scaled(sample.value.as_str(), scale) {
            Ok(SampleValue::Value(v)) => match u64::try_from(v) {
                Ok(value) => samples.push(UsageSample { labels, value }),
                Err(_) => missing.push(format!(
                    "{} {}: negative",
                    query_word(query),
                    named(&labels)
                )),
            },
            Ok(SampleValue::NonFinite(_)) => {
                missing.push(format!(
                    "{} {}: not finite",
                    query_word(query),
                    named(&labels)
                ));
            }
            Err(_) => missing.push(format!(
                "{} {}: not readable",
                query_word(query),
                named(&labels)
            )),
        }
    }
    for skipped in &answer.skipped {
        let why = match skipped.why {
            SkipReason::NaN | SkipReason::PosInf | SkipReason::NegInf => "not finite",
            SkipReason::Unreadable => "not readable",
        };
        missing.push(format!(
            "{} {}: {why}",
            query_word(query),
            named(&strip(&skipped.labels))
        ));
    }
    for warning in &answer.warnings {
        missing.push(format!(
            "{}: Prometheus warned: {warning}",
            query_word(query)
        ));
    }
    samples.sort_by(|a, b| a.labels.cmp(&b.labels));
    missing.sort();
    (samples, missing)
}

/// An instant answer as a read: the samples, partial naming each one left out. `scoped` makes
/// the snapshot (the backends' own helper, stamped by the caller).
pub(crate) fn usage_read(
    query: UsageQuery,
    answer: &InstantAnswer,
    scoped: fn(Vec<UsageSample>, ResultScope) -> QueryResult<Vec<UsageSample>>,
) -> QueryResult<Vec<UsageSample>> {
    let (samples, missing) = convert_usage(query, answer);
    let scope = if missing.is_empty() {
        ResultScope::Complete
    } else {
        ResultScope::Partial { missing }
    };
    scoped(samples, scope)
}

fn query_word(query: UsageQuery) -> &'static str {
    match query {
        UsageQuery::NodeCpuCores => "node cores",
        UsageQuery::NodeCpuUsed => "node CPU",
        UsageQuery::NodeMemoryTotal => "node memory total",
        UsageQuery::NodeMemoryUsed => "node memory",
        UsageQuery::PodCpu => "pod CPU",
        UsageQuery::PodMemory => "pod memory",
    }
}

/// The four node answers joined per target (by its labels), sorted by labels.
#[must_use]
pub(crate) fn join_node_readings(
    answers: &[(UsageQuery, Vec<UsageSample>)],
) -> Vec<NodeExporterReading> {
    let mut by_target: BTreeMap<BTreeMap<String, String>, NodeExporterReading> = BTreeMap::new();
    for (query, samples) in answers {
        for sample in samples {
            let reading =
                by_target
                    .entry(sample.labels.clone())
                    .or_insert_with(|| NodeExporterReading {
                        labels: sample.labels.clone(),
                        cpu_used_millis: None,
                        cpu_total_millis: None,
                        memory_used_bytes: None,
                        memory_total_bytes: None,
                    });
            let slot = match query {
                UsageQuery::NodeCpuCores => &mut reading.cpu_total_millis,
                UsageQuery::NodeCpuUsed => &mut reading.cpu_used_millis,
                UsageQuery::NodeMemoryTotal => &mut reading.memory_total_bytes,
                UsageQuery::NodeMemoryUsed => &mut reading.memory_used_bytes,
                UsageQuery::PodCpu | UsageQuery::PodMemory => continue,
            };
            *slot = Some(sample.value);
        }
    }
    by_target.into_values().collect()
}

/// What node-exporter says about each Node.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NodeMatch {
    /// The Nodes with figures, by name.
    pub(crate) measured: BTreeMap<String, HostUsage>,
    /// The Nodes without, by name, with why.
    pub(crate) not_measured: BTreeMap<String, NotMeasured>,
}

/// The host part of an `instance` label: `10.0.0.5:9100` to `10.0.0.5`, `[fd00::5]:9100` to
/// `fd00::5`; a value without a port as is.
fn instance_host(instance: &str) -> &str {
    if let Some(rest) = instance.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(rest);
    }
    match instance.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') && port.bytes().all(|b| b.is_ascii_digit()) => {
            host
        }
        Some(_) | None => instance,
    }
}

/// The Node a target belongs to, by the order in the module doc.
fn node_of<'a>(reading: &NodeExporterReading, nodes: &'a [NodeRow]) -> Option<&'a NodeRow> {
    if let Some(name) = reading.labels.get("node")
        && let Some(node) = nodes.iter().find(|n| &n.name == name)
    {
        return Some(node);
    }
    let instance = reading.labels.get("instance")?;
    if let Some(node) = nodes.iter().find(|n| &n.name == instance) {
        return Some(node);
    }
    let host = instance_host(instance);
    nodes
        .iter()
        .find(|n| n.internal_ip.as_deref() == Some(host))
}

/// Matches `readings` to `nodes`. Every Node lands in exactly one of the two maps.
#[must_use]
pub(crate) fn match_nodes(nodes: &[NodeRow], readings: &[NodeExporterReading]) -> NodeMatch {
    let mut found: BTreeMap<&str, Vec<&NodeExporterReading>> = BTreeMap::new();
    for reading in readings {
        if let Some(node) = node_of(reading, nodes) {
            found.entry(node.name.as_str()).or_default().push(reading);
        }
    }
    let mut out = NodeMatch::default();
    for node in nodes {
        let matched = found.get(node.name.as_str()).map_or(&[][..], Vec::as_slice);
        let verdict = match matched {
            [] => Err(NotMeasured::NoSeries),
            [one] => {
                if let (
                    Some(cpu_used_millis),
                    Some(cpu_total_millis),
                    Some(memory_used_bytes),
                    Some(memory_total_bytes),
                ) = (
                    one.cpu_used_millis,
                    one.cpu_total_millis,
                    one.memory_used_bytes,
                    one.memory_total_bytes,
                ) {
                    Ok(HostUsage {
                        cpu_used_millis,
                        cpu_total_millis,
                        memory_used_bytes,
                        memory_total_bytes,
                    })
                } else {
                    Err(NotMeasured::Incomplete)
                }
            }
            [_, _, ..] => Err(NotMeasured::SeveralSeries),
        };
        match verdict {
            Ok(usage) => {
                out.measured.insert(node.name.clone(), usage);
            }
            Err(why) => {
                out.not_measured.insert(node.name.clone(), why);
            }
        }
    }
    out
}

/// [`instance_host`], for the tests.
#[cfg(test)]
pub(super) fn instance_host_for_tests(instance: &str) -> &str {
    instance_host(instance)
}
