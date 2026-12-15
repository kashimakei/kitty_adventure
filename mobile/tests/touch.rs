//! The touch gestures, driven headless with playfield positions and timestamps the way
//! `input::Input` replays them each frame.

use kitty_mobile::input::touch::{Gestures, Phase, Recogniser, Thresholds, MOUSE_ID, SLIDER_CENTRE, SLIDER_REACH};
use kitty_mobile::input::{Controls, Keys, Pending, Raw, Recorder};
use macroquad::math::{vec2, Vec2};
use macroquad::miniquad::{EventHandler, KeyCode, KeyMods, MouseButton};

/// 10 playfield units per mm: dead zone 15, swipe 70.
fn recogniser() -> Recogniser {
    Recogniser::new(Thresholds::new(10.0))
}

const FRAME: f64 = 1.0 / 60.0;
/// Somewhere on the right half (the action finger), and on the left half (the slider) straight
/// above the slider bar's middle.
const RIGHT: Vec2 = Vec2::from_array([450.0, 800.0]);
const LEFT: Vec2 = Vec2::from_array([150.0, 900.0]);

fn nothing(g: &Gestures) -> bool {
    !g.press && !g.leap && !g.drop && !g.pause && !g.any_tap
}

#[test]
fn thresholds_scale_with_density_within_bounds() {
    let t = Thresholds::new(10.0);
    assert_eq!((t.dead_zone, t.swipe), (15.0, 70.0));
    // A huge or broken density lands on the bounds instead of making gestures impossible
    let big = Thresholds::new(100.0);
    let tiny = Thresholds::new(0.0);
    let nan = Thresholds::new(f32::NAN);
    assert!(big.swipe <= 110.0 && big.dead_zone <= 24.0);
    assert!(tiny.swipe >= 28.0 && tiny.dead_zone >= 4.0);
    assert_eq!(nan, tiny);
    assert!(Thresholds::new(f32::INFINITY) == big);
}

#[test]
fn a_tap_whose_down_and_up_arrive_together_still_presses_and_leaps() {
    let mut r = recogniser();
    r.event(3, Phase::Down, RIGHT, 0.0);
    r.event(3, Phase::Up, RIGHT, 0.0);
    let g = r.take();
    assert!(g.press && g.leap && g.any_tap, "{g:?}");
    assert!(!g.charge_held && !g.drop);
    assert!(nothing(&r.take()));
}

#[test]
fn a_down_followed_by_a_move_in_the_same_frame_still_presses() {
    let mut r = recogniser();
    r.event(0, Phase::Down, RIGHT, 0.0);
    r.event(0, Phase::Move, RIGHT + vec2(3.0, 2.0), 0.0);
    let g = r.take();
    assert!(g.press && g.charge_held && !g.leap, "{g:?}");
}

#[test]
fn holding_charges_and_releasing_leaps_once() {
    let mut r = recogniser();
    r.event(0, Phase::Down, RIGHT, 0.0);
    let g = r.take();
    assert!(g.press && g.charge_held && !g.leap);
    for frame in 1..30 {
        r.event(0, Phase::Move, RIGHT + vec2(0.0, frame as f32 * 0.2), frame as f64 * FRAME);
        let g = r.take();
        assert!(!g.press && g.charge_held && !g.leap && !g.drop, "frame {frame}: {g:?}");
    }
    r.event(0, Phase::Up, RIGHT, 0.5);
    let g = r.take();
    assert!(g.leap && !g.charge_held && !g.press && !g.drop);
    let g = r.take();
    assert!(nothing(&g) && !g.charge_held);
}

#[test]
fn a_flick_down_drops_once_and_never_leaps() {
    let mut r = recogniser();
    r.event(0, Phase::Down, RIGHT, 0.0);
    assert!(r.take().press);
    r.event(0, Phase::Move, RIGHT + vec2(2.0, 30.0), FRAME);
    assert!(!r.take().drop, "30 units isn't a swipe yet");
    r.event(0, Phase::Move, RIGHT + vec2(4.0, 75.0), 2.0 * FRAME);
    let g = r.take();
    assert!(g.drop && !g.charge_held && !g.leap, "{g:?}");
    // Carrying on down doesn't drop again, and lifting doesn't leap
    r.event(0, Phase::Move, RIGHT + vec2(4.0, 160.0), 3.0 * FRAME);
    r.event(0, Phase::Up, RIGHT + vec2(4.0, 200.0), 4.0 * FRAME);
    let g = r.take();
    assert!(nothing(&g) && !g.charge_held, "{g:?}");
}

