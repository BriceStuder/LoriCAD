use loricad_ui::ribbon::{Column, Ribbon};

use super::*;
use crate::ribbon_def::{catalogue, declared_normal, ribbon_for, RibbonContext};

fn parse(text: &str) -> (Overlay, Vec<String>) {
    Overlay::parse(text, &catalogue())
}

fn tab<'a>(ribbon: &'a Ribbon, name: &str) -> &'a Tab {
    ribbon
        .tabs
        .iter()
        .find(|t| t.title == name)
        .expect("the tab")
}

fn count(ribbon: &Ribbon, command: &str) -> usize {
    ribbon
        .tabs
        .iter()
        .flat_map(|t| &t.panels)
        .flat_map(|p| p.items().into_iter().chain(p.launcher))
        .filter(|i| i.command == command)
        .count()
}

/// The file's text for a built-in tab as built, so a test can change it.
fn text_of(name: &str) -> String {
    let ribbon = declared_normal();
    let cat = Catalogue::of(&ribbon);
    let spec = spec::TabSpec {
        name: name.to_owned(),
        panel: tab(&ribbon, name)
            .panels
            .iter()
            .map(|p| build::spec_of(p, &cat))
            .collect(),
    };
    let file = File {
        format: FORMAT,
        order: Vec::new(),
        tab: vec![spec],
        ..Default::default()
    };
    toml::to_string(&file).expect("serialises")
}

#[test]
fn every_built_in_tab_survives_the_file_unchanged() {
    for context in [
        RibbonContext::Normal,
        RibbonContext::Layout,
        RibbonContext::BlockEditor,
        RibbonContext::ReferenceEditor,
    ] {
        let ribbon = ribbon_for(context);
        let cat = Catalogue::of(&ribbon);
        let names = build::Names::default();
        for tab in ribbon.tabs.iter().filter(|t| !t.contextual || true) {
            for panel in &tab.panels {
                let spec = build::spec_of(panel, &cat);
                let text = toml::to_string(&spec).expect("a panel serialises");
                let again: spec::PanelSpec = toml::from_str(&text).expect("and reads back");
                assert_eq!(again, spec, "{}: {text}", panel.title);
                assert_eq!(
                    &build::panel(&again, &cat, &names),
                    panel,
                    "{}",
                    panel.title
                );
            }
        }
    }
}

#[test]
fn laying_out_a_tab_exactly_as_built_changes_nothing() {
    let before = declared_normal().fitted();
    let (overlay, problems) = parse(&text_of("Home"));
    assert!(problems.is_empty(), "{problems:?}");
    let after = overlay.apply(declared_normal());
    assert_eq!(before.tabs, after.tabs);
}

#[test]
fn no_file_and_an_empty_overlay_change_nothing() {
    let (overlay, problems) = Overlay::load(None);
    assert!(problems.is_empty());
    assert_eq!(
        overlay.apply(declared_normal()).tabs,
        declared_normal().tabs
    );
}

#[test]
fn a_bad_file_leaves_the_ribbon_and_says_why() {
    for text in ["format = ", "format = 2", "format = 1\nzzz = 1"] {
        let (overlay, problems) = parse(text);
        assert_eq!(problems.len(), 1, "{text}");
        assert_eq!(
            overlay.apply(declared_normal()).tabs,
            declared_normal().tabs
        );
    }
}

#[test]
fn hiding_removes_a_button_and_an_unknown_id_is_reported() {
    let (overlay, problems) =
        parse("format = 1\nhide = [\"annotate.leader\", \"nonsense.thing\"]\n");
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("nonsense.thing"));
    let ribbon = overlay.apply(declared_normal());
    assert_eq!(count(&ribbon, "annotate.leader"), 0);
    assert_eq!(
        count(&ribbon, "annotate.mtext"),
        count(&declared_normal(), "annotate.mtext")
    );
}

#[test]
fn a_laid_out_tab_is_the_file_with_a_new_button_put_back() {
    // Annotate as built, less Find and Replace: as if the release added it.
    let text = text_of("Annotate").replace("\"annotate.find\"", "\"annotate.spell\"");
    let (overlay, problems) = parse(&text);
    assert!(problems.is_empty(), "{problems:?}");
    let ribbon = overlay.apply(declared_normal());
    assert_eq!(count(&ribbon, "annotate.find"), 1, "put back");
    let annotation = ribbon
        .tabs
        .iter()
        .find(|t| t.title == "Annotate")
        .and_then(|t| t.panels.iter().find(|p| p.title == "panel: Text"))
        .expect("the panel");
    assert!(annotation
        .items()
        .iter()
        .any(|i| i.command == "annotate.find"));
}

#[test]
fn a_hidden_button_is_not_put_back_and_a_moved_one_is_not_new() {
    let text = text_of("Annotate").replace("\"annotate.find\"", "\"annotate.spell\"");
    let (overlay, _) = parse(&format!("{text}hide = []\n"));
    assert_eq!(count(&overlay.apply(declared_normal()), "annotate.find"), 1);
    let (overlay, _) = parse(&format!(
        "format = 1\nhide = [\"annotate.find\"]\n{}",
        &text[text.find("[[tab]]").unwrap()..]
    ));
    assert_eq!(count(&overlay.apply(declared_normal()), "annotate.find"), 0);
}

