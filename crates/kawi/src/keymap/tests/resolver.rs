use std::time::{Duration, Instant};

use crossterm::event::KeyCode;
use kawi_editor::Mode;

use super::super::*;
use super::{binding, parse_with_leaders, plain, registry, sequence};
use crate::command::CommandRegistry;

fn bind(
    resolver: &mut KeymapResolver,
    commands: &CommandRegistry,
    name: &str,
    keys: &str,
    owner: BindingOwner,
) {
    resolver.bind(
        commands,
        owner,
        binding(
            commands,
            name,
            KeyContext::Normal,
            keys,
            BindingSource::User,
        ),
    );
}

fn bind_leader(
    resolver: &mut KeymapResolver,
    commands: &CommandRegistry,
    leaders: &[KeyChord],
    tail: &str,
) {
    let keys = parse_with_leaders(tail, leaders);
    let command = commands.find("file.save").expect("command");
    resolver.bind(
        commands,
        BindingOwner::User,
        Binding::new(command, KeyContext::Normal, keys, BindingSource::User),
    );
}

#[test]
fn resolver_prefers_complete_matches() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    bind(
        &mut resolver,
        &commands,
        "file.save",
        "gx",
        BindingOwner::User,
    );
    assert_eq!(
        resolver.feed(
            plain(KeyCode::Char('g')),
            KeyContext::Normal,
            Instant::now()
        ),
        ResolveOutcome::Pending
    );
    let outcome = resolver.feed(
        plain(KeyCode::Char('x')),
        KeyContext::Normal,
        Instant::now(),
    );
    match outcome {
        ResolveOutcome::Command { command, .. } => assert_eq!(command.keys.to_string(), "gx"),
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[test]
fn resolver_replays_mismatched_prefixes() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    bind(
        &mut resolver,
        &commands,
        "file.save",
        "gx",
        BindingOwner::User,
    );
    resolver.feed(
        plain(KeyCode::Char('g')),
        KeyContext::Normal,
        Instant::now(),
    );
    let outcome = resolver.feed(
        plain(KeyCode::Char('z')),
        KeyContext::Normal,
        Instant::now(),
    );
    match outcome {
        ResolveOutcome::Fallback(keys) => {
            assert_eq!(keys, vec![plain(KeyCode::Char('g'))]);
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
    assert!(resolver.pending_chords().is_empty());
}

#[test]
fn resolver_passes_quotes_and_digits_through_in_insert_mode() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    let now = Instant::now();
    for character in ['"', '1', '"', ')'] {
        assert_eq!(
            resolver.feed(plain(KeyCode::Char(character)), KeyContext::Insert, now),
            ResolveOutcome::Passthrough
        );
    }
    assert!(!resolver.has_modifiers());
}

#[test]
fn resolver_passes_through_unbound_keys() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    assert_eq!(
        resolver.feed(
            plain(KeyCode::Char('x')),
            KeyContext::Normal,
            Instant::now()
        ),
        ResolveOutcome::Passthrough
    );
}