#[test]
fn a_flick_that_arrives_in_one_batch_drops_instead_of_leaping() {
    let mut r = recogniser();
    r.event(0, Phase::Down, RIGHT, 0.0);
    r.event(0, Phase::Up, RIGHT + vec2(0.0, 90.0), 0.0);
    let g = r.take();
    assert!(g.press && g.drop && !g.leap, "{g:?}");
}

#[test]
fn a_flick_after_holding_still_drops() {
    // No moves while the finger rests, then a quick flick: the resting place still counts as
    // where the swipe started
    let mut r = recogniser();
    r.event(0, Phase::Down, RIGHT, 0.0);
    r.event(0, Phase::Move, RIGHT + vec2(0.0, 80.0), 1.0);
    let g = r.take();
    assert!(g.drop, "{g:?}");
}

#[test]
fn a_flick_split_across_slow_frames_still_drops() {
    // Events only carry the time of the frame that replays them. With frames 0.38 s apart (a
    // hitch, or a slow browser) a quick flick lands in three frames
    let mut r = recogniser();
    let frame = |r: &mut Recogniser, n: usize, y: f32, phase: Phase| {
        let now = n as f64 * 0.38;
        r.frame(now);
        r.event(0, phase, RIGHT + vec2(0.0, y), now);
        r.take()
    };
    assert!(frame(&mut r, 0, 0.0, Phase::Down).press);
    assert!(!frame(&mut r, 1, 37.0, Phase::Move).drop);
    let g = frame(&mut r, 2, 74.0, Phase::Move);
    assert!(g.drop && !g.charge_held, "{g:?}");
    assert!(!frame(&mut r, 3, 110.0, Phase::Up).leap);
}

#[test]
fn a_slow_drag_at_60_frames_a_second_never_drops() {
    // The same as the slow drag below, with the frame bookkeeping Input does
    let mut r = recogniser();
    for n in 0..=60 {
        let now = n as f64 * FRAME;
        r.frame(now);
        let phase = if n == 0 { Phase::Down } else { Phase::Move };
        r.event(0, phase, RIGHT + vec2(0.0, n as f32 * 2.0), now);
        assert!(!r.take().drop, "frame {n}");
    }
}

#[test]
fn slow_or_sideways_drags_never_drop() {
    // 120 units down, but over a second
    let mut r = recogniser();
    r.event(0, Phase::Down, RIGHT, 0.0);
    for frame in 1..=60 {
        r.event(0, Phase::Move, RIGHT + vec2(0.0, frame as f32 * 2.0), frame as f64 * FRAME);
    }
    let g = r.take();
    assert!(!g.drop && g.charge_held);
    r.event(0, Phase::Up, RIGHT + vec2(0.0, 120.0), 61.0 * FRAME);
    assert!(r.take().leap, "a slow drag is still a release");

    // Fast, but more sideways than down
    let mut r = recogniser();
    r.event(1, Phase::Down, RIGHT, 0.0);
    r.event(1, Phase::Move, RIGHT + vec2(60.0, 40.0), FRAME);
    r.event(1, Phase::Move, RIGHT + vec2(110.0, 80.0), 2.0 * FRAME);
    r.event(1, Phase::Up, RIGHT + vec2(110.0, 80.0), 3.0 * FRAME);
    let g = r.take();
    assert!(!g.drop && g.leap, "{g:?}");

    // Fast and straight up
    let mut r = recogniser();
    r.event(2, Phase::Down, RIGHT, 0.0);
    r.event(2, Phase::Move, RIGHT - vec2(0.0, 120.0), FRAME);
    assert!(!r.take().drop);
}

