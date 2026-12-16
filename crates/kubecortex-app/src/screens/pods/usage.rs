//! The CPU and Memory columns (Wave 24): the metrics server's plain figures, or, when the cluster
//! serves no metrics API, cAdvisor's through the context's Prometheus (2026-12-17). A pod without
//! one shows a dash with its reason on hover ("not measured" when Prometheus has no series for
//! it), never a zero (rule A1). One quiet line under the list says where the figures come from.

use super::super::table::Sort;
use super::super::text_cell_response;
use super::{CPU, MEMORY};
use crate::theme::Theme;
use egui::{RichText, Ui};
use kubecortex_api::{NoUsage, PodsUsage, size_words};
use kubecortex_core::PodRow;
use std::cmp::Ordering;

/// The figure a column shows for `pod`, as a number to sort by.
fn figure(usage: Option<&PodsUsage>, pod: &PodRow, column: usize) -> Option<u64> {
    let usage = usage?.of(pod).ok()?;
    Some(if column == CPU {
        usage.cpu_millis
    } else {
        usage.memory_bytes
    })
}

/// Orders by CPU or memory. A pod whose figure is not known is last, whichever way it runs.
pub(super) fn sort(shown: &mut [&PodRow], sort: Sort, usage: Option<&PodsUsage>) {
    if sort.column != CPU && sort.column != MEMORY {
        return;
    }
    let key = |pod: &PodRow| figure(usage, pod, sort.column);
    shown.sort_by(|a, b| match (key(a), key(b)) {
        (Some(a), Some(b)) if sort.descending => b.cmp(&a),
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    });
}

/// Why there is no figure.
fn reason(why: &NoUsage) -> String {
    match why {
        NoUsage::NoMetricsServer => "No metrics server".to_owned(),
        NoUsage::NoAccess => "No access".to_owned(),
        NoUsage::NotRunning => "Not running, so not sampled".to_owned(),
        NoUsage::NotSampled => "Not sampled yet".to_owned(),
        NoUsage::Failed(message) => format!("Could not be read: {message}"),
        NoUsage::NotMeasured => {
            "Not measured: Prometheus has no cAdvisor series for this pod".to_owned()
        }
        NoUsage::NotScraped => "Prometheus does not scrape cAdvisor".to_owned(),
    }
}

/// One cell of either column.
pub(super) fn cell(
    ui: &mut Ui,
    theme: &Theme,
    usage: Option<&PodsUsage>,
    (pod, column): (&PodRow, usize),
) {
    let p = theme.palette;
    let words = match usage.map(|usage| usage.of(pod)) {
        Some(Ok(usage)) if column == CPU => Ok(format!("{}m", usage.cpu_millis)),
        Some(Ok(usage)) => Ok(size_words(usage.memory_bytes)),
        Some(Err(why)) => Err((reason(&why), why == NoUsage::NotMeasured)),
        None => Err(("Reading it".to_owned(), false)),
    };
    match words {
        Ok(words) => {
            text_cell_response(ui, RichText::new(words).color(p.ink));
        }
        // Prometheus has no series for this running pod: "not measured", never 0.
        Err((why, true)) => {
            text_cell_response(ui, RichText::new("not measured").color(p.ink_3)).on_hover_text(why);
        }
        Err((why, false)) => {
            text_cell_response(ui, RichText::new("\u{2013}").color(p.ink_3)).on_hover_text(why);
        }
    }
}

/// The quiet line under the list: where CPU and memory come from when the cluster serves no
/// metrics API, or why no pod has a figure. `source` is the context's name and its metrics
/// source. `true` when "Metrics source settings" was clicked.
pub(super) fn note(
    ui: &mut Ui,
    theme: &Theme,
    (usage, source): (
        Option<&PodsUsage>,
        Option<(&str, &kubecortex_core::MetricsSourceView)>,
    ),
    zone: crate::shell::ClockZone,
) -> bool {
    under_list(ui, theme, words(usage, source, zone))
}

/// The line's words and whether it links to the metrics source settings.
fn words(
    usage: Option<&PodsUsage>,
    source: Option<(&str, &kubecortex_core::MetricsSourceView)>,
    zone: crate::shell::ClockZone,
) -> Option<(String, bool)> {
    use crate::screens::usage_source;
    let usage = usage?;
    if let Some(prometheus) = usage.prometheus() {
        return match usage.nothing() {
            Some(NoUsage::NotScraped) => Some((
                "No metrics server in this cluster, and Prometheus does not scrape cAdvisor \
                 (container_cpu_usage_seconds_total has no series). Pod CPU and memory are \
                 unknown, not 0."
                    .to_owned(),
                true,
            )),
            Some(NoUsage::Failed(why)) => Some((
                format!(
                    "No metrics server in this cluster, and Prometheus can't be read: {why}. Pod \
                     CPU and memory are unknown, not 0."
                ),
                true,
            )),
            Some(NoUsage::NoAccess) => Some((
                format!(
                    "No metrics server in this cluster, and your account may not query {prometheus}. \
                     Pod CPU and memory are unknown, not 0."
                ),
                true,
            )),
            Some(
                NoUsage::NoMetricsServer
                | NoUsage::NotRunning
                | NoUsage::NotSampled
                | NoUsage::NotMeasured,
            )
            | None => {
                let at = usage.sampled_at().map_or_else(String::new, |at| {
                    format!(", sampled {}", crate::shell::format_hms(at, zone))
                });
                Some((
                    format!(
                        "CPU and memory from Prometheus, {prometheus}{at}: containers, from \
                         cAdvisor (memory is the working set). No metrics server in this cluster. \
                         A pod with no series says not measured, not 0."
                    ),
                    false,
                ))
            }
        };
    }
    match usage.nothing()? {
        NoUsage::NoMetricsServer => {
            let (name, view) = source?;
            let why = usage_source::why(view, name, None);
            Some((
                usage_source::no_figures(&why, "Pod CPU and memory"),
                !why.checking,
            ))
        }
        NoUsage::NoAccess => Some((
            "Your account cannot read pod metrics (pods.metrics.k8s.io, list), so CPU and memory \
             are unknown, not 0."
                .to_owned(),
            false,
        )),
        NoUsage::Failed(why) => Some((
            format!("CPU and memory could not be read, so they are unknown, not 0: {why}"),
            false,
        )),
        NoUsage::NotRunning | NoUsage::NotSampled | NoUsage::NotMeasured | NoUsage::NotScraped => {
            None
        }
    }
}

/// The line under the list ([`crate::screens::usage_source::under`]).
fn under_list(ui: &mut Ui, theme: &Theme, words: Option<(String, bool)>) -> bool {
    crate::screens::usage_source::under(ui, theme, "pods-usage-note", words)
}

#[cfg(test)]
mod tests {
    use super::*;

    // derived: a press belongs to the widget whose id it began on, so the note may not shift ids
    // (it once made a click on Status sort by Namespace).
    #[test]
    fn the_note_moves_no_row_and_changes_no_id() {
        let next = |words: Option<&str>| {
            let next = std::cell::Cell::new(None);
            egui::__run_test_ui(|ui| {
                under_list(ui, &Theme::dark(), words.map(|w| (w.to_owned(), false)));
                next.set(Some((ui.next_auto_id(), ui.cursor().min)));
            });
            next.get().expect("the frame ran")
        };
        assert_eq!(next(Some("No metrics server")), next(None));
    }
}
