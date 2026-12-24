//! The active zone, for the annotations begun in it.

use super::*;

#[test]
fn the_active_zone_sizes_a_text_where_a_smaller_one_overlaps_it() {
    let mut state = plan();
    let zones = state.session().document().scale_zones();
    let plan = zones[0].viewports.clone();
    state.toggle_active_zone(plan.clone());
    let said = "Active scale zone: Plan - 1:50";
    assert!(state.cmdline.log.iter().any(|l| l == said));
    assert!(!state.session().is_modified(), "it is not an edit");
    run(
        &mut state,
        "annotate.text_line",
        &["5000,0", "2.5", "0", "A"],
    );
    assert_eq!(height(last(&state)), 125.0);
    state.show_scale_zones(false);
    run(
        &mut state,
        "annotate.text_line",
        &["5000,0", "300", "0", "B"],
    );
    assert_eq!(height(last(&state)), 300.0, "hidden, no zone sizes");
    state.show_scale_zones(true);
    state.toggle_active_zone(plan);
    run(
        &mut state,
        "annotate.text_line",
        &["5000,0", "2.5", "0", "C"],
    );
    assert_eq!(height(last(&state)), 50.0, "released: the smaller one");
}