#[test]
fn the_slider_has_a_dead_zone_and_reaches_full_speed() {
    assert_eq!(LEFT.x, SLIDER_CENTRE.x);
    let mut r = recogniser();
    r.event(0, Phase::Down, LEFT, 0.0);
    let g = r.take();
    assert_eq!(g.move_x, 0.0);
    assert!(!g.press && !g.charge_held && g.any_tap, "the slider never jumps");
    r.event(0, Phase::Move, LEFT + vec2(14.0, 0.0), FRAME);
    assert_eq!(r.take().move_x, 0.0, "inside the dead zone");
    r.event(0, Phase::Move, LEFT + vec2(16.0, 0.0), 2.0 * FRAME);
    let slow = r.take().move_x;
    assert!((0.2..0.25).contains(&slow), "just past the dead zone: {slow}");
    r.event(0, Phase::Move, LEFT + vec2(80.0, 0.0), 3.0 * FRAME);
    let mid = r.take().move_x;
    assert!(mid > slow && mid < 1.0, "{mid}");
    r.event(0, Phase::Move, LEFT + vec2(SLIDER_REACH - 5.0, 0.0), 4.0 * FRAME);
    assert_eq!(r.take().move_x, 1.0, "close to full snaps to full");
    r.event(0, Phase::Move, LEFT + vec2(-150.0, 30.0), 5.0 * FRAME);
    assert_eq!(r.take().move_x, -1.0);
    // Up and down don't matter
    r.event(0, Phase::Move, LEFT + vec2(0.0, -200.0), 6.0 * FRAME);
    assert_eq!(r.take().move_x, 0.0);
}

#[test]
fn the_slider_bar_stays_put_and_the_knob_goes_where_the_thumb_is() {
    let mut r = recogniser();
    // Landing left of the bar's middle walks left straight away, wherever up the left half
    r.event(0, Phase::Down, vec2(SLIDER_CENTRE.x - 70.0, 300.0), 0.0);
    let g = r.take();
    assert!(g.move_x < -0.5 && g.move_x > -1.0 && !g.press, "{g:?}");
    // Well past the end (the slider keeps the finger even across the middle): the knob stops at
    // the end, at full speed
    r.event(0, Phase::Move, vec2(SLIDER_CENTRE.x + 450.0, 300.0), FRAME);
    assert_eq!(r.take().move_x, 1.0);
    assert_eq!(r.slider().unwrap().offset(), SLIDER_REACH);
    // Back over the middle stops her, however far the thumb went
    r.event(0, Phase::Move, vec2(SLIDER_CENTRE.x + 5.0, 600.0), 2.0 * FRAME);
    assert_eq!(r.take().move_x, 0.0);
    r.event(0, Phase::Up, vec2(SLIDER_CENTRE.x + 5.0, 600.0), 3.0 * FRAME);
    assert!(r.slider().is_none());
}


#[test]
fn the_newest_thumb_takes_over_the_slider() {
    let mut r = recogniser();
    r.event(0, Phase::Down, LEFT, 0.0);
    r.event(0, Phase::Move, LEFT + vec2(150.0, 0.0), FRAME);
    assert_eq!(r.take().move_x, 1.0);
    // A second thumb lands left of the middle: it's the slider now, going left
    let other = vec2(SLIDER_CENTRE.x - 60.0, 1000.0);
    r.event(1, Phase::Down, other, 2.0 * FRAME);
    let g = r.take().move_x;
    assert!(g < -0.3 && g > -1.0, "{g}");
    r.event(1, Phase::Move, other - vec2(150.0, 0.0), 3.0 * FRAME);
    assert_eq!(r.take().move_x, -1.0);
    // The first thumb no longer does anything, even when it lifts
    r.event(0, Phase::Move, LEFT + vec2(300.0, 0.0), 4.0 * FRAME);
    r.event(0, Phase::Up, LEFT + vec2(300.0, 0.0), 5.0 * FRAME);
    let g = r.take();
    assert_eq!(g.move_x, -1.0);
    assert!(!g.leap);
    r.event(1, Phase::Up, other, 6.0 * FRAME);
    assert_eq!(r.take().move_x, 0.0);
}

#[test]
fn lifting_or_cancelling_the_slider_stops() {
    for phase in [Phase::Up, Phase::Cancel] {
        let mut r = recogniser();
        r.event(0, Phase::Down, LEFT, 0.0);
        r.event(0, Phase::Move, LEFT + vec2(150.0, 0.0), FRAME);
        assert_eq!(r.take().move_x, 1.0);
        r.event(0, phase, LEFT + vec2(150.0, 0.0), 2.0 * FRAME);
        let g = r.take();
        assert_eq!(g.move_x, 0.0);
        assert!(r.slider().is_none());
        assert!(!g.leap);
    }
}

