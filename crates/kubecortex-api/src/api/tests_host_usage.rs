//! Capacity, the Nodes cells and the Pods figures from the context's Prometheus when the cluster
//! serves no metrics API (owner decision 2026-12-17).
//!
//! Provenance: `derived`. The inputs are the decimal texts in `fixture_backend/metrics_usage.rs`
//! (the mock's `W42_PNODES`); every expected figure is worked out by hand below from those texts,
//! the rounding rule (use rounds up to the unit, rule A8) and the percent rule (half up, the
//! mock's `Math.round`). Nothing is read back from the engine.
#![cfg(feature = "fixtures")]

use super::Api;
use super::test_support_free::{api_over, wait_ticket, wait_until};
use crate::fixture_backend::{PromScenario, mock_kube_prom, pod};
use crate::{FixtureBackend, NODE_EXPORTER_NOT_SCRAPED, NOT_MEASURED, NoUsage, OverviewSources};
use kubecortex_core::{
    Capacity, Cell, ContextId, ExcludedNode, NodeReady, NotMeasured, QueryResult, Tone,
    UnmeasuredNode, UsageSource,
};
use std::sync::Arc;
use std::time::Duration;

const N1: &str = "ip-10-4-1-21.example.internal";
const N2: &str = "ip-10-4-2-57.example.internal";
const N3: &str = "ip-10-4-3-08.example.internal";
const N4: &str = "ip-10-4-1-90.example.internal";

fn staging() -> ContextId {
    ContextId("staging-eu".to_owned())
}

/// `staging-eu` with no metrics server and `prom` confirmed, its check settled.
fn reachable(prom: &PromScenario) -> Api {
    let api = api_over(Arc::new(FixtureBackend::demo_with_prometheus(
        Some(prom),
        false,
    )));
    api.metrics_use_candidate(&staging(), &mock_kube_prom())
        .expect("saved");
    wait_until(|| !api.metrics_source(&staging()).checking);
    assert!(api.metrics_source(&staging()).can_query());
    api
}

fn capacity_of(api: &Api) -> QueryResult<Capacity> {
    let nodes = api.watch_nodes(&staging());
    wait_until(|| nodes.latest().is_some());
    let metrics = wait_ticket(api.node_metrics(&staging()));
    assert!(
        matches!(&metrics, QueryResult::Unsupported { reason } if reason == "no metrics server"),
        "{metrics:?}"
    );
    let host = wait_ticket(api.host_usage(&staging()).expect("the source can be asked"));
    let sources = OverviewSources {
        nodes: Some(&nodes),
        metrics: Some(&metrics),
        host: Some(&host),
        ..OverviewSources::default()
    };
    let Some(QueryResult::Value(overview)) = api.overview(&staging(), &sources) else {
        panic!("an overview");
    };
    overview.value.capacity.expect("capacity is known")
}

#[test]
fn without_a_metrics_server_capacity_is_node_exporters_whole_nodes() {
    let api = reachable(&PromScenario::demo());
    let QueryResult::Value(capacity) = capacity_of(&api) else {
        panic!("capacity from Prometheus");
    };
    let c = capacity.value;
    // CPU used: 2.86 + 3.56 + 0.48 cores = 2860 + 3560 + 480 = 6900 millicores.
    // Cores: 3 Ready nodes x 4 = 12 000 millicores. ip-10-4-1-90 is Unknown and left out.
    assert_eq!(
        (c.cpu_used_millis, c.cpu_allocatable_millis),
        (6_900, 12_000)
    );
    // 6900 / 12000 = 57.5 %, half up: 58 %. Below 80: Ok.
    assert_eq!((c.cpu_percent, c.cpu_tone), (Some(58), Tone::Ok));
    // Memory used: 12 778 000 000 + 15 462 000 000 + 3 866 000 000 = 32 106 000 000 bytes.
    // MemTotal: 3 x 16 750 372 864 = 50 251 118 592 bytes.
    assert_eq!(
        (c.memory_used_bytes, c.memory_allocatable_bytes),
        (32_106_000_000, 50_251_118_592)
    );
    // 32 106 000 000 x 100 / 50 251 118 592 = 63.89... %: 64 %.
    assert_eq!((c.memory_percent, c.memory_tone), (Some(64), Tone::Ok));
    assert_eq!(c.nodes_counted, 3);
    assert_eq!(
        c.excluded,
        vec![ExcludedNode {
            node: N4.to_owned(),
            ready: NodeReady::Unknown
        }]
    );
    assert_eq!(c.not_measured, Vec::new());
    assert_eq!(
        c.source,
        UsageSource::Prometheus {
            source: "monitoring/kube-prom-prometheus".to_owned()
        }
    );
}