#[test]
fn resolver_times_out_exact_nodes_with_longer_extensions() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    bind(
        &mut resolver,
        &commands,
        "file.save",
        "g",
        BindingOwner::User,
    );
    bind(
        &mut resolver,
        &commands,
        "file.quit",
        "gg",
        BindingOwner::User,
    );
    let now = Instant::now();
    assert_eq!(
        resolver.feed(plain(KeyCode::Char('g')), KeyContext::Normal, now),
        ResolveOutcome::Pending
    );
    let outcome = resolver
        .take_timeout(now + Duration::from_secs(2))
        .expect("timeout");
    match outcome {
        ResolveOutcome::Command { command, .. } => assert_eq!(command.keys.to_string(), "g"),
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[test]
fn resolver_replays_prefix_only_timeouts() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    bind(
        &mut resolver,
        &commands,
        "file.save",
        "gg",
        BindingOwner::User,
    );
    let now = Instant::now();
    resolver.feed(plain(KeyCode::Char('g')), KeyContext::Normal, now);
    let outcome = resolver
        .take_timeout(now + Duration::from_secs(2))
        .expect("timeout");
    match outcome {
        ResolveOutcome::Fallback(keys) => assert_eq!(keys, vec![plain(KeyCode::Char('g'))]),
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[test]
fn resolver_respects_layer_priority() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    let plugin = BindingOwner::Plugin("demo".to_string());
    bind(&mut resolver, &commands, "file.quit", "gx", plugin);
    bind(
        &mut resolver,
        &commands,
        "file.save",
        "gx",
        BindingOwner::User,
    );
    let outcome = resolver.feed(
        plain(KeyCode::Char('g')),
        KeyContext::Normal,
        Instant::now(),
    );
    assert_eq!(outcome, ResolveOutcome::Pending);
    let outcome = resolver.feed(
        plain(KeyCode::Char('x')),
        KeyContext::Normal,
        Instant::now(),
    );
    match outcome {
        ResolveOutcome::Command { command, .. } => {
            assert_eq!(command.command, commands.find("file.save").unwrap())
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[test]
fn resolver_replaces_owner_bindings() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    bind(
        &mut resolver,
        &commands,
        "file.save",
        "gx",
        BindingOwner::User,
    );
    resolver.replace_bindings(&commands, BindingOwner::User, Vec::new());
    assert!(resolver.bindings().is_empty());
}

#[test]
fn resolver_unbinds_only_the_requested_owner() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    let keys = super::sequence("gx");
    let plugin = BindingOwner::Plugin("demo".to_string());
    bind(&mut resolver, &commands, "file.quit", "gx", plugin.clone());
    bind(
        &mut resolver,
        &commands,
        "file.save",
        "gx",
        BindingOwner::User,
    );
    resolver.unbind(&commands, &plugin, KeyContext::Normal, &keys);
    let remaining = resolver.bindings();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].command, commands.find("file.save").unwrap());
    assert_eq!(
        resolver.owner_at(KeyContext::Normal, keys.chords()),
        Some(&BindingOwner::User)
    );
}

#[test]
fn resolver_keeps_prefix_relationships_alongside_exact_keys() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    bind(
        &mut resolver,
        &commands,
        "file.save",
        "g",
        BindingOwner::User,
    );
    bind(
        &mut resolver,
        &commands,
        "file.quit",
        "gx",
        BindingOwner::User,
    );
    assert!(resolver
        .binding_at(KeyContext::Normal, sequence("g").chords())
        .is_some());
    assert!(resolver
        .binding_at(KeyContext::Normal, sequence("gx").chords())
        .is_some());
}

#[test]
fn resolver_buffers_counts_until_command_completion() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    bind(
        &mut resolver,
        &commands,
        "file.save",
        "gx",
        BindingOwner::User,
    );
    let now = Instant::now();
    assert_eq!(
        resolver.feed(plain(KeyCode::Char('2')), KeyContext::Normal, now),
        ResolveOutcome::Pending
    );
    assert_eq!(resolver.timeout_in(now), None);
    resolver.feed(plain(KeyCode::Char('g')), KeyContext::Normal, now);
    let outcome = resolver.feed(plain(KeyCode::Char('x')), KeyContext::Normal, now);
    match outcome {
        ResolveOutcome::Command { modifiers, .. } => {
            assert_eq!(modifiers.count_digits(), "2");
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
    assert!(resolver.modifiers().is_empty());
}

#[test]
fn resolver_consumes_invalid_register_names_and_clears_modifiers() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    let now = Instant::now();
    resolver.feed(plain(KeyCode::Char('"')), KeyContext::Normal, now);
    assert_eq!(
        resolver.feed(plain(KeyCode::Char('%')), KeyContext::Normal, now),
        ResolveOutcome::Consumed
    );
    assert!(!resolver.has_modifiers());
    assert_eq!(
        resolver.feed(plain(KeyCode::Char('x')), KeyContext::Normal, now),
        ResolveOutcome::Passthrough
    );
}

