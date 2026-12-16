//! The Prometheus fallback's conversion, join and node matching (2026-12-17).
//!
//! Provenance: `derived`. The answers are hand-written in the shape the Prometheus HTTP API
//! documents for an instant query (<https://prometheus.io/docs/prometheus/latest/querying/api/>,
//! `resultType: "vector"`, values as decimal strings, 2026-12-17). Every expected figure is worked
//! out by hand in the comment beside it; none is copied from our own output.

use super::usage::{
    NodeMatch, convert_usage, instance_host_for_tests, join_node_readings, match_nodes,
    usage_promql,
};
use kubecortex_core::{HostUsage, NodeReady, NodeRow, NotMeasured, UsageQuery};
use kubecortex_kube::prometheus::parse_instant;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn node(name: &str, ip: &str, ready: NodeReady) -> NodeRow {
    NodeRow {
        name: name.to_owned(),
        ready,
        roles: Vec::new(),
        unschedulable: false,
        kubelet_version: None,
        internal_ip: Some(ip.to_owned()),
        zone: None,
        allocatable_pods: None,
        allocatable_cpu_millis: Some(4000),
        allocatable_memory_bytes: Some(16 << 30),
        taints: Vec::new(),
        pressures: Vec::new(),
        conditions: Vec::new(),
        created: None,
    }
}

fn vector(result: &[(Value, &str)]) -> Value {
    let result: Vec<Value> = result
        .iter()
        .map(|(metric, v)| json!({"metric": metric, "value": [1_765_980_375, v]}))
        .collect();
    json!({"status": "success", "data": {"resultType": "vector", "result": result}})
}

fn converted(
    query: UsageQuery,
    result: &[(Value, &str)],
) -> (Vec<kubecortex_core::UsageSample>, Vec<String>) {
    let answer = parse_instant(&vector(result)).unwrap();
    convert_usage(query, &answer)
}

fn labels(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

#[test]
fn every_query_reads_the_series_the_notes_name() {
    // derived: design/mock/NOTES.md "PromQL" (owner approved 2026-12-17).
    assert_eq!(
        usage_promql(UsageQuery::NodeCpuUsed),
        r#"count without (cpu, mode) (node_cpu_seconds_total{mode="idle"}) - sum without (cpu, mode) (rate(node_cpu_seconds_total{mode="idle"}[5m]))"#
    );
    assert_eq!(
        usage_promql(UsageQuery::NodeMemoryUsed),
        "node_memory_MemTotal_bytes - node_memory_MemAvailable_bytes"
    );
    assert_eq!(
        usage_promql(UsageQuery::PodCpu),
        r#"sum by (namespace, pod) (rate(container_cpu_usage_seconds_total{container!="",container!="POD"}[5m]))"#
    );
    assert_eq!(
        usage_promql(UsageQuery::PodMemory),
        r#"sum by (namespace, pod) (container_memory_working_set_bytes{container!="",container!="POD"})"#
    );
}

#[test]
fn cores_are_scaled_to_millicores_and_rounded_up() {
    // "2.8551" cores x 1000 = 2855.1 millicores, rounded up to 2856 (rule A8: use rounds up).
    // "4" cores x 1000 = 4000.
    let (cpu, missing) = converted(
        UsageQuery::NodeCpuUsed,
        &[
            (
                json!({"instance": "10.4.2.57:9100", "job": "node-exporter"}),
                "2.8551",
            ),
            (
                json!({"instance": "10.4.1.21:9100", "job": "node-exporter"}),
                "4",
            ),
        ],
    );
    assert_eq!(missing, Vec::<String>::new());
    let values: Vec<u64> = cpu.iter().map(|s| s.value).collect();
    // Sorted by labels: instance 10.4.1.21 sorts before 10.4.2.57.
    assert_eq!(values, vec![4000, 2856]);
}

#[test]
fn a_negative_or_not_finite_sample_is_named_never_kept() {
    let (kept, missing) = converted(
        UsageQuery::NodeCpuUsed,
        &[
            (json!({"instance": "a:9100"}), "-0.002"),
            (json!({"instance": "b:9100"}), "NaN"),
            (json!({"instance": "c:9100"}), "1.5"),
        ],
    );
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].value, 1500);
    assert_eq!(missing.len(), 2, "{missing:?}");
    assert!(
        missing
            .iter()
            .any(|m| m.contains("a:9100") && m.ends_with("negative"))
    );
    assert!(
        missing
            .iter()
            .any(|m| m.contains("b:9100") && m.ends_with("not finite"))
    );
}

