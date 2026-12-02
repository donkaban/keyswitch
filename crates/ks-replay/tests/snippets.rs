//! Text expander integration tests through the engine and deferred loader.

use std::sync::Arc;

use ks_backend::KeyEvent;
use ks_config::constants::{DETECTION_CONTEXT_READ_FIELD, DETECTION_CORRECT_ON_SPACE, ENABLED, GENERAL_SNIPPETS};
use ks_config::logsetup::{LocalTime, set_local_clock};
use ks_config::snippets::SnippetStore;
use ks_engine::engine::KeySwitchEngine;
use ks_engine::engine_loader::{Build, DeferredEngine, Post};
use ks_replay::harness::{Bundle, KEYS, Session};

fn fixed_clock() -> LocalTime {
    LocalTime { year: 2026, month: 12, day: 2, hour: 14, minute: 35, second: 9, millisecond: 0 }
}

fn char_event(character: char, group: i32) -> KeyEvent {
    let slot = usize::try_from(group).expect("non-negative group");
    let key = KEYS
        .iter()
        .find(|k| k.characters[slot] == character)
        .unwrap_or_else(|| KEYS.iter().find(|k| k.characters.contains(&character)).expect("known test key"));
    KeyEvent {
        pressed: true,
        keycode: key.keycode,
        key_name: key.characters[0].to_string(),
        character: character.to_string(),
        characters: key.characters.iter().map(char::to_string).collect(),
        group,
        state: if key.shift { ks_backend::constants::SHIFT_MASK } else { 0 },
        window: 1,
        ..KeyEvent::default()
    }
}

fn type_raw(session: &mut Session, text: &str, group: i32) {
    for ch in text.chars() {
        session.tap(char_event(ch, group));
    }
}

fn space_event(group: i32) -> KeyEvent {
    KeyEvent {
        pressed: true,
        keycode: 65,
        key_name: "space".to_owned(),
        character: " ".to_owned(),
        characters: vec![" ".to_owned(), " ".to_owned()],
        group,
        window: 1,
        ..KeyEvent::default()
    }
}

fn deferred_enter(group: i32) -> KeyEvent {
    KeyEvent {
        pressed: true,
        keycode: 36,
        key_name: "Return".to_owned(),
        character: "\n".to_owned(),
        characters: vec!["\n".to_owned(), "\n".to_owned()],
        group,
        deferred: true,
        window: 1,
        ..KeyEvent::default()
    }
}

fn editor_text(session: &Session) -> String {
    session.backend.text().into_iter().collect()
}

