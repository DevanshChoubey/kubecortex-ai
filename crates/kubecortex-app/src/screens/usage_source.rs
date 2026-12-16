//! The one quiet line the Overview's Capacity, Nodes and Pods draw when the cluster serves no
//! metrics API (owner decision 2026-12-17; `design/mock/NOTES.md` "Overview capacity without
//! metrics-server"): where the figures come from, or why there are none. It replaces the old
//! banner; it is never an amber box (no error banners) and never says 0 for unmeasured use.

use crate::theme::{Palette, Theme};
use egui::{Frame, Margin, RichText, Ui};
use kubecortex_core::{
    ExternalFailure, MetricsSourceStatus, MetricsSourceView, NodeExporterUsage, QueryResult,
    UnreachableCause,
};

/// Why there are no figures, from the metrics source's state. `checking` is true while an answer
/// is still coming (detection, the check, or the first read).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Why {
    /// The clause after "No metrics server in this cluster, and".
    pub(crate) words: String,
    /// Whether an answer is still coming.
    pub(crate) checking: bool,
}

/// The source's state in words, for a cluster with no metrics API. `exporter` is what the read
/// of the figures said once the source can be asked (`None` while it reads).
pub(crate) fn why(
    view: &MetricsSourceView,
    context: &str,
    exporter: Option<Result<(), String>>,
) -> Why {
    let checking = |words: String| Why {
        words,
        checking: true,
    };
    let unknown = |words: String| Why {
        words,
        checking: false,
    };
    if view.checking {
        return if matches!(view.status, MetricsSourceStatus::Configured(_)) {
            checking("the metrics source you set is being checked".to_owned())
        } else {
            checking(format!(
                "KubeCortex AI is looking for Prometheus in {context}"
            ))
        };
    }
    if let Some(error) = &view.discover_error {
        return unknown(format!(
            "KubeCortex AI could not look for Prometheus: {error}"
        ));
    }
    let cannot = |detail: String| unknown(format!("Prometheus can't be read: {detail}"));
    match &view.status {
        MetricsSourceStatus::NotChecked => checking(format!(
            "KubeCortex AI is looking for Prometheus in {context}"
        )),
        MetricsSourceStatus::Configured(_) => {
            checking("the metrics source you set is being checked".to_owned())
        }
        MetricsSourceStatus::NoneFound => {
            unknown("no Prometheus was found when KubeCortex AI looked".to_owned())
        }
        MetricsSourceStatus::Detected { candidates } if candidates.len() > 1 => unknown(format!(
            "{} possible Prometheus Services were found; none is used until you pick one",
            candidates.len()
        )),
        MetricsSourceStatus::Detected { .. } => {
            unknown("Prometheus was found but is used only after you confirm it".to_owned())
        }
        MetricsSourceStatus::Off => unknown(format!("the metrics source is off for {context}")),
        MetricsSourceStatus::ProxyForbidden { .. } => {
            cannot("the API server proxy is forbidden for your account".to_owned())
        }
        MetricsSourceStatus::BackendAuthRefused { status } => {
            cannot(format!("an auth proxy in front of it answered {status}"))
        }
        MetricsSourceStatus::ControlPlaneCannotReach { .. } => {
            cannot("the control plane cannot reach the pod".to_owned())
        }
        MetricsSourceStatus::NoAnswerThroughProxy { seconds, .. } => cannot(format!(
            "no answer through the API server proxy within {seconds} s"
        )),
        MetricsSourceStatus::Unreachable { cause, detail } => cannot(match cause {
            UnreachableCause::NotPrometheus => "that port is not Prometheus".to_owned(),
            UnreachableCause::NoEndpoints => "the Service has no ready endpoints".to_owned(),
            UnreachableCause::ServiceNotFound => "the Service does not exist".to_owned(),
            UnreachableCause::Other => detail.clone(),
        }),
        MetricsSourceStatus::ExternalFailed(failure) => cannot(external_words(failure)),
        MetricsSourceStatus::Reachable { .. } | MetricsSourceStatus::ExportersMissing { .. } => {
            match exporter {
                None | Some(Ok(())) => checking("Prometheus is being read".to_owned()),
                Some(Err(why)) => unknown(why),
            }
        }
    }
}

/// An External source's failure, short.
fn external_words(failure: &ExternalFailure) -> String {
    match failure {
        ExternalFailure::Refused { status } => {
            format!("the address refused the request ({status})")
        }
        ExternalFailure::CannotConnect { detail } => format!("cannot connect ({detail})"),
        ExternalFailure::NotPrometheus { path, .. } => {
            format!("the address does not answer like Prometheus at {path}")
        }
        ExternalFailure::QueryRefused { detail } => format!("it refused the query ({detail})"),
        ExternalFailure::Offline => "Offline is on, so nothing is sent".to_owned(),
        ExternalFailure::CredentialsUnavailable { detail } => {
            format!("its credentials are not available ({detail})")
        }
    }
}

/// What the node-exporter read said, for [`why`].
pub(crate) fn host_said(
    host: Option<&QueryResult<NodeExporterUsage>>,
) -> Option<Result<(), String>> {
    match host? {
        QueryResult::Value(_) => Some(Ok(())),
        QueryResult::Unsupported { reason } => Some(Err(reason.clone())),
        QueryResult::Error(error) => {
            Some(Err(format!("Prometheus can't be read: {}", error.message)))
        }
    }
}

/// "No metrics server in this cluster, and {why}. ..." with what the user can expect.
pub(crate) fn no_figures(why: &Why, what: &str) -> String {
    if why.checking {
        format!(
            "No metrics server in this cluster, and {}. {what} are shown when it answers; until \
             then they are unknown, not 0.",
            why.words
        )
    } else {
        format!(
            "No metrics server in this cluster, and {}. {what} are unknown, not 0.",
            why.words
        )
    }
}

/// The quiet line: a gauge icon and small grey words, and "Metrics source settings" as a link
/// when `settings`. `true` when the link was clicked.
pub(crate) fn line(ui: &mut Ui, theme: &Theme, text: &str, settings: bool) -> bool {
    let p: &Palette = &theme.palette;
    let mut clicked = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            RichText::new(egui_phosphor::regular::GAUGE)
                .size(13.0)
                .color(p.ink_3),
        );
        ui.label(RichText::new(text).size(12.0).color(p.ink_2));
        if settings {
            clicked = ui
                .link(RichText::new("Metrics source settings").size(12.0))
                .clicked();
        }
    });
    clicked
}

/// [`line`] under a list, drawn after it as a bottom panel `id`. It comes later than the rows, so
/// it neither moves them nor changes their ids (a press would end on another row or header), and
/// rows do not jump when it appears. `true` when "Metrics source settings" was clicked.
pub(crate) fn under(
    ui: &mut Ui,
    theme: &Theme,
    id: &'static str,
    words: Option<(String, bool)>,
) -> bool {
    let Some((words, settings)) = words else {
        // What a panel takes.
        ui.skip_ahead_auto_ids(1);
        return false;
    };
    let frame = Frame::new()
        .inner_margin(Margin::symmetric(0, 4))
        .outer_margin(Margin::symmetric(0, 6));
    egui::Panel::bottom(id)
        .frame(frame)
        .resizable(false)
        .show_separator_line(false)
        .show(ui, |ui| line(ui, theme, &words, settings))
        .inner
}
