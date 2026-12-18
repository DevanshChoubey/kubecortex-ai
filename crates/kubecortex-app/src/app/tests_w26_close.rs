//! Every way an MCP proposal's confirmation closes without an answer puts it back to waiting, as
//! the client reads it with `proposal_status`.
//! provenance: derived from the approved mock's "Later" (the proposal stays waiting) and rule A10;
//! the scale to the count it already has is the case seen live on 0.2.0, 2026-12-17.

use super::tests::wait_until;
use super::tests_w26::{Client, Dir, H, build, click, first_state, running, shown};
use super::*;
use kubecortex_core::McpProposalState;

const ORIGIN: &str = "Proposed by editor through MCP";

fn with_scale_proposal(dir: &Dir) -> (H, Client) {
    let mut h = build(dir, false);
    let now = running(&mut h).clock.now();
    running(&mut h).start_mcp(now);
    let api = &running(&mut h).api;
    let (_id, token) = api.mcp_add_client("editor").unwrap();
    api.mcp_set_exposed(&ContextId("staging-eu".to_owned()), true);
    let mut client = Client::connect(&api.mcp_socket(), token.expose());
    client.send(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"propose_scale","arguments":{"context":"staging-eu","namespace":"payments","name":"payments-gateway","replicas":2,"why":"check"}}}"#);
    let made = client.recv();
    assert!(made.contains("pending"), "{made}");
    wait_until(&mut h, "the strip", |h| shown(h, "1 proposal waiting"));
    (h, client)
}

fn open(h: &mut H) {
    click(h, "1 proposal waiting");
    wait_until(h, "the dialog", |h| shown(h, ORIGIN));
    assert_eq!(first_state(h), Some(McpProposalState::InReview));
}

/// The dialog is gone, and both the app and the client see the proposal waiting, then and later.
fn waits_again(h: &mut H, client: &mut Client) {
    h.run_steps(20);
    assert!(!shown(h, ORIGIN), "the dialog closed");
    assert_eq!(first_state(h), Some(McpProposalState::Pending));
    client.send(r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"proposal_status","arguments":{"proposal":1}}}"#);
    let status = client.recv();
    assert!(status.contains("pending"), "{status}");
    assert!(!status.contains("in_review"), "{status}");
}

#[test]
fn later_on_a_scale_proposal_puts_it_back_to_waiting() {
    let dir = Dir::new("cl1");
    let (mut h, mut client) = with_scale_proposal(&dir);
    open(&mut h);
    click(&mut h, "Later");
    waits_again(&mut h, &mut client);
}

#[test]
fn esc_on_a_scale_proposal_puts_it_back_to_waiting() {
    let dir = Dir::new("cl2");
    let (mut h, mut client) = with_scale_proposal(&dir);
    open(&mut h);
    h.key_press(egui::Key::Escape);
    waits_again(&mut h, &mut client);
}

#[test]
fn a_click_outside_a_scale_proposal_puts_it_back_to_waiting() {
    let dir = Dir::new("cl3");
    let (mut h, mut client) = with_scale_proposal(&dir);
    open(&mut h);
    let at = egui::pos2(60.0, 700.0);
    h.event(egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    }
    waits_again(&mut h, &mut client);
}

#[test]
fn a_proposal_opened_from_settings_and_closed_goes_back_to_waiting() {
    let dir = Dir::new("cl4");
    let (mut h, mut client) = with_scale_proposal(&dir);
    running(&mut h).open_mcp_settings();
    click(&mut h, "Review and confirm");
    wait_until(&mut h, "the dialog", |h| shown(h, ORIGIN));
    click(&mut h, "Later");
    waits_again(&mut h, &mut client);
}
