//! A sign another program types as a character (`VK_PACKET` on Windows: a macro such as AutoHotkey's `{Text},` that gives
//! one key the same sign in every layout) right after a word typed on this keyboard ends that word as the sign's own key
//! does: the word is corrected, and the sign stays the character it was. Any other key another program injects still
//! leaves the word as typed.
#![cfg(any(not(debug_assertions), coverage))]

use ks_backend::KeyEvent;
use ks_backend::constants::UNICODE_PACKET_KEY_NAME;
use ks_replay::harness::{Bundle, KEYS, Session};
use serde_json::json;

/// A press of the key that types `character` in layout `group`, whatever layout the window is in now.
fn press_key_of(session: &mut Session, character: char, group: usize) {
    let now = session.backend.group();
    let key = KEYS.iter().find(|key| key.characters.get(group) == Some(&character)).expect("a key of the layout");
    let typed = usize::try_from(now).ok().and_then(|place| key.characters.get(place)).copied().unwrap_or(character);
    session.tap(KeyEvent {
        pressed: true,
        keycode: key.keycode,
        key_name: typed.to_string(),
        character: typed.to_string(),
        characters: key.strings(),
        group: now,
        ..KeyEvent::default()
    });
}

fn type_keys_of(session: &mut Session, text: &str, group: usize) {
    for character in text.chars() {
        press_key_of(session, character, group);
    }
}

/// `character` typed by another program as a character: the same in both layouts, its code for a key code.
fn type_packet(session: &mut Session, character: char) {
    let group = session.backend.group();
    session.tap(KeyEvent {
        pressed: true,
        keycode: u32::from(character),
        key_name: UNICODE_PACKET_KEY_NAME.to_owned(),
        character: character.to_string(),
        characters: vec![character.to_string(), character.to_string()],
        group,
        foreign: true,
        ..KeyEvent::default()
    });
}

fn shown(session: &Session) -> String {
    session.backend.text().iter().collect()
}

/// A session in layout `group` where a word is decided at its boundary only, as a word typed too fast for an early switch.
fn session(bundle: &mut Bundle, group: i32) -> Session {
    let session = bundle.session("firefox", group, Vec::new());
    session.core.settings.set("detection.early_switch", json!(false), false).expect("in memory");
    session
}

#[test]
fn a_sign_typed_as_a_character_ends_the_word_before_it() {
    let mut bundle = Bundle::load(None);
    for (group, typed, sign, corrected) in [
        (0, "htuekzhyj", ',', "регулярно"),
        (0, "ghbdtn", '.', "привет"),
        (0, "rfr", '?', "как"),
        (1, "ерфтлы", ',', "thanks"),
    ] {
        let mut session = session(&mut bundle, group);
        type_keys_of(&mut session, typed, usize::try_from(group).expect("a layout"));
        type_packet(&mut session, sign);
        session.idle(1.0);
        assert_eq!(shown(&session), format!("{corrected}{sign}"), "{typed}{sign}: the word converted and the sign kept");
        // Typing goes on after the sign, in the layout of the word.
        let next = if group == 0 { "да" } else { "ok" };
        let next_group = usize::from(group == 0);
        type_keys_of(&mut session, &format!(" {next} "), next_group);
        session.idle(1.0);
        assert_eq!(shown(&session), format!("{corrected}{sign} {next} "), "{typed}{sign}: typing goes on after the sign");
        bundle.give_back(session);
    }
    bundle.clean();
}

#[test]
fn other_input_of_another_program_still_leaves_the_word_as_typed() {
    let mut bundle = Bundle::load(None);
    // A letter typed as a character (remote typing): the word is no longer this keyboard's.
    let mut letter = session(&mut bundle, 0);
    type_keys_of(&mut letter, "ghbdtn", 0);
    type_packet(&mut letter, 'x');
    type_keys_of(&mut letter, " ", 0);
    letter.idle(1.0);
    assert_eq!(shown(&letter), "ghbdtnx ");
    bundle.give_back(letter);
    // A space typed as a character is no sign that ends a word here.
    let mut space = session(&mut bundle, 0);
    type_keys_of(&mut space, "ghbdtn", 0);
    type_packet(&mut space, ' ');
    space.idle(1.0);
    assert_eq!(shown(&space), "ghbdtn ");
    bundle.give_back(space);
    // A word that ends in a sign key the hook saw before the macro took it (`/` of the English layout, the macro's full
    // stop): the window may never have had that key, and the word is left as typed.
    let mut slash = session(&mut bundle, 0);
    type_keys_of(&mut slash, "ghbdtn/", 0);
    type_packet(&mut slash, '.');
    slash.idle(1.0);
    assert_eq!(shown(&slash), "ghbdtn/.");
    bundle.give_back(slash);
    // A sign typed as a character with no word before it changes nothing, and the word after it is a word as before.
    let mut alone = session(&mut bundle, 0);
    type_packet(&mut alone, ',');
    type_keys_of(&mut alone, "ghbdtn ", 0);
    alone.idle(1.0);
    assert_eq!(shown(&alone), ",привет ");
    bundle.give_back(alone);
    bundle.clean();
}
