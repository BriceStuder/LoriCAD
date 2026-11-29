use opendraft_core::{Entity, Point};

use super::*;
use crate::state::AppState;

fn line_state() -> AppState {
    let mut state = AppState::new();
    state.add_entity(Entity::Line {
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
    });
    state
}

fn ends(state: &AppState) -> (Point, Point) {
    let Entity::Line { start, end } = &state.session().document().objects()[0].entity else {
        panic!("a line");
    };
    (*start, *end)
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

fn run(state: &mut AppState, points: &[(f64, f64)], then: &[&str]) {
    state.select_all();
    state.start_command("ALIGN", align);
    state.settle_command();
    for (x, y) in points {
        state.answer_point(Point::new(*x, *y));
        state.settle_command();
    }
    for answer in then {
        if *answer == "enter" {
            state.answer_enter();
        } else {
            state.answer_keyword(answer);
        }
        state.settle_command();
    }
}

#[test]
fn one_pair_moves_the_objects() {
    let mut state = line_state();
    run(&mut state, &[(0.0, 0.0), (5.0, 5.0)], &["enter"]);
    let (a, b) = ends(&state);
    assert!(near(a, Point::new(5.0, 5.0)) && near(b, Point::new(15.0, 5.0)));
    state.undo();
    assert!(near(ends(&state).0, Point::new(0.0, 0.0)), "one undo step");
}

#[test]
fn two_pairs_turn_the_objects_and_scale_only_when_asked() {
    // The line runs along x; the second pair points along y.
    let pairs = [(0.0, 0.0), (0.0, 0.0), (10.0, 0.0), (0.0, 20.0)];
    let mut state = line_state();
    run(&mut state, &pairs, &["No"]);
    let (a, b) = ends(&state);
    assert!(
        near(a, Point::new(0.0, 0.0)) && near(b, Point::new(0.0, 10.0)),
        "{b:?}"
    );

    let mut state = line_state();
    run(&mut state, &pairs, &["Yes"]);
    let (_, b) = ends(&state);
    assert!(near(b, Point::new(0.0, 20.0)), "{b:?}");
}

#[test]
fn a_pair_with_the_same_point_twice_changes_nothing() {
    let mut state = line_state();
    run(
        &mut state,
        &[(0.0, 0.0), (0.0, 0.0), (0.0, 0.0), (5.0, 5.0)],
        &["No"],
    );
    assert!(near(ends(&state).1, Point::new(10.0, 0.0)));
}
