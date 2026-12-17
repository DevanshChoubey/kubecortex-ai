//! The Overview screen (`SCREENS.overview` in `design/mock/index.html`): four stat cards (nodes
//! ready, pods running, deployments available, control plane), Needs attention, Capacity,
//! Objects by kind and Recent warnings.
//!
//! - Every figure is `Api::overview`'s (rule C5). The screen maps values to widgets: it counts
//!   nothing and picks no tone. The one figure it works out is the ring's display-only percent
//!   from the engine's sums ([`words::percent`]).
//! - Before the first answer every card says "Loading", never 0 (rule A1). A count that is
//!   forbidden, failed or partial says so in words, per card and per row.
//! - Capacity is a snapshot of node metrics with its time (rule A2) and names the nodes left out
//!   of the totals. With no metrics server it is node-exporter's through the context's
//!   Prometheus, labelled so (2026-12-17); while there are none, CPU and Memory say "Unknown"
//!   with one quiet line saying why, never 0%. There is no banner above the cards.
//! - A click on a row of Objects by kind opens that kind's list; problems and warnings link to
//!   their objects where the app can go there. Clicks become [`Request::Open`] for the app.
//! - The page scrolls as a whole; its tables are at most nine rows, so they are not virtualised.

mod capacity;
mod cards;
mod layout;
mod panels;
mod words;

#[cfg(test)]
mod rig;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_prometheus;

use super::metrics::MetricsEvent;
use super::states;
use super::usage_source::{self, Why};
use super::{Feeds, Request, context_name};
use crate::screens::events::Target;
use crate::shell::{ContentCtx, NavItem};
use crate::theme::{self, Theme};
use egui::{ScrollArea, Ui};
use kubecortex_core::{NodeUsage, Overview, QueryResult};

/// Draws the Overview's body: the freshness line, then the page or the state the result is in.
pub(crate) fn show(
    ui: &mut Ui,
    ctx: &mut ContentCtx<'_>,
    feeds: &Feeds<'_>,
    out: &mut Vec<Request>,
) {
    ctx.freshness_line(
        ui,
        feeds.overview,
        "pods, nodes, deployments and events",
        feeds.pods.started,
    );
    ui.add_space(12.0);
    let theme = ctx.theme;
    let zone = ctx.view.zone;
    match feeds.overview {
        Some(QueryResult::Unsupported { reason }) => {
            states::unsupported(ui, &theme, "the overview", reason);
        }
        Some(QueryResult::Error(error)) => {
            states::failed(ui, &theme, "the overview", context_name(ctx), error);
        }
        Some(QueryResult::Value(_)) | None => {
            let result = panels::partial_of(feeds.overview);
            let context = ctx.context().map(|c| (c.id.clone(), c.name.clone()));
            let fallback = match (feeds.metrics, &context) {
                (Some(QueryResult::Unsupported { .. }), Some((id, name))) => {
                    Some(usage_source::why(
                        &feeds.api.metrics_source(id),
                        name,
                        usage_source::host_said(feeds.host),
                    ))
                }
                _ => None,
            };
            let settings = ScrollArea::vertical()
                .id_salt("overview-page")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    page(
                        ui,
                        &theme,
                        zone,
                        result,
                        (feeds.metrics, fallback.as_ref()),
                        out,
                    )
                })
                .inner;
            if settings && let Some((id, _)) = context {
                out.push(Request::Metrics(MetricsEvent::Settings(id)));
            }
        }
    }
}

/// The notice and the two grids of cards.
fn page(
    ui: &mut Ui,
    theme: &Theme,
    zone: crate::shell::ClockZone,
    result: Option<(&Overview, bool)>,
    metrics: (Option<&QueryResult<Vec<NodeUsage>>>, Option<&Why>),
    out: &mut Vec<Request>,
) -> bool {
    let overview = result.map(|(o, _)| o);
    let mut settings = false;
    let (tile_weights, panel_weights) = layout::weights(ui.available_width());
    layout::grid(
        ui,
        "overview-stats",
        (layout::TILE_GAP, tile_weights),
        4,
        |ui, i, width, height| {
            cards::draw(ui, theme, overview, i, (width, height));
        },
    );
    layout::grid(
        ui,
        "overview-panels",
        (layout::GAP, panel_weights),
        4,
        |ui, i, width, height| {
            let size = (width, height);
            match i {
                0 => {
                    let all = layout::panel(
                        ui,
                        theme,
                        size,
                        (
                            theme::icons::WARNING,
                            "Needs attention",
                            Some(("All problems", NavItem::Problems)),
                        ),
                        |ui| panels::attention(ui, theme, result, out),
                    );
                    if all {
                        out.push(Request::Open(Target::Screen(NavItem::Problems)));
                    }
                }
                1 => {
                    layout::panel(
                        ui,
                        theme,
                        size,
                        (theme::icons::GAUGE, "Capacity", None),
                        |ui| settings = capacity::body(ui, theme, zone, overview, metrics),
                    );
                }
                2 => {
                    layout::panel(
                        ui,
                        theme,
                        size,
                        (theme::icons::STACK_SIMPLE, "Objects by kind", None),
                        |ui| panels::by_kind(ui, theme, overview, out),
                    );
                }
                _ => {
                    let all = layout::panel(
                        ui,
                        theme,
                        size,
                        (
                            theme::icons::BELL,
                            "Recent warnings",
                            Some(("Events", NavItem::Events)),
                        ),
                        |ui| panels::warnings(ui, theme, zone, result, out),
                    );
                    if all {
                        out.push(Request::Open(Target::Screen(NavItem::Events)));
                    }
                }
            }
        },
    );
    settings
}