#[test]
fn the_name_label_is_dropped_so_the_four_answers_join_per_target() {
    let t = json!({"__name__": "node_memory_MemTotal_bytes", "instance": "10.4.1.21:9100", "job": "node-exporter"});
    let (total, _) = converted(UsageQuery::NodeMemoryTotal, &[(t, "16750372864")]);
    let (used, _) = converted(
        UsageQuery::NodeMemoryUsed,
        &[(
            json!({"instance": "10.4.1.21:9100", "job": "node-exporter"}),
            "12777527296",
        )],
    );
    let readings = join_node_readings(&[
        (UsageQuery::NodeMemoryTotal, total),
        (UsageQuery::NodeMemoryUsed, used),
    ]);
    assert_eq!(readings.len(), 1);
    assert_eq!(
        readings[0].labels,
        labels(&[("instance", "10.4.1.21:9100"), ("job", "node-exporter")])
    );
    assert_eq!(readings[0].memory_total_bytes, Some(16_750_372_864));
    assert_eq!(readings[0].memory_used_bytes, Some(12_777_527_296));
    assert_eq!(readings[0].cpu_used_millis, None);
}

fn full(
    target: Value,
    cores: &str,
    used: &str,
    mem_total: &str,
    mem_used: &str,
) -> Vec<(UsageQuery, Vec<kubecortex_core::UsageSample>)> {
    vec![
        (
            UsageQuery::NodeCpuCores,
            converted(UsageQuery::NodeCpuCores, &[(target.clone(), cores)]).0,
        ),
        (
            UsageQuery::NodeCpuUsed,
            converted(UsageQuery::NodeCpuUsed, &[(target.clone(), used)]).0,
        ),
        (
            UsageQuery::NodeMemoryTotal,
            converted(UsageQuery::NodeMemoryTotal, &[(target.clone(), mem_total)]).0,
        ),
        (
            UsageQuery::NodeMemoryUsed,
            converted(UsageQuery::NodeMemoryUsed, &[(target, mem_used)]).0,
        ),
    ]
}

