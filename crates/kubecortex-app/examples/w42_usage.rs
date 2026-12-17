//! Renders Overview, Nodes and Pods without a metrics server, with the context's Prometheus as the
//! source, and the SRE agent's "In progress" entry points, to PNG files for comparing with the
//! W42 mock shots: `cargo run -p kubecortex-app --example w42_usage -- <dir>` (default
//! `target/screens`). Each file is named `app-<mock shot>.png` after the mock shot it pairs with.
//!
//! It drives the app headlessly over `FixtureBackend` (fictional data, no cluster) and renders
//! with `egui_kittest`'s wgpu renderer. It needs a wgpu adapter (a GPU or a software one such as
//! lavapipe); no test and no gate uses it. It never sends input to a real window.

#![expect(
    clippy::print_stdout,
    reason = "a command-line tool that reports the files it wrote"
)]

use anyhow::{Context as _, Result, bail};
use egui_kittest::{Harness, kittest::Queryable};
use kubecortex_api::{FixtureBackend, PromScenario, SettingsStore, fixture_epoch, mock_kube_prom};
use kubecortex_app::app::{App, Services};
use kubecortex_app::shell::ClockZone;
use kubecortex_core::{Clock, MetricsSource, Settings};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

type H = Harness<'static, App>;

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> SystemTime {
        fixture_epoch()
    }
}

/// `staging-eu` with no metrics server and `prom` as its Prometheus, set as its metrics source
/// when `confirmed`.
fn harness(prom: &PromScenario, confirmed: bool) -> H {
    let backend = FixtureBackend::demo_with_prometheus(Some(prom), false);
    let mut settings = Settings::default();
    if confirmed {
        settings.metrics_sources.insert(
            "staging-eu".to_owned(),
            MetricsSource::use_candidate(&mock_kube_prom()),
        );
    }
    let services = Services {
        settings: Some(Arc::new(SettingsStore::in_memory(settings))),
        ..Services::default()
    };
    let app = App::with_services(
        Arc::new(backend),
        Arc::new(FixedClock),
        Arc::new(|| {}),
        services,
    )
    .with_zone(ClockZone::Utc);
    let h = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .wgpu()
        .build_ui_state(
            |ui, app: &mut App| {
                let id = egui::Id::new("w42-example-installed");
                if ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false) {
                    app.show(ui);
                } else {
                    kubecortex_app::theme::install(ui.ctx());
                    ui.ctx().data_mut(|d| d.insert_temp(id, true));
                }
            },
            app,
        );
    h.ctx.set_theme(egui::Theme::Light);
    h
}

fn wait_for(h: &mut H, what: &str, ready: impl Fn(&H) -> bool) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        h.step();
        if ready(h) {
            return Ok(());
        }
        if Instant::now() > deadline {
            bail!("timed out waiting for {what}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn has(h: &H, text: &str) -> bool {
    h.query_all_by_label_contains(text).next().is_some()
}

/// Opens staging-eu (Alt+2), then `screen` from the sidebar.
fn open(h: &mut H, screen: &str) -> Result<()> {
    wait_for(h, "the context list", |h| has(h, "Pick a context"))?;
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Num2);
    wait_for(h, "the namespaces answer", |h| has(h, "Live, watching"))?;
    go(h, screen)
}

fn go(h: &mut H, screen: &str) -> Result<()> {
    let entry = h
        .get_all_by_label(screen)
        .next()
        .with_context(|| format!("no {screen} entry"))?;
    entry.click();
    h.run_steps(3);
    Ok(())
}

fn save(h: &mut H, dir: &Path, name: &str) -> Result<()> {
    h.run_steps(6);
    let image = h.render().map_err(anyhow::Error::msg)?;
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("app-{name}.png"));
    image
        .save(&path)
        .with_context(|| path.display().to_string())?;
    println!("{}", path.display());
    Ok(())
}

fn usage(dir: &Path) -> Result<()> {
    let mut h = harness(&PromScenario::demo(), true);
    open(&mut h, "Overview")?;
    wait_for(&mut h, "the rings", |h| has(h, "Ring 58%"))?;
    save(&mut h, dir, "a01-overview-prom")?;
    go(&mut h, "Nodes")?;
    wait_for(&mut h, "the node cells", |h| has(h, "2860m (71%)"))?;
    save(&mut h, dir, "e01-nodes-prom")?;
    go(&mut h, "Pods")?;
    wait_for(&mut h, "the pod cells", |h| has(h, "206m"))?;
    save(&mut h, dir, "e05-pods-prom-cadvisor")?;

    let mut h = harness(&PromScenario::demo().without_node_exporter_on_3_08(), true);
    open(&mut h, "Overview")?;
    wait_for(&mut h, "the rings", |h| has(h, "Ring 80%"))?;
    save(&mut h, dir, "a02-overview-prom-node-left-out")?;
    go(&mut h, "Nodes")?;
    wait_for(&mut h, "the left-out line", |h| {
        has(h, "has no node-exporter series")
    })?;
    save(&mut h, dir, "e02-nodes-prom-node-left-out")?;

    let mut h = harness(&PromScenario::demo(), false);
    open(&mut h, "Overview")?;
    wait_for(&mut h, "the reason", |h| {
        has(h, "used only after you confirm it")
    })?;
    save(&mut h, dir, "b04-overview-not-confirmed")?;

    let mut h = harness(&PromScenario::demo().without_cadvisor(), true);
    open(&mut h, "Pods")?;
    wait_for(&mut h, "the reason", |h| {
        has(h, "Prometheus does not scrape cAdvisor")
    })?;
    save(&mut h, dir, "e08-pods-cadvisor-not-scraped")
}

fn in_progress(dir: &Path) -> Result<()> {
    let mut h = harness(&PromScenario::demo(), true);
    open(&mut h, "Overview")?;
    wait_for(&mut h, "the rings", |h| has(h, "Ring 58%"))?;
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run_steps(3);
    h.get_by_role(egui::accesskit::Role::TextInput)
        .type_text("SRE agent");
    h.run_steps(3);
    save(&mut h, dir, "d07-palette")?;
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    h.key_press(egui::Key::Questionmark);
    wait_for(&mut h, "the keyboard map", |h| {
        has(h, "SRE agent (In progress)")
    })?;
    save(&mut h, dir, "d08-keymap")?;
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    go(&mut h, "Settings")?;
    wait_for(&mut h, "Settings", |h| has(h, "Appearance"))?;
    go(&mut h, "SRE agent")?;
    wait_for(&mut h, "the pane", |h| {
        has(h, "Runs while the app is open.")
    })?;
    save(&mut h, dir, "d04-settings-sre")
}

fn main() -> Result<()> {
    let dir = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from("target/screens"), PathBuf::from);
    usage(&dir)?;
    in_progress(&dir)
}
