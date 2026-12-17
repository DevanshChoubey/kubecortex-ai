//! The instant answers for the use read without a metrics API (2026-12-17): node-exporter for
//! `staging-eu`'s nodes and cAdvisor for some of its pods, as the decimal text Prometheus sends.
//! The answers go through the real parser and conversion (`prom::parse_instant`,
//! `metrics::usage_read`), so the fixture tests the same path a cluster does. Fictional (rule E7).
//!
//! The figures are the mock's (`design/mock/index.html`, `W42_PNODES`):
//!
//! | node | cores | CPU used | `MemTotal` | used (`MemTotal - MemAvailable`) | matched by |
//! |---|---|---|---|---|---|
//! | ip-10-4-1-21 | 4 | 2.86 | 16 750 372 864 | 12 778 000 000 | `node` label |
//! | ip-10-4-2-57 | 4 | 3.56 | 16 750 372 864 | 15 462 000 000 | `instance` host = `InternalIP` |
//! | ip-10-4-3-08 | 4 | 0.48 | 16 750 372 864 | 3 866 000 000 | `instance` host = `InternalIP` |
//!
//! ip-10-4-1-90 is not Ready and has no series. The pods: `cart-worker-5c8b7f9d4-hh2lz` runs and
//! has no cAdvisor series (not measured, never 0).

use super::metrics::PromScenario;
use super::metrics_demo_objects::NODE_1_21;
use kubecortex_core::{QueryResult, UsageQuery, UsageSample};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// One series: its labels and its value as Prometheus writes it.
pub(crate) type InstantSeries = (BTreeMap<String, String>, String);

fn labels(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// The three Ready nodes' node-exporter targets.
fn targets() -> [(BTreeMap<String, String>, [&'static str; 4]); 3] {
    // [cores, CPU used, MemTotal, MemTotal - MemAvailable]
    [
        (
            labels(&[
                ("instance", "10.42.1.7:9100"),
                ("job", "node-exporter"),
                ("node", NODE_1_21),
            ]),
            ["4", "2.86", "16750372864", "12778000000"],
        ),
        (
            labels(&[("instance", "10.4.2.57:9100"), ("job", "node-exporter")]),
            ["4", "3.56", "16750372864", "15462000000"],
        ),
        (
            labels(&[("instance", "10.4.3.8:9100"), ("job", "node-exporter")]),
            ["4", "0.48", "16750372864", "3866000000"],
        ),
    ]
}

/// cAdvisor per pod: `(namespace, pod, CPU cores, working set bytes)`.
const PODS: [(&str, &str, &str, &str); 5] = [
    (
        "checkout",
        "checkout-api-7d9f8c6b5-2xkqp",
        "0.2051",
        "337641472",
    ),
    (
        "checkout",
        "checkout-api-7d9f8c6b5-9wq4m",
        "0.198",
        "333447168",
    ),
    (
        "ingress",
        "edge-proxy-6c9d8f7b4-4m2wx",
        "0.051",
        "101711872",
    ),
    (
        "payments",
        "payments-gateway-66b4d7c8f-lm5sd",
        "0.12",
        "251658240",
    ),
    (
        "payments",
        "payments-gateway-66b4d7c8f-x2v9p",
        "0.11",
        "242221056",
    ),
];

/// The demo's instant answers.
pub(super) fn demo_instant() -> BTreeMap<UsageQuery, Vec<InstantSeries>> {
    let mut all: BTreeMap<UsageQuery, Vec<InstantSeries>> = BTreeMap::new();
    for (target, values) in targets() {
        for (query, value) in UsageQuery::NODE.into_iter().zip(values) {
            all.entry(query)
                .or_default()
                .push((target.clone(), value.to_owned()));
        }
    }
    for (namespace, pod, cpu, memory) in PODS {
        let l = labels(&[("namespace", namespace), ("pod", pod)]);
        all.entry(UsageQuery::PodCpu)
            .or_default()
            .push((l.clone(), cpu.to_owned()));
        all.entry(UsageQuery::PodMemory)
            .or_default()
            .push((l, memory.to_owned()));
    }
    all
}

impl PromScenario {
    /// The mock's `promgap`: node-exporter has no series for ip-10-4-3-08.
    #[must_use]
    pub fn without_node_exporter_on_3_08(mut self) -> Self {
        for query in UsageQuery::NODE {
            if let Some(series) = self.instant.get_mut(&query) {
                series.retain(|(l, _)| {
                    l.get("instance").map(String::as_str) != Some("10.4.3.8:9100")
                });
            }
        }
        self
    }

    /// The mock's e08: Prometheus answers but does not scrape cAdvisor.
    #[must_use]
    pub fn without_cadvisor(mut self) -> Self {
        for query in UsageQuery::POD {
            self.instant.remove(&query);
        }
        self
    }
}

/// `query`'s answer through the real parser and conversion.
pub(super) fn answer(prom: &PromScenario, query: UsageQuery) -> QueryResult<Vec<UsageSample>> {
    let result: Vec<Value> = prom
        .instant
        .get(&query)
        .into_iter()
        .flatten()
        .map(|(metric, value)| json!({"metric": metric, "value": [1_765_980_375, value]}))
        .collect();
    let body = json!({"status": "success", "data": {"resultType": "vector", "result": result}});
    match kubecortex_kube::prometheus::parse_instant(&body) {
        Ok(parsed) => crate::metrics::usage_read(query, &parsed, super::io::scoped),
        Err(error) => QueryResult::Unsupported {
            reason: format!("the fixture's answer did not parse: {error}"),
        },
    }
}
