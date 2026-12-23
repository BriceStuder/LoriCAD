use std::sync::{Arc, Mutex};

use loricad_core::{Entity, ExtEntry, Point};

use super::*;
use crate::{
    AddCopies, AddEntity, Cancelled, Context, Editor, ModifyEntities, Outcome, Provenance,
    RemoveEntities, Reviewer, Reviews, Runner, SetExt, Verdict,
};

fn line(y: f64) -> Entity {
    Entity::Line {
        start: Point::new(0.0, y),
        end: Point::new(1.0, y),
    }
}

/// A pipe and its arrow (which refer to each other) of the plugin `pid`, and
/// a plain line.
fn drawing() -> (Session, [EntityId; 3]) {
    let mut session = Session::default();
    for y in 0..3 {
        session.perform(AddEntity::new(line(f64::from(y))));
    }
    let ids: Vec<EntityId> = session.document().objects().iter().map(|o| o.id).collect();
    let [pipe, arrow, plain] = ids[..] else {
        panic!("three lines")
    };
    for (id, to) in [(pipe, arrow), (arrow, pipe)] {
        let entry = ExtEntry {
            data: "{}".into(),
            object_type: None,
            refs: [("to".to_owned(), vec![to])].into(),
            ..ExtEntry::default()
        };
        session.perform(SetExt::new(id, "pid", Some(entry)));
    }
    session.take_unreviewed_steps();
    for id in [pipe, arrow] {
        session.document_mut().clear_unreviewed(id, "pid");
    }
    (session, [pipe, arrow, plain])
}

fn change(session: &mut Session, id: EntityId, y: f64) {
    session.perform(ModifyEntities::new("Change", vec![(id, line(y))]));
}

fn kinds(step: &StepReview) -> Vec<(EffectKind, EntityId, Option<EntityId>)> {
    let list = step.effects["pid"].iter();
    list.map(|e| (e.kind, e.id, e.from)).collect()
}

#[test]
fn only_steps_that_touch_plugin_objects_are_given_out_and_each_once() {
    let (mut session, [pipe, _, plain]) = drawing();
    change(&mut session, plain, 9.0);
    assert!(session.take_unreviewed_steps().is_empty());
    change(&mut session, pipe, 9.0);
    let steps = session.take_unreviewed_steps();
    assert_eq!(steps.len(), 1);
    assert_eq!(
        (&*steps[0].name, steps[0].made_by),
        ("Change", Provenance::User)
    );
    assert_eq!(kinds(&steps[0]), [(EffectKind::Changed, pipe, None)]);
    assert!(session.take_unreviewed_steps().is_empty());
    assert!(session.document().is_unreviewed(pipe, "pid"));
    session.end_review(steps[0].token, &["pid".into()]);
    assert!(!session.document().is_unreviewed(pipe, "pid"));
}

#[test]
fn a_copy_an_erase_and_a_replacement_are_told_apart() {
    let (mut session, [pipe, arrow, plain]) = drawing();
    let copies = |n| vec![(line(5.0), session_attrs()); n];
    session.perform(AddCopies::new("Copy", copies(2)).with_sources(vec![pipe, plain]));
    let copy = session.document().objects()[3].id;
    let steps = session.take_unreviewed_steps();
    assert_eq!(kinds(&steps[0]), [(EffectKind::Copied, copy, Some(pipe))]);

    session.perform(RemoveEntities::new(vec![pipe]));
    let steps = session.take_unreviewed_steps();
    assert_eq!(kinds(&steps[0]), [(EffectKind::Erased, pipe, None)]);
    assert_eq!(steps[0].effects["pid"][0].entry.refs["to"], [arrow]);
    // What the erased one referred to is marked: it cannot be itself.
    assert!(session.document().is_unreviewed(arrow, "pid"));

    let _ = session.transaction("Lay out", |tx| {
        tx.remove(vec![copy]);
        tx.add_copies_of(vec![copy, copy], 1, copies(2));
        Ok::<_, ()>(())
    });
    let steps = session.take_unreviewed_steps();
    let [.., first, second] = session.document().objects() else {
        panic!("two made")
    };
    assert_eq!(
        kinds(&steps[0]),
        [
            (EffectKind::Replaced, first.id, Some(copy)),
            (EffectKind::Copied, second.id, Some(copy)),
        ]
    );
}

