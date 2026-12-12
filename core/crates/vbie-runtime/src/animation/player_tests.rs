use super::*;

#[test]
fn oneshot_clamps() {
    let mut p = AnimationPlayer::new(1.0, LoopMode::OneShot);
    assert!(p.advance(5.0));
    assert_eq!(p.time(), 1.0);
    assert!(!p.advance(1.0));
}

#[test]
fn loop_wraps_large_dt() {
    let mut p = AnimationPlayer::new(1.0, LoopMode::Loop);
    assert!(p.advance(5.25));
    assert!((p.time() - 0.25).abs() < 1e-5);
}

#[test]
fn pingpong_reflects() {
    let mut p = AnimationPlayer::new(1.0, LoopMode::PingPong);
    p.advance(1.25);
    assert!((p.time() - 0.75).abs() < 1e-5);
    p.advance(1.0);
    assert!((p.time() - 0.25).abs() < 1e-5);
    p.advance(0.5);
    assert!((p.time() - 0.75).abs() < 1e-5);
}

#[test]
fn bad_dt_ignored() {
    for mode in [LoopMode::OneShot, LoopMode::Loop, LoopMode::PingPong] {
        let mut p = AnimationPlayer::new(1.0, mode);
        p.advance(0.5);
        for dt in [-1.0, f32::NAN, f32::INFINITY, 0.0] {
            assert!(!p.advance(dt));
            assert_eq!(p.time(), 0.5);
        }
    }
}

#[test]
fn zero_duration() {
    for mode in [LoopMode::OneShot, LoopMode::Loop, LoopMode::PingPong] {
        let mut p = AnimationPlayer::new(0.0, mode);
        assert!(!p.advance(1.0));
        assert_eq!(p.time(), 0.0);
    }
}

const KEYS: [f32; 2] = [0.25, 0.75];

/// Advances by `dt` and returns the crossed key indices.
fn cross(p: &mut AnimationPlayer, dt: f32, fresh: bool, keys: &[f32]) -> Vec<usize> {
    let mut out = Vec::new();
    p.advance_crossing(dt, fresh, keys, &mut out);
    out
}

#[test]
fn crossing_forward_and_loop_wrap() {
    let mut p = AnimationPlayer::new(1.0, LoopMode::Loop);
    assert_eq!(cross(&mut p, 0.5, false, &KEYS), [0]);
    assert_eq!(cross(&mut p, 0.5, false, &KEYS), [1]);
    assert_eq!(cross(&mut p, 0.5, false, &KEYS), [0]);
    assert_eq!(cross(&mut p, 1.5, false, &KEYS), [1, 0]);
}

#[test]
fn crossing_ping_pong_backward() {
    let mut p = AnimationPlayer::new(1.0, LoopMode::PingPong);
    assert_eq!(cross(&mut p, 0.5, false, &KEYS), [0]);
    assert_eq!(cross(&mut p, 1.0, false, &KEYS), [1]);
    assert_eq!(cross(&mut p, 0.5, false, &KEYS), [0]);
}

#[test]
fn crossing_one_shot_end() {
    let mut p = AnimationPlayer::new(1.0, LoopMode::OneShot);
    assert_eq!(cross(&mut p, 2.0, false, &[1.0]), [0]);
    assert_eq!(cross(&mut p, 1.0, false, &[1.0]), [] as [usize; 0]);
}

#[test]
fn fresh_start_includes_zero() {
    for mode in [LoopMode::OneShot, LoopMode::Loop, LoopMode::PingPong] {
        let mut p = AnimationPlayer::new(1.0, mode);
        assert_eq!(cross(&mut p, 0.1, true, &[0.0]), [0]);
        assert_eq!(cross(&mut p, 0.1, false, &[0.0]), [] as [usize; 0]);
    }
}

#[test]
fn huge_dt_fires_each_key_once() {
    for mode in [LoopMode::Loop, LoopMode::PingPong] {
        let mut p = AnimationPlayer::new(1.0, mode);
        p.advance(0.5);
        assert_eq!(cross(&mut p, 1e9, false, &KEYS), [1, 0], "{mode:?}");
        assert!(p.time().is_finite() && (0.0..=1.0).contains(&p.time()));
        let mut out = Vec::new();
        assert!(!p.advance_crossing(f32::NAN, false, &KEYS, &mut out));
        assert!(!p.advance_crossing(-1.0, true, &KEYS, &mut out));
        assert!(out.is_empty());
    }
}

