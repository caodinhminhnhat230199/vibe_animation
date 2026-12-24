//! The year recap story runs on the user's own numbers: `fixtures/year-recap.vbie.json`
//! (built by `scripts/build-year-recap.mjs`) driven the way an app drives it.

#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use vbie_runtime::{File, Instance};

fn open(artboard: &str, machine: Option<&str>) -> Instance {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/year-recap.vbie.json"
    );
    let file = File::from_bytes(&std::fs::read(path).unwrap()).unwrap();
    Instance::new(Arc::new(file), Some(artboard), machine).unwrap()
}

fn personalize(i: &mut Instance) {
    assert!(i.vm_set_string("name", "Lan"));
    assert!(i.vm_set_number("transactions", 23_507.0));
    assert!(i.vm_set_number("cups", 48.0));
    assert!(i.vm_set_string("topCategory", "di chuyển"));
}

/// Fires `trigger`, plays the step it starts to its end and returns the events it sent.
fn tap(i: &mut Instance, trigger: &str) -> Vec<(String, String)> {
    assert!(i.fire_trigger(trigger), "{trigger}");
    for _ in 0..180 {
        i.advance(1.0 / 60.0);
    }
    let events = i.drain_events().into_iter();
    events
        .map(|e| (e.name.to_string(), e.payload.to_string()))
        .collect()
}

fn event(name: &str, payload: &str) -> Vec<(String, String)> {
    vec![(name.into(), payload.into())]
}

#[test]
fn the_story_counts_to_the_users_numbers_and_judges_the_guess_by_them() {
    let mut i = open("YearRecap", Some("Story"));
    personalize(&mut i);
    i.advance(2.0);
    assert_eq!(i.get_text("name"), Some("Lan"));
    assert_eq!(i.get_text("transactions"), Some("0"), "not printed yet");
    assert!(i.fire_trigger("next"));
    i.advance(0.0);
    i.advance(1.4);
    let mid = i.get_text("transactions").unwrap().replace('.', "");
    assert!((1..23_507).contains(&mid.parse::<u32>().unwrap()), "{mid}");
    i.advance(3.0);
    assert_eq!(i.get_text("transactions"), Some("23.507"));
    i.drain_events();
    tap(&mut i, "next");
    assert_eq!(tap(&mut i, "next"), event("page", "2"));

    let mut wrong = open("YearRecap", Some("Story"));
    personalize(&mut wrong);
    wrong.advance(2.0);
    for _ in 0..3 {
        tap(&mut wrong, "next");
    }
    assert_eq!(
        tap(&mut wrong, "guessCoffee"),
        event("guess", "coffee:wrong")
    );
    assert_eq!(tap(&mut i, "guessRide"), event("guess", "ride:right"));

    tap(&mut i, "next");
    assert_eq!(i.get_text("cups"), Some("48"));
    for _ in 0..3 {
        tap(&mut i, "drink");
    }
    assert_eq!(tap(&mut i, "next"), event("page", "3"));
    tap(&mut i, "card2");
    tap(&mut i, "owl");
    assert_eq!(tap(&mut i, "next"), event("share", "night-owl"));
    // Replaying starts the count again and keeps the user's data.
    assert_eq!(tap(&mut i, "next"), event("page", "1"));
    assert_eq!(i.get_text("transactions"), Some("0"));
    assert_eq!(i.get_text("name"), Some("Lan"));
}

#[test]
fn the_share_card_reads_the_same_view_model() {
    let mut i = open("ShareCard", None);
    personalize(&mut i);
    assert_eq!(i.get_text("name"), Some("Lan"));
    assert_eq!(i.get_text("transactions"), Some("23.507"));
    assert_eq!(i.get_text("cups"), Some("48"));
}