fn session_attrs() -> loricad_core::Attributes {
    loricad_core::Attributes::on_layer(loricad_core::LayerId(0))
}

#[test]
fn an_amendment_is_part_of_the_step_and_the_drawing_counts_as_changed_since_saved() {
    let (mut session, [pipe, arrow, _]) = drawing();
    change(&mut session, pipe, 9.0);
    let step = session.take_unreviewed_steps().remove(0);
    let saved = session.history().position();
    let done = session.amend(step.token, "pid", |tx| {
        tx.modify(arrow, |_| line(8.0));
        Ok::<_, ()>(())
    });
    assert_eq!(done, Ok(()));
    session.mark_saved_at(saved);
    assert!(session.is_modified(), "the file lacks the amendment");
    assert_eq!(session.history().top_undo().unwrap().token, step.token);
    assert!(
        session.take_unreviewed_steps().is_empty(),
        "not reviewed again"
    );
    assert_eq!(session.undo().unwrap().name, "Change");
    assert_eq!(session.document().get(arrow), Some(&line(1.0)));
    assert_eq!(session.document().get(pipe), Some(&line(0.0)));
    session.redo();
    assert_eq!(session.document().get(arrow), Some(&line(8.0)));
}

#[test]
fn an_amendment_that_fails_or_comes_late_changes_nothing() {
    let (mut session, [pipe, _, plain]) = drawing();
    change(&mut session, pipe, 9.0);
    let token = session.take_unreviewed_steps()[0].token;
    let failed = session.amend(token, "pid", |tx| {
        tx.modify(plain, |_| line(7.0));
        Err::<(), _>("no")
    });
    assert_eq!(failed, Err(AmendError::Edit("no")));
    assert_eq!(session.document().get(plain), Some(&line(2.0)));
    // An edit after it, even one undone again, means the drawing moved on.
    change(&mut session, plain, 3.0);
    session.undo();
    let late = session.amend(token, "pid", |_| Ok::<_, ()>(()));
    assert_eq!(late, Err(AmendError::Moved));
    assert!(!session.withdraw(token));
    session.end_review(token, &[]);
    assert!(session.document().is_unreviewed(pipe, "pid"));
}

#[test]
fn an_amendment_marks_the_objects_of_other_plugins_it_touches() {
    let (mut session, [pipe, _, plain]) = drawing();
    session.perform(SetExt::new(plain, "tags", Some(ExtEntry::untyped("1"))));
    change(&mut session, pipe, 9.0);
    let token = session.take_unreviewed_steps().last().unwrap().token;
    session.document_mut().clear_unreviewed(plain, "tags");
    let _ = session.amend(token, "pid", |tx| {
        tx.modify(plain, |_| line(7.0));
        Ok::<_, ()>(())
    });
    assert!(session.document().is_unreviewed(plain, "tags"));
}

#[test]
fn a_withdrawn_step_leaves_no_trace() {
    let (mut session, [pipe, ..]) = drawing();
    session.mark_saved();
    change(&mut session, pipe, 9.0);
    let token = session.take_unreviewed_steps()[0].token;
    assert!(session.withdraw(token));
    assert_eq!(session.document().get(pipe), Some(&line(0.0)));
    assert!(!session.is_modified() && !session.history().can_redo());
    assert!(!session.document().is_unreviewed(pipe, "pid"));
}

#[test]
fn undo_and_redo_say_which_plugin_objects_they_touched() {
    let (mut session, [pipe, _, plain]) = drawing();
    session.perform(
        AddCopies::new("Copy", vec![(line(5.0), session_attrs())]).with_sources(vec![pipe]),
    );
    let copy = session.document().objects()[3].id;
    session.undo();
    assert_eq!(session.take_undone()["pid"], BTreeSet::from([copy]));
    session.redo();
    assert_eq!(session.take_undone()["pid"], BTreeSet::from([copy]));
    change(&mut session, plain, 9.0);
    session.undo();
    assert!(session.take_undone().is_empty());
}