#[test]
fn snippets_expand_multiline_dates_clipboard_prefixes_and_respect_guards() {
    set_local_clock(fixed_clock);
    let mut bundle = Bundle::load(None);
    let snippets = Arc::new(SnippetStore::in_memory());
    snippets.upsert(";sig", "С уважением,\nКоманда ({date:YYYY-MM-DD})", true).unwrap();
    snippets.upsert("!clip", "Буфер: {clipboard} [{time}]", true).unwrap();
    snippets.upsert("..dt", "{datetime}", true).unwrap();
    snippets.upsert("!!ok", "Готово", true).unwrap();
    snippets.upsert("greet", "Добрый день!", true).unwrap();

    let mut session = bundle.session("editor", 0, Vec::new());
    session.core.snippets = snippets.clone();
    session.backend.set_clipboard(Some("строка 1\r\nстрока 2"));

    // Multi-line + formatted date with `;` prefix trigger.
    type_raw(&mut session, ";sig", 0);
    session.tap(space_event(0));
    assert_eq!(editor_text(&session), "С уважением,\nКоманда (2026-12-02) ");
    assert!(session.core.shared.snapshot().last_action.contains(";sig"));

    // Punctuation prefix `!` (non-layout-dependent) + clipboard + time.
    type_raw(&mut session, "!clip", 0);
    session.tap(space_event(0));
    assert!(editor_text(&session).ends_with("Буфер: строка 1\nстрока 2 [14:35] "));

    // Double-dot prefix `..dt` (ambiguous dot key continued by snippet prefix) + deferred Enter.
    let ret_down = deferred_enter(0);
    let ret_up = KeyEvent { pressed: false, ..ret_down.clone() };
    session.backend.watch_enter(ret_down.clone());
    type_raw(&mut session, "..dt", 0);
    session.handle(ret_down);
    session.handle(ret_up);
    let submitted = session.backend.stop_watching_enter().expect("Enter delivered once after expansion");
    assert!(submitted.ends_with("02.12.2026 14:35"));
    assert!(editor_text(&session).is_empty());

    // Trigger after opening parenthesis and multi-punctuation trigger `!!ok`.
    type_raw(&mut session, "(greet", 0);
    session.tap(space_event(0));
    assert_eq!(editor_text(&session), "(Добрый день! ");

    type_raw(&mut session, "!!ok", 0);
    session.tap(space_event(0));
    assert!(editor_text(&session).ends_with("Готово "));

    // Plain unmatched word ending in ambiguous punctuation keeps normal boundary handling,
    // and regular layout conversion continues working alongside snippets.
    type_raw(&mut session, "hello.", 0);
    assert!(editor_text(&session).ends_with("hello."));
    session.tap(space_event(0));
    type_raw(&mut session, "ghbdtn", 0);
    session.tap(space_event(0));
    assert!(editor_text(&session).ends_with("привет "));
    session.select_layout(0);

    // Boundary key with empty character skips snippet prefix lookup cleanly.
    session.tap(KeyEvent { pressed: true, keycode: 65, key_name: "space".to_owned(), group: 0, window: 1, ..KeyEvent::default() });

    // Disabled snippets, disabled engine, disabled space trigger, and unknown caret leave trigger untouched.
    session.core.settings.write(GENERAL_SNIPPETS, false, false).unwrap();
    type_raw(&mut session, "!clip", 0);
    session.tap(space_event(0));
    assert!(editor_text(&session).ends_with("!clip "));
    session.core.settings.write(GENERAL_SNIPPETS, true, false).unwrap();

    session.core.settings.write(ENABLED, false, false).unwrap();
    type_raw(&mut session, "greet", 0);
    session.tap(space_event(0));
    assert!(editor_text(&session).ends_with("greet "));
    session.core.settings.write(ENABLED, true, false).unwrap();

    session.core.settings.write(DETECTION_CORRECT_ON_SPACE, false, false).unwrap();
    type_raw(&mut session, "greet", 0);
    session.tap(space_event(0));
    assert!(editor_text(&session).ends_with("greet "));
    session.core.settings.write(DETECTION_CORRECT_ON_SPACE, true, false).unwrap();

    // Without field reading, snippets still expand normally unless caret moved.
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, false, false).unwrap();
    type_raw(&mut session, "greet", 0);
    session.tap(space_event(0));
    assert!(editor_text(&session).ends_with("Добрый день! "));
    session.tap_named("Left");
    type_raw(&mut session, "greet", 0);
    session.tap(space_event(0));
    session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).unwrap();
    bundle.give_back(session);

    // Password/sensitive field blocks expansion even when sensitivity flips right before boundary.
    let mut sensitive_session = bundle.session("editor", 0, Vec::new());
    sensitive_session.core.snippets = snippets.clone();
    sensitive_session.core.settings.write(DETECTION_CONTEXT_READ_FIELD, true, false).unwrap();
    type_raw(&mut sensitive_session, ";sig", 0);
    sensitive_session.backend.set_sensitive(true);
    sensitive_session.tap(space_event(0));
    assert_eq!(editor_text(&sensitive_session), ";sig ");
    bundle.give_back(sensitive_session);

    // Excluded application blocks expansion.
    let mut excluded_session = bundle.session("keepassxc", 0, Vec::new());
    excluded_session.core.snippets = snippets.clone();
    type_raw(&mut excluded_session, ";sig", 0);
    excluded_session.tap(space_event(0));
    assert_eq!(editor_text(&excluded_session), ";sig ");
    bundle.give_back(excluded_session);

    // KeySwitchEngine::with_snippets & DeferredEngine::with_snippets wire the shared store.
    let wired = bundle.session("editor", 0, Vec::new());
    let learning = wired.core.learning.clone();
    let engine = KeySwitchEngine::of(wired.core).with_snippets(snippets.clone());
    assert_eq!(engine.snippets.count(), snippets.count());
    let build: Build = Box::new(move || Ok(engine));
    let post: Post = Arc::new(|work| work());
    let deferred = DeferredEngine::with_snippets(build, learning, snippets.clone(), true, post, false);
    assert_eq!(deferred.snippets.count(), 5);
    deferred.stop();
    bundle.clean();
}