#[test]
fn resolver_returns_modifiers_for_app_retry_on_fallback() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    bind(
        &mut resolver,
        &commands,
        "file.save",
        "gx",
        BindingOwner::User,
    );
    let now = Instant::now();
    resolver.feed(plain(KeyCode::Char('2')), KeyContext::Normal, now);
    resolver.feed(plain(KeyCode::Char('g')), KeyContext::Normal, now);
    let outcome = resolver.feed(plain(KeyCode::Char('z')), KeyContext::Normal, now);
    assert_eq!(
        outcome,
        ResolveOutcome::Fallback(vec![plain(KeyCode::Char('2')), plain(KeyCode::Char('g')),])
    );
    assert!(!resolver.has_modifiers());
}

#[test]
fn resolver_holds_leader_prefixes_without_timeout() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    let leader = plain(KeyCode::Char(' '));
    let leaders = vec![leader];
    resolver.set_leaders(&commands, leaders.clone());
    bind_leader(&mut resolver, &commands, &leaders, "ff");
    let now = Instant::now();
    resolver.feed(leader, KeyContext::Normal, now);
    assert_eq!(resolver.timeout_in(now + Duration::from_secs(2)), None);
    assert_eq!(
        resolver.feed(plain(KeyCode::Char('z')), KeyContext::Normal, now),
        ResolveOutcome::Consumed
    );
    assert!(resolver.pending_chords().is_empty());
}

#[test]
fn resolver_cancels_pending_sequences_and_modifiers_on_escape() {
    let commands = registry();
    let mut resolver = KeymapResolver::new(&commands);
    bind(
        &mut resolver,
        &commands,
        "file.save",
        "gx",
        BindingOwner::User,
    );
    let now = Instant::now();
    resolver.feed(plain(KeyCode::Char('g')), KeyContext::Normal, now);
    let outcome = resolver.feed(plain(KeyCode::Esc), KeyContext::Normal, now);
    assert_eq!(outcome, ResolveOutcome::Consumed);
    assert_eq!(resolver.pending_text(), None);
    resolver.feed(plain(KeyCode::Char('2')), KeyContext::Normal, now);
    let outcome = resolver.feed(plain(KeyCode::Esc), KeyContext::Normal, now);
    assert_eq!(outcome, ResolveOutcome::Consumed);
    assert!(!resolver.has_modifiers());
}

#[test]
fn context_parses_modes() {
    assert_eq!(
        KeyContext::from_mode(Mode::Normal),
        Some(KeyContext::Normal)
    );
    assert_eq!(
        KeyContext::from_mode(Mode::Insert),
        Some(KeyContext::Insert)
    );
    assert_eq!(
        KeyContext::from_mode(Mode::Replace),
        Some(KeyContext::Insert)
    );
    assert_eq!(
        KeyContext::from_mode(Mode::Visual),
        Some(KeyContext::Visual)
    );
    assert_eq!(KeyContext::from_mode(Mode::Command), None);
    assert_eq!(KeyContext::parse("visual"), Some(KeyContext::Visual));
}

#[test]
fn names_resolve_flavors() {
    assert_eq!(super::flavor_from_name("vim"), Some(super::Flavor::Vim));
}

#[test]
fn unknown_name_resolves_none() {
    assert_eq!(super::flavor_from_name("personal"), None);
    assert_eq!(super::flavor_from_name(""), None);
}

#[test]
fn interrupt_becomes_plain_esc() {
    let interrupt = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert_eq!(
        super::normalize_interrupt(interrupt),
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)
    );
}

#[test]
fn other_keys_pass_through() {
    let key = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert_eq!(super::normalize_interrupt(key), key);
}