/// Says `verdict`, or with none waits until the command is cancelled.
struct Fixed(Option<Verdict>, Mutex<Vec<StepReview>>);

impl Reviewer for Fixed {
    fn review(&self, ed: &Editor, step: StepReview) -> Result<Verdict, Cancelled> {
        let token = step.token;
        self.1.lock().unwrap().push(step);
        match &self.0 {
            Some(Verdict::Refused) => {
                assert!(ed.withdraw_step(token)?);
                Ok(Verdict::Refused)
            }
            Some(stands) => Ok(stands.clone()),
            None => {
                while !ed.is_cancelled() {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                Err(Cancelled)
            }
        }
    }
}

fn run_with(
    session: &mut Session,
    verdict: Option<Verdict>,
    maker: Option<&'static str>,
    id: EntityId,
) -> (Outcome, usize) {
    let cancels = verdict.is_none();
    let fixed = Arc::new(Fixed(verdict, Mutex::default()));
    let reviewer: Arc<dyn Reviewer> = Arc::clone(&fixed) as _;
    let context = Context::default().with(Arc::new(Reviews(reviewer)));
    let mut runner = Runner::start_with("Test", Vec::new(), context, move |ed| {
        ed.transaction_by("Change", maker, move |tx| {
            tx.modify(id, |_| line(9.0));
            Ok(())
        })
    });
    if cancels {
        while fixed.1.lock().unwrap().is_empty() {
            runner.poll(session);
        }
        runner.cancel_and_settle(session, std::time::Duration::from_secs(5));
    } else {
        runner.wait(session);
    }
    let asked = fixed.1.lock().unwrap().len();
    (runner.outcome().expect("ended"), asked)
}

#[test]
fn data_the_user_changed_is_reviewed_as_that_and_keeps_an_older_mark() {
    let (mut session, [pipe, ..]) = drawing();
    session.document_mut().mark_unreviewed(pipe, "pid");
    let entry = ExtEntry::untyped("{\"size\":2}");
    session.perform(SetExt::by_user(pipe, "pid", entry.clone()));
    assert!(session.document().is_unreviewed(pipe, "pid"));
    let steps = session.take_unreviewed_steps();
    assert_eq!(kinds(&steps[0]), [(EffectKind::DataChanged, pipe, None)]);
    assert_eq!(steps[0].effects["pid"][0].entry, entry);
    session.end_review(steps[0].token, &["pid".into()]);
    assert!(
        session.document().is_unreviewed(pipe, "pid"),
        "the plugin has yet to see to what it missed before"
    );
}

#[test]
fn a_command_waits_for_the_verdict_on_its_transaction() {
    let (mut session, [pipe, _, plain]) = drawing();
    let pid = || vec!["pid".to_owned()];
    let fine = Some(Verdict::Stands { reviewed: pid() });
    let done = run_with(&mut session, fine.clone(), None, pipe);
    assert_eq!(done, (Outcome::Completed, 1));
    assert!(!session.document().is_unreviewed(pipe, "pid"));
    assert!(session.take_unreviewed_steps().is_empty(), "asked already");
    session.undo();

    // Not asked: a plain object, and an edit the plugin made itself.
    let plain = run_with(&mut session, fine.clone(), None, plain);
    assert_eq!(plain, (Outcome::Completed, 0));
    let own = run_with(&mut session, fine, Some("pid"), pipe);
    assert_eq!(own, (Outcome::Completed, 0));
    assert!(session.take_unreviewed_steps().is_empty());
    session.undo();

    let refused = run_with(&mut session, Some(Verdict::Refused), None, pipe);
    assert_eq!(refused, (Outcome::Cancelled, 1));
    assert_eq!(session.document().get(pipe), Some(&line(0.0)));
}

#[test]
fn cancelling_a_command_that_waits_for_a_review_takes_its_edit_back() {
    let (mut session, [pipe, ..]) = drawing();
    let before = session.history().position();
    let done = run_with(&mut session, None, None, pipe);
    assert_eq!(done, (Outcome::Cancelled, 1));
    assert_eq!(session.document().get(pipe), Some(&line(0.0)));
    assert_eq!(session.history().position(), before);
    assert!(!session.document().is_unreviewed(pipe, "pid"));
}
