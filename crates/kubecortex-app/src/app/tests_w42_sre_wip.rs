//! The SRE agent while it is in progress, through the whole app (the release build's default).
//!
//! provenance: derived: owner decision 2026-12-17 (answer 1, option A: the whole agent disabled
//! and tagged "In progress"; answer 4: no tag on the rail) and `design/mock/NOTES.md` "Assistant
//! in progress (2026-12-17)", entry points 1, 3, 4, 5, 10, 11, 12 and 13: each stays visible,
//! tagged, and does nothing on click, key or call. Fictional data only (rule E7).

use super::tests_settings::press_level;
use crate::app::tests::{TestClock, harness_over, has_label, wait_until};
use crate::app::tests_support::{frames, running, shown};
use crate::app::*;
use crate::screens::sre::fixture::{issue, judged};
use egui_kittest::kittest::{NodeT, Queryable};
use kubecortex_api::sre::IssueBook;
use kubecortex_api::{FixtureBackend, SettingsStore};
use kubecortex_core::sre::{Severity, TriageVerdict};
use kubecortex_core::{McpIndicator, Settings, TriagePreset};

type H = egui_kittest::Harness<'static, App>;

/// The app as released: `Services` names no `sre_in_progress`, so the const decides.
fn release() -> H {
    let mut settings = Settings::default();
    settings.sre_triage.preset = Some(TriagePreset::ClaudeCode);
    let services = Services {
        settings: Some(Arc::new(SettingsStore::in_memory(settings))),
        ..Services::default()
    };
    let app = App::with_services(
        Arc::new(FixtureBackend::demo()),
        Arc::new(TestClock::default()),
        Arc::new(|| {}),
        services,
    )
    .with_zone(ClockZone::Utc);
    let mut h = harness_over(app, egui::vec2(1440.0, 1600.0));
    wait_until(&mut h, "the context list", |h| {
        has_label(h, "Pick a context")
    });
    h
}

#[test]
fn the_sidebar_w_and_go_to_leave_the_screen_as_it_is() {
    let mut h = release();
    assert!(running(&mut h).api.sre_in_progress());
    let before = running(&mut h).shell.current();
    // Entry point 1: tagged, greyed, a click does nothing.
    h.get_by_label("SRE agent, In progress").click();
    frames(&mut h, 3);
    assert_eq!(running(&mut h).shell.current(), before);
    // Entry point 3: W does nothing.
    h.key_press(egui::Key::W);
    frames(&mut h, 3);
    assert_eq!(running(&mut h).shell.current(), before);
    // Entry point 5: Go to lists it with the tag; Enter does nothing.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    frames(&mut h, 3);
    h.get_by_role(egui::accesskit::Role::TextInput)
        .type_text("SRE agent");
    frames(&mut h, 3);
    // The row says "In progress" where it says "Screen" (drawn, not a node), and is disabled.
    let row = h
        .get_all_by_label("SRE agent")
        .find(|n| n.accesskit_node().role() == egui::accesskit::Role::Button)
        .expect("the Go to row");
    assert!(
        row.accesskit_node().is_disabled(),
        "the Go to row is disabled"
    );
    h.key_press(egui::Key::Enter);
    frames(&mut h, 3);
    assert_ne!(running(&mut h).shell.current(), NavItem::SreAgent);
}

#[test]
fn open_issue_opens_nothing_and_no_row_offers_one() {
    let mut h = release();
    let staging = ContextId("staging-eu".to_owned());
    let alpha = judged(
        issue("staging-eu", "alpha", Severity::High, 120, 1),
        TriageVerdict::NeedsAttention,
    );
    let id = alpha.id.clone();
    let object = alpha.findings[0].object.clone();
    {
        let api = &running(&mut h).api;
        api.with_sre_issues(|b| *b = IssueBook::from_parts(vec![alpha], Vec::new()));
        api.sre_set_watched(&staging, true);
        api.sre_set_on(true);
        assert_eq!(api.sre_issue_for(&object), None, "no Open issue is offered");
        assert_eq!(api.sre_needs_attention(), 0, "no badge");
    }
    running(&mut h).open_sre_issue(&id);
    frames(&mut h, 3);
    assert_ne!(running(&mut h).shell.current(), NavItem::SreAgent);
}

#[test]
fn settings_says_so_in_one_line_and_its_controls_change_nothing() {
    let mut h = release();
    running(&mut h).open_sre_settings();
    wait_until(&mut h, "the SRE agent pane", |h| {
        has_label(h, "Runs while the app is open.")
    });
    assert!(shown(
        &h,
        "The SRE agent is being built and is not part of this release. Its settings are shown as they will be; none can be changed yet."
    ));
    press_level(&mut h, "Runs while the app is open.", "On");
    frames(&mut h, 3);
    let api = &running(&mut h).api;
    assert_eq!(api.sre_status().run, kubecortex_api::SreRun::Off);
    assert!(
        matches!(api.mcp_indicator(), McpIndicator::Off),
        "the MCP server was not started for the agent"
    );
}