#[test]
fn a_loop_wrap_passes_the_end_then_zero() {
    let mut p = AnimationPlayer::new(1.0, LoopMode::Loop);
    p.advance(0.5);
    assert_eq!(cross(&mut p, 0.5, false, &[0.0, 1.0]), [1, 0]);
    // Arriving at 0 fired the key at 0; leaving it does not.
    assert_eq!(cross(&mut p, 0.5, false, &[0.0, 1.0]), [] as [usize; 0]);
    // A fresh start fires 0 first and never twice in one advance.
    let mut p = AnimationPlayer::new(1.0, LoopMode::Loop);
    assert_eq!(cross(&mut p, 5.0, true, &[0.0, 0.5, 1.0]), [0, 1, 2]);
}

#[test]
fn ping_pong_turns_fire_each_end_once() {
    let keys = [0.0, 1.0];
    let mut p = AnimationPlayer::new(1.0, LoopMode::PingPong);
    assert_eq!(cross(&mut p, 1.0, false, &keys), [1]);
    assert_eq!(cross(&mut p, 1.0, false, &keys), [0]);
    assert_eq!(cross(&mut p, 0.5, false, &keys), [] as [usize; 0]);
    assert_eq!(cross(&mut p, 1e9, false, &keys), [1, 0]);
    let mut p = AnimationPlayer::new(1.0, LoopMode::PingPong);
    assert_eq!(cross(&mut p, 2.0, true, &[0.0, 0.5]), [0, 1]);
}

#[test]
fn backward_ties_keep_file_order() {
    let keys = [0.25, 0.5, 0.5, 0.75];
    let mut p = AnimationPlayer::new(1.0, LoopMode::PingPong);
    p.advance(1.0);
    assert_eq!(cross(&mut p, 1.0, false, &keys), [3, 1, 2, 0]);
}

#[test]
fn keys_outside_the_animation_never_fire() {
    for mode in [LoopMode::OneShot, LoopMode::Loop, LoopMode::PingPong] {
        let mut p = AnimationPlayer::new(1.0, mode);
        assert_eq!(cross(&mut p, 10.0, true, &[-0.5, 1.5]), [] as [usize; 0]);
    }
}

#[test]
fn small_steps_fire_each_pass_once() {
    // 32 steps of 1/8 = 4 s: 4 loops, or 2 ping-pong round trips.
    let keys = [0.0, 0.3, 1.0];
    for (mode, want) in [(LoopMode::Loop, [4, 4, 4]), (LoopMode::PingPong, [2, 4, 2])] {
        let mut p = AnimationPlayer::new(1.0, mode);
        let mut out = Vec::new();
        for _ in 0..32 {
            p.advance_crossing(0.125, false, &keys, &mut out);
        }
        let count = |k| out.iter().filter(|&&i| i == k).count();
        assert_eq!([count(0), count(1), count(2)], want, "{mode:?}");
    }
}

#[test]
fn a_one_shot_at_its_end_fires_nothing() {
    let mut p = AnimationPlayer::new(1.0, LoopMode::OneShot);
    p.seek(1.0);
    assert_eq!(cross(&mut p, 0.5, true, &[1.0]), [] as [usize; 0]);
}

#[test]
fn crossing_stops_at_the_cap() {
    for mode in [LoopMode::OneShot, LoopMode::Loop, LoopMode::PingPong] {
        let mut p = AnimationPlayer::new(1.0, mode);
        let mut out = Vec::new();
        p.advance_capped(0.9, true, &[0.0, 0.25, 0.75], &mut out, 2);
        assert_eq!(out, [0, 1], "{mode:?}");
        // Cap 0: the playhead still moves.
        assert!(p.advance_capped(0.05, false, &[0.92], &mut out, 0));
        assert_eq!(out, [0, 1]);
    }
    let mut p = AnimationPlayer::new(1.0, LoopMode::PingPong);
    p.advance(1.0);
    let mut out = Vec::new();
    p.advance_capped(1.0, false, &[0.25, 0.5, 0.5, 0.75], &mut out, 2);
    assert_eq!(out, [3, 1]);
}