fn joined(
    parts: Vec<Vec<(UsageQuery, Vec<kubecortex_core::UsageSample>)>>,
) -> Vec<kubecortex_core::NodeExporterReading> {
    let mut all: Vec<(UsageQuery, Vec<kubecortex_core::UsageSample>)> = Vec::new();
    for part in parts {
        for (q, samples) in part {
            match all.iter_mut().find(|(have, _)| *have == q) {
                Some((_, v)) => v.extend(samples),
                None => all.push((q, samples)),
            }
        }
    }
    join_node_readings(&all)
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table of targets and its hand-worked answer"
)]
fn nodes_match_by_node_label_then_instance_name_then_internal_ip() {
    let nodes = vec![
        node(
            "ip-10-4-1-21.example.internal",
            "10.4.1.21",
            NodeReady::Ready,
        ),
        node(
            "ip-10-4-2-57.example.internal",
            "10.4.2.57",
            NodeReady::Ready,
        ),
        node(
            "ip-10-4-5-12.example.internal",
            "10.4.5.12",
            NodeReady::Ready,
        ),
        node(
            "ip-10-4-3-08.example.internal",
            "10.4.3.08",
            NodeReady::Ready,
        ),
    ];
    let readings = joined(vec![
        // 1. a `node` label (kube-prometheus relabelling); the instance is a pod IP that matches
        //    no node, so only the label can place it.
        full(
            json!({"instance": "10.42.0.7:9100", "job": "node-exporter", "node": "ip-10-4-1-21.example.internal"}),
            "4",
            "2.86",
            "16750372864",
            "12777527296",
        ),
        // 2. `instance` is the node name itself.
        full(
            json!({"instance": "ip-10-4-5-12.example.internal", "job": "node-exporter"}),
            "2",
            "0.5",
            "8375186432",
            "1073741824",
        ),
        // 3. only the host of `instance` matches the InternalIP.
        full(
            json!({"instance": "10.4.2.57:9100", "job": "node-exporter"}),
            "4",
            "3.56",
            "16750372864",
            "15461882266",
        ),
        // A machine that is not a Node of this cluster: ignored, not added anywhere.
        full(
            json!({"instance": "10.9.9.9:9100", "job": "node-exporter"}),
            "8",
            "1",
            "1",
            "1",
        ),
    ]);
    let got = match_nodes(&nodes, &readings);
    let expect = |c_used, c_total, m_used, m_total| HostUsage {
        cpu_used_millis: c_used,
        cpu_total_millis: c_total,
        memory_used_bytes: m_used,
        memory_total_bytes: m_total,
    };
    let mut measured = BTreeMap::new();
    // 2.86 cores -> 2860 m; 4 cores -> 4000 m.
    measured.insert(
        "ip-10-4-1-21.example.internal".to_owned(),
        expect(2860, 4000, 12_777_527_296, 16_750_372_864),
    );
    // 3.56 -> 3560 m.
    measured.insert(
        "ip-10-4-2-57.example.internal".to_owned(),
        expect(3560, 4000, 15_461_882_266, 16_750_372_864),
    );
    // 0.5 -> 500 m; 2 -> 2000 m.
    measured.insert(
        "ip-10-4-5-12.example.internal".to_owned(),
        expect(500, 2000, 1_073_741_824, 8_375_186_432),
    );
    let mut not_measured = BTreeMap::new();
    // ip-10-4-3-08 has no series at all: named, never 0.
    not_measured.insert(
        "ip-10-4-3-08.example.internal".to_owned(),
        NotMeasured::NoSeries,
    );
    assert_eq!(
        got,
        NodeMatch {
            measured,
            not_measured
        }
    );
}

#[test]
fn two_targets_on_one_node_leave_it_out_never_summed() {
    let nodes = vec![node("n1", "10.0.0.1", NodeReady::Ready)];
    let readings = joined(vec![
        full(
            json!({"instance": "10.0.0.1:9100", "job": "a"}),
            "4",
            "1",
            "100",
            "50",
        ),
        full(
            json!({"instance": "10.0.0.1:9100", "job": "b"}),
            "4",
            "1",
            "100",
            "50",
        ),
    ]);
    let got = match_nodes(&nodes, &readings);
    assert!(got.measured.is_empty());
    assert_eq!(
        got.not_measured.get("n1"),
        Some(&NotMeasured::SeveralSeries)
    );
}

#[test]
fn a_target_missing_one_figure_leaves_its_node_out() {
    let nodes = vec![node("n1", "10.0.0.1", NodeReady::Ready)];
    let mut parts = full(json!({"instance": "10.0.0.1:9100"}), "4", "1", "100", "50");
    parts.retain(|(q, _)| *q != UsageQuery::NodeMemoryUsed);
    let got = match_nodes(&nodes, &joined(vec![parts]));
    assert_eq!(got.not_measured.get("n1"), Some(&NotMeasured::Incomplete));
}

#[test]
fn the_host_of_an_instance_drops_only_a_port() {
    assert_eq!(instance_host_for_tests("10.4.2.57:9100"), "10.4.2.57");
    assert_eq!(instance_host_for_tests("[fd00::5]:9100"), "fd00::5");
    assert_eq!(instance_host_for_tests("fd00::5"), "fd00::5");
    assert_eq!(instance_host_for_tests("node-a"), "node-a");
}