#[test]
fn the_pause_corner_pauses_and_never_jumps() {
    // On the button, and out in the letterbox beyond the corner
    for at in [vec2(572.0, 92.0), vec2(545.0, 125.0), vec2(640.0, -30.0)] {
        let mut r = recogniser();
        r.event(0, Phase::Down, at, 0.0);
        let g = r.take();
        assert!(g.pause && !g.press && !g.charge_held, "{at}: {g:?}");
        r.event(0, Phase::Move, at + vec2(-300.0, 400.0), FRAME);
        r.event(0, Phase::Up, at + vec2(-300.0, 400.0), 2.0 * FRAME);
        let g = r.take();
        assert!(nothing(&g) && g.move_x == 0.0, "{at}: {g:?}");
    }
    // Just below the corner, and the bottom-right letterbox, are action fingers
    for at in [vec2(572.0, 140.0), vec2(650.0, 1250.0)] {
        let mut r = recogniser();
        r.event(0, Phase::Down, at, 0.0);
        let g = r.take();
        assert!(g.press && !g.pause, "{at}: {g:?}");
    }
}

#[test]
fn fingers_down_when_the_screen_changes_do_nothing_until_lifted() {
    let mut r = recogniser();
    r.event(0, Phase::Down, RIGHT, 0.0);
    r.event(1, Phase::Down, LEFT, 0.0);
    r.event(1, Phase::Move, LEFT + vec2(150.0, 0.0), FRAME);
    let g = r.take();
    assert!(g.press && g.charge_held && g.move_x == 1.0);
    // The press dismissed a menu; play starts with both fingers still down
    r.ignore_current();
    let g = r.take();
    assert!(nothing(&g) && !g.charge_held && g.move_x == 0.0, "{g:?}");
    r.event(1, Phase::Move, LEFT + vec2(-150.0, 0.0), 2.0 * FRAME);
    r.event(0, Phase::Move, RIGHT + vec2(0.0, 120.0), 2.0 * FRAME);
    r.event(0, Phase::Up, RIGHT + vec2(0.0, 120.0), 3.0 * FRAME);
    let g = r.take();
    assert!(nothing(&g) && !g.charge_held && g.move_x == 0.0, "{g:?}");
    assert!(r.slider().is_none());
    // New fingers work as usual
    r.event(2, Phase::Down, RIGHT, 4.0 * FRAME);
    let g = r.take();
    assert!(g.press && g.charge_held);
    // Edges not yet taken when the screen changes are dropped too
    let mut r = recogniser();
    r.event(0, Phase::Down, RIGHT, 0.0);
    r.event(0, Phase::Up, RIGHT, 0.0);
    r.ignore_current();
    assert!(nothing(&r.take()));
}

#[test]
fn a_cancelled_touch_or_the_app_going_away_releases_without_leaping() {
    let mut r = recogniser();
    r.event(0, Phase::Down, RIGHT, 0.0);
    r.take();
    r.event(0, Phase::Cancel, RIGHT, FRAME);
    let g = r.take();
    assert!(!g.leap && !g.charge_held);

    let mut r = recogniser();
    r.event(0, Phase::Down, RIGHT, 0.0);
    r.event(1, Phase::Down, LEFT, 0.0);
    r.event(1, Phase::Move, LEFT + vec2(150.0, 0.0), FRAME);
    r.take();
    r.release_all();
    let g = r.take();
    assert!(!g.leap && !g.charge_held && g.move_x == 0.0, "{g:?}");
    // Their lifts, if they ever come, are ignored
    r.event(0, Phase::Up, RIGHT, 1.0);
    r.event(1, Phase::Up, LEFT, 1.0);
    assert!(nothing(&r.take()));
}

#[test]
fn a_lost_lift_doesnt_leave_a_finger_stuck() {
    // The same id landing again means its lift went missing: the new touch counts, the old one
    // doesn't leap
    let mut r = recogniser();
    r.event(5, Phase::Down, RIGHT, 0.0);
    r.take();
    r.event(5, Phase::Down, RIGHT + vec2(20.0, 0.0), 1.0);
    let g = r.take();
    assert!(g.press && g.charge_held && !g.leap);
    r.event(5, Phase::Up, RIGHT, 1.2);
    let g = r.take();
    assert!(g.leap && !g.charge_held);
}

