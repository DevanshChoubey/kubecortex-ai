//! The SRE agent while it is in progress (owner decision 2026-12-17, answer 1: the whole agent is
//! disabled in this release). Derived from that decision and the coordinator's brief: the
//! detectors and the agent must not run or send anything; the saved files are left as they are,
//! so turning the agent back on (`kubecortex_core::sre::AGENT_IN_PROGRESS = false`) restores
//! what the user chose.
#![cfg(feature = "fixtures")]

use super::test_support::api_over_fixture;
use super::test_support_free::wait_ticket;
use super::{Api, SreRun};
use crate::sre::book::IssueBook;
use crate::sre::detect::Detection;
use crate::sre::triage::tests_brief::issue;
use crate::sre::{BookError, Links, Run, TriageError};
use crate::{FixtureBackend, SettingsStore};
use kubecortex_core::sre::WhatChanged;
use kubecortex_core::{ContextId, Settings, TriagePreset};
use std::collections::BTreeSet;
use std::sync::Arc;

fn release() -> Api {
    api_over_fixture(FixtureBackend::demo()).0
}

#[test]
fn the_release_build_has_the_agent_in_progress() {
    assert_eq!(
        release().sre_in_progress(),
        kubecortex_core::sre::AGENT_IN_PROGRESS
    );
    assert!(release().sre_in_progress(), "owner decision 2026-12-17");
}

#[test]
fn it_cannot_be_switched_on_and_says_off() {
    let api = release();
    api.sre_set_on(true);
    api.sre_set_triage_auto(true);
    api.sre_set_triage_automatic(true);
    let status = api.sre_status();
    assert_eq!(status.run, SreRun::Off);
    assert!(!status.triage_automatic);
}

#[test]
fn nothing_is_sent_and_no_command_runs() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let script = dir.path().join("fake.sh");
    std::fs::write(
        &script,
        format!(
            "touch '{}'\ncat > /dev/null\necho 'VERDICT: CAN_WAIT'\necho 'REASON: x'\n",
            marker.display()
        ),
    )
    .unwrap();
    let store = Arc::new(SettingsStore::in_memory(Settings::default()));
    store
        .update(|s| {
            s.sre_triage.preset = Some(TriagePreset::Custom);
            s.sre_triage.custom_command =
                vec!["/bin/sh".to_owned(), script.to_string_lossy().into_owned()];
        })
        .unwrap();
    let api = release().with_settings(store);
    let i = issue();
    let id = i.id.clone();
    api.with_sre_issues(|b| *b = IssueBook::from_parts(vec![i], vec![]));

    let before = api.sre_issue(&id);
    assert_eq!(api.sre_send(&id), Err(BookError::InProgress));
    assert_eq!(api.sre_issue(&id), before, "the issue is not marked sent");
    assert!(matches!(
        wait_ticket(api.sre_triage_now(&id)),
        Err(TriageError::InProgress)
    ));
    assert!(matches!(
        wait_ticket(api.sre_explain(&id, "why?")),
        Err(TriageError::InProgress)
    ));
    assert!(matches!(
        wait_ticket(api.sre_triage_due()),
        Err(TriageError::InProgress)
    ));
    assert!(matches!(
        wait_ticket(api.sre_test_triage_command()),
        Err(TriageError::InProgress)
    ));
    assert!(!marker.exists(), "the triage command never ran");
}

#[test]
fn a_detection_pass_is_not_recorded() {
    let api = release();
    let run = Run {
        context: ContextId("staging-eu".to_owned()),
        now: api.now(),
        findings: vec![],
        links: Links::default(),
        not_run: BTreeSet::new(),
        changes: WhatChanged::NothingInWindow,
    };
    let report = api.sre_record_pass(
        &run,
        &Detection {
            findings: vec![],
            coverage: vec![],
        },
    );
    assert_eq!(report, crate::sre::RunReport::default());
    assert_eq!(api.sre_status().last_pass, None);
    assert_eq!(api.sre_status().coverage, None);
}

#[test]
fn a_saved_running_agent_stays_off_and_its_file_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    // Saved by a build with the agent on: running, watching, triaging automatically.
    let on = release()
        .with_sre_in_progress(false)
        .with_sre_dir(dir.path());
    on.sre_set_on(true);
    on.sre_set_watched(&ContextId("staging-eu".to_owned()), true);
    on.sre_set_triage_auto(true);
    drop(on);
    let saved = std::fs::read(dir.path().join("sre-agent.json")).unwrap();

    let api = release().with_sre_dir(dir.path());
    let status = api.sre_status();
    assert_eq!(status.run, SreRun::Off);
    assert!(!status.triage_automatic);
    assert!(matches!(
        wait_ticket(api.sre_triage_due()),
        Err(TriageError::InProgress)
    ));
    // Nothing the user can reach changes the saved state while the agent is in progress.
    let staging = ContextId("staging-eu".to_owned());
    api.sre_set_on(false);
    api.sre_set_triage_auto(false);
    api.sre_set_watched(&staging, false);
    api.sre_set_watched(&ContextId("kind-dev".to_owned()), true);
    api.sre_pause();
    api.sre_resume();
    drop(api);
    assert_eq!(
        std::fs::read(dir.path().join("sre-agent.json")).unwrap(),
        saved,
        "what the user chose is kept for when the agent is back"
    );
}