#[test]
fn a_ready_node_without_node_exporter_is_named_and_left_out_never_zero() {
    let api = reachable(&PromScenario::demo().without_node_exporter_on_3_08());
    let QueryResult::Value(capacity) = capacity_of(&api) else {
        panic!("capacity from Prometheus");
    };
    let c = capacity.value;
    // ip-10-4-3-08 has no series: only ip-10-4-1-21 and ip-10-4-2-57 count.
    // CPU: 2860 + 3560 = 6420 of 8000 m = 80.25 %: 80 %, and 80 is Warn.
    assert_eq!(
        (c.cpu_used_millis, c.cpu_allocatable_millis),
        (6_420, 8_000)
    );
    assert_eq!((c.cpu_percent, c.cpu_tone), (Some(80), Tone::Warn));
    // Memory: 12 778 000 000 + 15 462 000 000 = 28 240 000 000 of 2 x 16 750 372 864 =
    // 33 500 745 728 bytes = 84.29... %: 84 %, Warn.
    assert_eq!(
        (c.memory_used_bytes, c.memory_allocatable_bytes),
        (28_240_000_000, 33_500_745_728)
    );
    assert_eq!((c.memory_percent, c.memory_tone), (Some(84), Tone::Warn));
    assert_eq!(c.nodes_counted, 2);
    assert_eq!(
        c.not_measured,
        vec![UnmeasuredNode {
            node: N3.to_owned(),
            why: NotMeasured::NoSeries
        }]
    );

    // The Nodes list says the same: figures for the two, "not measured" for ip-10-4-3-08, and
    // unknown for the node that is not Ready.
    let nodes = api.watch_nodes(&staging());
    wait_until(|| nodes.latest().is_some());
    let latest = nodes.latest().expect("listed");
    let QueryResult::Value(rows) = latest.as_ref() else {
        panic!("nodes: {latest:?}");
    };
    let rows = &rows.value;
    let metrics = wait_ticket(api.node_metrics(&staging()));
    let host = wait_ticket(api.host_usage(&staging()).expect("asked"));
    let cells = Api::node_usage_with(rows, &metrics, Some(&host));
    let label = |node: &str| {
        if let Cell::Status { label, .. } = &cells[node].cpu {
            label.clone()
        } else {
            format!("{:?}", cells[node].cpu)
        }
    };
    // 2860 of 4000 m = 71.5 %, rounded down for the cell (as with metrics-server): 71 %.
    assert_eq!(label(N1), "2860m (71%)");
    // 3560 of 4000 = 89 %.
    assert_eq!(label(N2), "3560m (89%)");
    assert_eq!(
        cells[N2].memory_percent,
        Some(92),
        "15 462 000 000 / 16 750 372 864 = 92.3 %"
    );
    let Cell::Unknown { reason } = &cells[N3].cpu else {
        panic!("not measured is not a figure");
    };
    assert!(reason.starts_with(NOT_MEASURED), "{reason}");
    assert_eq!(cells[N3].cpu_percent, None);
    let Cell::Unknown { reason } = &cells[N4].memory else {
        panic!("a node that is not Ready has no figure");
    };
    assert!(!reason.starts_with(NOT_MEASURED), "{reason}");
}