#[test]
fn two_thumbs_walk_and_jump_together() {
    let mut r = recogniser();
    r.event(0, Phase::Down, LEFT, 0.0);
    r.event(0, Phase::Move, LEFT + vec2(150.0, 0.0), FRAME);
    r.event(1, Phase::Down, RIGHT, FRAME);
    let g = r.take();
    assert!(g.move_x == 1.0 && g.press && g.charge_held, "{g:?}");
    // The action thumb flicks down while the slider keeps running
    r.event(1, Phase::Move, RIGHT + vec2(0.0, 90.0), 2.0 * FRAME);
    r.event(0, Phase::Move, LEFT + vec2(155.0, 4.0), 2.0 * FRAME);
    let g = r.take();
    assert!(g.move_x == 1.0 && g.drop && !g.charge_held, "{g:?}");
    r.event(1, Phase::Up, RIGHT + vec2(0.0, 90.0), 3.0 * FRAME);
    // A new jump while still running
    r.event(2, Phase::Down, RIGHT, 4.0 * FRAME);
    r.event(2, Phase::Up, RIGHT, 5.0 * FRAME);
    let g = r.take();
    assert!(g.move_x == 1.0 && g.press && g.leap && !g.drop, "{g:?}");
    // Lifting the slider thumb doesn't jump
    r.event(0, Phase::Up, LEFT, 6.0 * FRAME);
    let g = r.take();
    assert!(g.move_x == 0.0 && nothing(&g));
}

#[test]
fn fingers_keep_their_job_across_the_middle() {
    let mut r = recogniser();
    // An action finger wandering left neither walks nor stops counting as a release
    r.event(0, Phase::Down, RIGHT, 0.0);
    r.event(0, Phase::Move, vec2(80.0, 800.0), 0.5);
    let g = r.take();
    assert!(g.move_x == 0.0 && g.charge_held);
    r.event(0, Phase::Up, vec2(80.0, 800.0), 0.6);
    assert!(r.take().leap);
}

#[test]
fn a_second_action_finger_takes_over_without_a_stray_leap() {
    let mut r = recogniser();
    r.event(0, Phase::Down, RIGHT, 0.0);
    r.take();
    r.event(1, Phase::Down, RIGHT + vec2(60.0, 0.0), 0.2);
    let g = r.take();
    assert!(g.press && g.charge_held);
    r.event(0, Phase::Up, RIGHT, 0.3);
    let g = r.take();
    assert!(!g.leap && g.charge_held, "the first finger was superseded: {g:?}");
    r.event(1, Phase::Up, RIGHT, 0.4);
    assert!(r.take().leap);
}

#[test]
fn the_mouse_plays_a_finger() {
    let mut recorder = Recorder::default();
    recorder.mouse_motion_event(100.0, 100.0); // hovering does nothing
    recorder.mouse_button_down_event(MouseButton::Right, 450.0, 800.0); // nor other buttons
    recorder.mouse_button_down_event(MouseButton::Left, LEFT.x, LEFT.y);
    recorder.mouse_motion_event(LEFT.x + 150.0, LEFT.y);
    let mut r = recogniser();
    let replay = |recorder: &mut Recorder, r: &mut Recogniser, time: f64| {
        for event in recorder.events.drain(..) {
            if let Raw::Touch { id, phase, x, y } = event {
                assert_eq!(id, MOUSE_ID);
                r.event(id, phase, vec2(x, y), time);
            }
        }
        r.take()
    };
    assert_eq!(replay(&mut recorder, &mut r, 0.0).move_x, 1.0);
    recorder.mouse_button_up_event(MouseButton::Left, LEFT.x + 150.0, LEFT.y);
    recorder.mouse_motion_event(LEFT.x, LEFT.y);
    assert_eq!(replay(&mut recorder, &mut r, FRAME).move_x, 0.0);
    // A click on the right half is a quick tap
    recorder.mouse_button_down_event(MouseButton::Left, RIGHT.x, RIGHT.y);
    recorder.mouse_button_up_event(MouseButton::Left, RIGHT.x, RIGHT.y);
    let g = replay(&mut recorder, &mut r, 2.0 * FRAME);
    assert!(g.press && g.leap && g.any_tap);
    assert!(!recorder.touch_seen, "the mouse isn't a touch screen");
    // Minimizing while the button is down: the release that never comes isn't waited for
    recorder.mouse_button_down_event(MouseButton::Left, RIGHT.x, RIGHT.y);
    recorder.window_minimized_event();
    recorder.mouse_button_up_event(MouseButton::Left, RIGHT.x, RIGHT.y);
    assert_eq!(recorder.events.last(), Some(&Raw::Minimized));
}