#[test]
fn a_new_tab_goes_before_a_contextual_one_and_rows_take_every_kind_of_cell() {
    let text = r#"
format = 1
[[tab]]
name = "Mine"
  [[tab.panel]]
  name = "Layers too"
  launcher = "layer.properties"
    [[tab.panel.column]]
    kind = "large"
    item = "layer.properties"
    [[tab.panel.column]]
    kind = "separator"
    [[tab.panel.column]]
    kind = "rows"
    rows = [[{ control = "layer.list" }], [{ icon = "layer.hide" }, { icon = "layer.freeze" }, "|", "layer.make_current"], [{ icon_split = ["layer.lock", "layer.unlock"] }]]
    [[tab.panel.column]]
    kind = "split"
    label = "Pick"
    items = ["draw.line", "draw.circle"]
"#;
    let (overlay, problems) = parse(text);
    assert!(problems.is_empty(), "{problems:?}");
    let ribbon = overlay.apply(ribbon_for(RibbonContext::Layout));
    let titles: Vec<_> = ribbon.tabs.iter().map(|t| t.title).collect();
    assert_eq!(titles[titles.len() - 2], "Mine");
    assert!(ribbon.tabs.last().unwrap().contextual);
    assert!(ribbon.problems().is_empty());
    let panel = &tab(&ribbon, "Mine").panels[0];
    assert!(panel.launcher.is_some());
    assert!(matches!(panel.columns[1], Column::Separator));
    assert!(matches!(panel.columns[3], Column::LargeSplit(_)));
}

#[test]
fn what_the_file_asks_for_too_much_of_is_fitted_not_obeyed() {
    let text = r#"
format = 1
[[tab]]
name = "Annotate"
  [[tab.panel]]
  name = "Mine"
    [[tab.panel.column]]
    kind = "stack"
    items = ["draw.line", "draw.circle", "draw.arc", "draw.polyline", "draw.rectangle"]
    [[tab.panel.column]]
    kind = "rows"
    rows = [["|", "modify.move", "|", "|", "modify.copy", "modify.rotate", "modify.scale", "modify.mirror", "modify.trim"]]
"#;
    let (overlay, problems) = parse(text);
    assert!(problems.is_empty(), "{problems:?}");
    let ribbon = overlay.apply(declared_normal());
    assert!(ribbon.problems().is_empty());
    let mine = &tab(&ribbon, "Annotate").panels[0];
    assert!(!mine.extra.is_empty(), "the surplus is in the flyout");
}

#[test]
fn mistakes_are_said_and_the_rest_of_the_file_still_applies() {
    let text = r#"
format = 1
[[tab]]
name = ""
[[tab]]
name = "Home"
[[tab]]
name = "Home"
[[tab]]
name = "Mine"
  [[tab.panel]]
  name = "P"
  launcher = "nope"
    [[tab.panel.column]]
    kind = "stack"
    items = ["nope.one", "draw.line"]
    [[tab.panel.column]]
    kind = "rows"
    rows = [[{ icon = "draw.line", control = "layer.list" }, { split = [] }, "nope.two"]]
"#;
    let (overlay, problems) = parse(text);
    assert_eq!(problems.len(), 6, "{problems:#?}");
    let ribbon = overlay.apply(declared_normal());
    let mine = &tab(&ribbon, "Mine").panels[0];
    assert_eq!(mine.items().len(), 1, "only the stack's draw.line is left");
}

#[test]
fn a_file_that_would_leave_no_tab_leaves_the_ribbon() {
    let all: Vec<String> = catalogue()
        .items
        .iter()
        .map(|i| format!("\"{}\"", i.command))
        .collect();
    let (overlay, _) = parse(&format!("format = 1\nhide = [{}]\n", all.join(",")));
    let ribbon = overlay.apply(declared_normal());
    assert!(!ribbon.tabs.is_empty());
}

#[test]
fn a_file_naming_too_much_is_not_used() {
    let ids = vec!["draw.line"; spec::REFS_MAX + 1];
    let text = format!("format = 1\nhide = {:?}\n", ids);
    let (overlay, problems) = parse(&text);
    assert!(
        problems.iter().any(|p| p.contains("none is used")),
        "{problems:?}"
    );
    assert_eq!(
        overlay.apply(declared_normal()).tabs,
        declared_normal().tabs
    );
}

#[test]
fn the_order_puts_the_listed_tabs_first_and_each_other_after_the_one_before_it() {
    let built = declared_normal();
    let names: Vec<&str> = built
        .tabs
        .iter()
        .filter(|t| !t.contextual)
        .map(|t| t.title)
        .collect();
    assert!(names.len() >= 4);
    let (last, first) = (names[names.len() - 1], names[0]);
    let text = format!("format = 1\norder = [\"{last}\", \"No Such Tab\", \"{first}\"]\n");
    let (overlay, problems) = parse(&text);
    assert!(problems.is_empty(), "{problems:?}");
    let ribbon = overlay.apply_unfitted(declared_normal());
    let now: Vec<&str> = ribbon
        .tabs
        .iter()
        .filter(|t| !t.contextual)
        .map(|t| t.title)
        .collect();
    assert_eq!(now.len(), names.len());
    assert_eq!(now[0], last);
    assert_eq!(now[1], first);
    // What the file does not list follows the tab that came before it.
    assert_eq!(&now[2..], &names[1..names.len() - 1]);
}

#[test]
fn an_order_with_bad_names_is_cleaned_and_said() {
    let long = "x".repeat(30);
    let text = format!("format = 1\norder = [\"Home\", \"Home\", \"{long}\"]\n");
    let (overlay, problems) = parse(&text);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(overlay.file.order, ["Home"]);
}