#[test]
fn node_exporter_not_scraped_is_unsupported_naming_it() {
    let mut prom = PromScenario::demo();
    for query in kubecortex_core::UsageQuery::NODE {
        prom.instant.remove(&query);
    }
    let api = reachable(&prom);
    let host = wait_ticket(api.host_usage(&staging()).expect("asked"));
    assert_eq!(
        host,
        QueryResult::Unsupported {
            reason: NODE_EXPORTER_NOT_SCRAPED.to_owned()
        }
    );
    assert_eq!(
        capacity_of(&api),
        QueryResult::Unsupported {
            reason: NODE_EXPORTER_NOT_SCRAPED.to_owned()
        }
    );
}

#[test]
fn an_unconfirmed_source_is_never_asked() {
    let api = api_over(Arc::new(FixtureBackend::demo_with_prometheus(
        Some(&PromScenario::demo()),
        false,
    )));
    // Found, not confirmed: nothing is asked (owner decision 2026-12-01).
    api.metrics_open(&staging());
    wait_until(|| !api.metrics_source(&staging()).checking);
    assert!(api.host_usage(&staging()).is_none());
}

fn running(namespace: &str, name: &str) -> kubecortex_core::PodRow {
    pod(
        namespace,
        name,
        "Running",
        (1, 1),
        0,
        None,
        Duration::from_secs(600),
    )
}

#[test]
fn pods_take_cadvisor_when_there_is_no_metrics_server() {
    let api = reachable(&PromScenario::demo());
    let scope = kubecortex_core::NamespaceScope::All;
    let usage = wait_ticket(api.pods_usage(&staging(), &scope));
    assert_eq!(usage.prometheus(), Some("monitoring/kube-prom-prometheus"));
    let of = |ns: &str, name: &str| {
        usage
            .of(&running(ns, name))
            .map(|u| (u.cpu_millis, u.memory_bytes))
    };
    // 0.2051 cores = 205.1 m, rounded up: 206 m. 337 641 472 bytes as sent.
    assert_eq!(
        of("checkout", "checkout-api-7d9f8c6b5-2xkqp"),
        Ok((206, 337_641_472))
    );
    // 0.198 cores = 198 m exactly.
    assert_eq!(
        of("checkout", "checkout-api-7d9f8c6b5-9wq4m"),
        Ok((198, 333_447_168))
    );
    // 0.051 = 51 m; 0.12 = 120 m.
    assert_eq!(
        of("ingress", "edge-proxy-6c9d8f7b4-4m2wx"),
        Ok((51, 101_711_872))
    );
    assert_eq!(
        of("payments", "payments-gateway-66b4d7c8f-lm5sd"),
        Ok((120, 251_658_240))
    );
    // cart-worker runs and has no cAdvisor series: not measured, never 0.
    assert_eq!(
        of("checkout", "cart-worker-5c8b7f9d4-hh2lz"),
        Err(NoUsage::NotMeasured)
    );
    assert_eq!(usage.nothing(), None);
}

#[test]
fn pods_say_cadvisor_is_not_scraped_when_it_has_no_series() {
    let api = reachable(&PromScenario::demo().without_cadvisor());
    let usage = wait_ticket(api.pods_usage(&staging(), &kubecortex_core::NamespaceScope::All));
    assert_eq!(usage.nothing(), Some(&NoUsage::NotScraped));
    assert_eq!(
        usage.of(&running("checkout", "checkout-api-7d9f8c6b5-2xkqp")),
        Err(NoUsage::NotScraped)
    );
}

#[test]
fn with_a_metrics_server_prometheus_is_not_used_for_pods() {
    let api = api_over(Arc::new(FixtureBackend::demo_with_prometheus(
        Some(&PromScenario::demo()),
        true,
    )));
    api.metrics_use_candidate(&staging(), &mock_kube_prom())
        .expect("saved");
    wait_until(|| !api.metrics_source(&staging()).checking);
    let usage = wait_ticket(api.pods_usage(&staging(), &kubecortex_core::NamespaceScope::All));
    assert_eq!(usage.prometheus(), None);
    // The metrics server's own figure (fixture `demo_usage`: 205 m), not cAdvisor's 206.
    assert_eq!(
        usage
            .of(&running("checkout", "checkout-api-7d9f8c6b5-2xkqp"))
            .map(|u| u.cpu_millis),
        Ok(205)
    );
}