#[test]
fn fullscreen_keys_are_not_keys_to_the_game() {
    let alt = KeyMods { alt: true, ..KeyMods::default() };
    let none = KeyMods::default();
    let mut recorder = Recorder::default();
    recorder.key_down_event(KeyCode::F11, none, false);
    recorder.key_down_event(KeyCode::F11, none, true);
    recorder.key_up_event(KeyCode::F11, none);
    assert_eq!(recorder.events.drain(..).collect::<Vec<_>>(), [Raw::Fullscreen]);
    // Alt let go before Enter: Enter's repeats come without Alt, and still don't press buttons
    recorder.key_down_event(KeyCode::LeftAlt, alt, false);
    recorder.key_down_event(KeyCode::Enter, alt, false);
    recorder.key_up_event(KeyCode::LeftAlt, none);
    recorder.key_down_event(KeyCode::Enter, none, true);
    recorder.key_up_event(KeyCode::Enter, none);
    let events: Vec<_> = recorder.events.drain(..).collect();
    assert!(events.contains(&Raw::Fullscreen));
    assert!(!events.iter().any(|e| matches!(e, Raw::Key { code: KeyCode::Enter, .. })), "{events:?}");
    // Then Enter is Enter again
    recorder.key_down_event(KeyCode::Enter, none, false);
    assert_eq!(recorder.events.last(), Some(&Raw::Key { code: KeyCode::Enter, down: true, repeat: false }));
}

#[test]
fn edges_wait_for_the_next_physics_step() {
    let mut pending = Pending::default();
    // A quick tap in a frame that runs no step
    let tap = Controls { press: true, leap: true, any_tap: true, ..Controls::default() };
    pending.add(&tap);
    // The next frame: nothing new, but the step sees the tap
    let now = Controls { move_x: 0.5, ..Controls::default() };
    pending.add(&now);
    let step = pending.take(&now);
    assert!(step.press && step.leap && !step.charge_held && step.move_x == 0.5);
    // A second step in the same frame doesn't see it again
    let step = pending.take(&now);
    assert!(!step.press && !step.leap && !step.drop);
    // Held state comes from now, edges from whenever they happened
    pending.add(&Controls { drop: true, ..Controls::default() });
    let held = Controls { charge_held: true, ..Controls::default() };
    let step = pending.take(&held);
    assert!(step.drop && step.charge_held && !step.press);
}

/// Android sends a held key's auto-repeat as fresh presses with no repeat flag: each key acts once
/// until it's let go, so holding Down drops through one branch and holding P doesn't flicker the
/// pause.
#[test]
fn a_held_key_acts_once_however_it_repeats() {
    let mut keys = Keys::default();
    for (code, pauses) in [(KeyCode::Down, false), (KeyCode::S, false), (KeyCode::P, true), (KeyCode::Escape, true)] {
        let acted = |c: &Controls| if pauses { c.pause } else { c.drop };
        keys.event(code, true, false);
        assert!(acted(&keys.take_edges()), "{code:?}");
        for repeat in [false, true, false, false] {
            keys.event(code, true, repeat);
            assert!(!acted(&keys.take_edges()), "{code:?} repeating (flag {repeat})");
        }
        keys.event(code, false, false);
        keys.event(code, true, false);
        assert!(acted(&keys.take_edges()), "{code:?} pressed again");
        keys.event(code, false, false);
    }
    // The jump key: one press, held through the repeats, one leap
    keys.event(KeyCode::Space, true, false);
    let c = keys.take_edges();
    assert!(c.press && c.charge_held && !c.leap);
    for _ in 0..4 {
        keys.event(KeyCode::Space, true, false);
        let c = keys.take_edges();
        assert!(!c.press && c.charge_held && !c.leap);
    }
    keys.event(KeyCode::Space, false, false);
    let c = keys.take_edges();
    assert!(c.leap && !c.charge_held && !c.press);
}

/// When the app goes away (minimized, or a hidden tab's long gap between frames), held keys are
/// let go without a leap: their release, if it ever arrives, does nothing, and pressing them
/// again on return works at once.
#[test]
fn keys_held_when_the_app_goes_away_are_let_go() {
    let mut keys = Keys::default();
    keys.event(KeyCode::Space, true, false);
    keys.event(KeyCode::Down, true, false);
    keys.take_edges();
    keys.release_all();
    let c = keys.take_edges();
    assert!(!c.charge_held && !c.leap);
    keys.event(KeyCode::Space, false, false);
    assert!(!keys.take_edges().leap, "a release after going away leapt");
    keys.event(KeyCode::Space, true, false);
    keys.event(KeyCode::Down, true, false);
    let c = keys.take_edges();
    assert!(c.press && c.charge_held && c.drop, "{c:?}");
}
