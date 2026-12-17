//! Overview, Nodes and Pods when the cluster serves no metrics API and the context's Prometheus
//! answers (owner decision 2026-12-17; `design/mock/NOTES.md` "Overview capacity without
//! metrics-server"), through the whole app.
//!
//! provenance: derived. The inputs are the decimal texts in kubecortex-api's
//! `fixture_backend/metrics_usage.rs` (the mock's `W42_PNODES`), worked by hand here:
//! - CPU: 2.86 + 3.56 + 0.48 = 6.90 of 3 x 4 = 12 cores, 57.5 % -> 58 % (half up).
//! - Memory: 12 778 000 000 + 15 462 000 000 + 3 866 000 000 = 32 106 000 000 bytes = 29.90 GiB
//!   of 3 x 16 750 372 864 = 50 251 118 592 bytes = 46.80 GiB, 63.89 % -> 64 %.
//! - Without ip-10-4-3-08: 6.42 of 8 cores (80.25 % -> 80 %), 28 240 000 000 = 26.30 GiB of
//!   33 500 745 728 = 31.20 GiB (84.29 % -> 84 %).
//! - The test clock stands at the fixture epoch, 08:00:00 UTC; the instant queries are asked then.

use super::rig::{H, go, see, shown};
use crate::app::tests::{TestClock, harness_over, has_label, wait_until};
use crate::app::{App, Services};
use crate::shell::ClockZone;
use egui_kittest::kittest::Queryable;
use kubecortex_api::{FixtureBackend, PromScenario, SettingsStore, mock_kube_prom};
use kubecortex_core::{MetricsSource, Settings};
use std::sync::Arc;

/// The words of the banner the Overview had above its cards (removed 2026-12-17).
const OLD_BANNER: &str = "The metrics API (metrics.k8s.io) is not served";

/// `staging-eu` with no metrics server, `prom` as its Prometheus and, when `confirmed`, that
/// Prometheus already set as its metrics source; the app on `screen`.
fn on(prom: &PromScenario, confirmed: bool, screen: &str) -> H {
    let backend = FixtureBackend::demo_with_prometheus(Some(prom), false);
    let mut settings = Settings::default();
    if confirmed {
        settings.metrics_sources.insert(
            "staging-eu".to_owned(),
            MetricsSource::use_candidate(&mock_kube_prom()),
        );
    }
    let app = App::with_services(
        Arc::new(backend),
        Arc::new(TestClock::default()),
        Arc::new(|| {}),
        Services {
            settings: Some(Arc::new(SettingsStore::in_memory(settings))),
            ..Services::default()
        },
    )
    .with_zone(ClockZone::Utc);
    let mut h = harness_over(app, egui::vec2(1440.0, 900.0));
    wait_until(&mut h, "the context list", |h| {
        has_label(h, "Pick a context")
    });
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Num2);
    wait_until(&mut h, "the namespaces answer", |h| {
        has_label(h, "Live, watching")
    });
    go(&mut h, screen);
    h
}

#[test]
fn overview_shows_prometheus_rings_and_its_source_never_the_old_banner() {
    let mut h = on(&PromScenario::demo(), true, "Overview");
    see(&mut h, "6.9 of 12 cores, 3 nodes");
    see(&mut h, "29.9 of 46.8 GiB, 3 nodes");
    see(&mut h, "Ring 58%");
    see(&mut h, "Ring 64%");
    see(
        &mut h,
        "From Prometheus, monitoring/kube-prom-prometheus, sampled 08:00:00. No metrics server \
         here, so the metrics source is used.",
    );
    see(
        &mut h,
        "Whole nodes, from node-exporter (3 nodes counted). Left out and named here: \
         ip-10-4-1-90.example.internal",
    );
    assert!(!shown(&h, OLD_BANNER), "the old banner is gone");
    assert!(
        !shown(&h, "No metrics server in this cluster"),
        "no banner title"
    );
}

#[test]
fn a_ready_node_without_node_exporter_is_named_on_overview_and_nodes() {
    let prom = PromScenario::demo().without_node_exporter_on_3_08();
    let mut h = on(&prom, true, "Overview");
    see(&mut h, "6.42 of 8 cores, 2 nodes");
    see(&mut h, "26.3 of 31.2 GiB, 2 nodes");
    see(&mut h, "Ring 80%");
    see(&mut h, "Ring 84%");
    see(
        &mut h,
        "ip-10-4-3-08.example.internal (Ready, but no node-exporter series; not counted as 0)",
    );
    go(&mut h, "Nodes");
    see(
        &mut h,
        "CPU and memory from Prometheus, monitoring/kube-prom-prometheus, sampled 08:00:00: \
         whole nodes, from node-exporter. No metrics server in this cluster. \
         ip-10-4-3-08.example.internal has no node-exporter series, so it is not measured (not 0).",
    );
    // 2.86 of 4 cores = 71.5 %, the cell rounds down as with metrics-server: 71 %.
    see(&mut h, "2860m (71%)");
    see(&mut h, "3560m (89%)");
    assert!(
        h.query_all_by_label("not measured").count() >= 2,
        "CPU and Memory of ip-10-4-3-08 say not measured"
    );
}

#[test]
fn a_found_source_not_yet_confirmed_says_why_and_draws_no_ring() {
    let mut h = on(&PromScenario::demo(), false, "Overview");
    see(
        &mut h,
        "No metrics server in this cluster, and Prometheus was found but is used only after \
         you confirm it. This is not 0%.",
    );
    see(&mut h, "Unknown");
    h.get_by_label("Metrics source settings");
    assert!(!shown(&h, "Ring"), "no gauge without figures");
    assert!(!shown(&h, OLD_BANNER), "the old banner is gone");
}

#[test]
fn pods_take_cadvisor_and_a_pod_without_series_is_not_measured() {
    let mut h = on(&PromScenario::demo(), true, "Pods");
    see(
        &mut h,
        "CPU and memory from Prometheus, monitoring/kube-prom-prometheus, sampled 08:00:00: \
         containers, from cAdvisor",
    );
    // 0.2051 cores = 205.1 m, rounded up: 206 m.
    see(&mut h, "206m");
    // cart-worker runs with no cAdvisor series.
    see(&mut h, "not measured");
    assert!(
        !shown(&h, "This cluster has no metrics server"),
        "the old note is gone"
    );
}

#[test]
fn pods_say_cadvisor_is_not_scraped() {
    let mut h = on(&PromScenario::demo().without_cadvisor(), true, "Pods");
    see(
        &mut h,
        "No metrics server in this cluster, and Prometheus does not scrape cAdvisor",
    );
    assert!(!shown(&h, "206m"));
}
