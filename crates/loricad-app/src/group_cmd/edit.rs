//! GROUPMANAGER and GROUPEDIT: pick a group by name, then act on it.

use loricad_commands::{Answer, Cancelled, Editor, Options, SetGroups, Wording};
use loricad_core::{group_key, Document, EntityId};
use loricad_ui::key;

use super::{description_prompt, dissolve, list, read_name, valid_name};
use crate::selection::GroupSelection;

pub fn group_manager(ed: &mut Editor) -> Result<(), Cancelled> {
    list(ed)?;
    let name = read_name(ed)?;
    match ed
        .get_keyword(
            Options::new(key!("Group action"))
                .keyword("Select", "S")
                .keyword("Edit", "E")
                .keyword("Ungroup", "U")
                .default("Select".to_owned()),
        )?
        .as_str()
    {
        "Edit" => edit_named(ed, name),
        "Ungroup" => dissolve(ed, vec![name]),
        _ => {
            let ids = ed.read(move |doc| {
                doc.group_entities(&name)
                    .into_iter()
                    .filter(|&id| {
                        doc.object(id).is_some_and(|o| {
                            o.layout == doc.active_layout() && doc.is_selectable(o)
                        })
                    })
                    .collect::<Vec<_>>()
            })?;
            if ids.is_empty() {
                ed.say(key!("No selectable members in the current space."));
            } else {
                ed.select(ids);
            }
            Ok(())
        }
    }
}

pub fn group_edit(ed: &mut Editor) -> Result<(), Cancelled> {
    let names = ed.read({
        let ids = ed.pickset().to_vec();
        move |doc| names_for(doc, &ids)
    })?;
    let name = if names.len() == 1 {
        names[0].clone()
    } else {
        match ed.ask_object(Options::new(key!("Select a group to edit")).keyword("Name", "N"))? {
            Answer::Value(object) => {
                let names = ed.read(move |doc| names_for(doc, &[object.id]))?;
                let Some(first) = names.first() else {
                    ed.say(key!("The selection contains no group."));
                    return Ok(());
                };
                first.clone()
            }
            Answer::Keyword(_) => read_name(ed)?,
            Answer::Enter => return Ok(()),
        }
    };
    edit_named(ed, name)
}

fn names_for(doc: &Document, ids: &[EntityId]) -> Vec<String> {
    doc.outer_groups(doc.groups_containing(ids))
        .iter()
        .map(|g| g.name.clone())
        .collect()
}

fn edit_named(ed: &mut Editor, name: String) -> Result<(), Cancelled> {
    if !ed.read({
        let name = name.clone();
        move |doc| doc.group(&name).is_some()
    })? {
        ed.say(key!("Group not found."));
        return Ok(());
    }
    let op = ed.get_keyword(
        Options::new(key!("Edit group"))
            .keyword("Add", "A")
            .keyword("Remove", "R")
            .keyword("AddGroup", "AG")
            .keyword("RemoveGroup", "RG")
            .keyword("Rename", "N")
            .keyword("Description", "D")
            .keyword("Selectable", "S"),
    )?;
    let mut ids = Vec::new();
    let mut text = String::new();
    match op.as_str() {
        "Add" | "Remove" => {
            ed.deselect(ed.pickset().to_vec());
            let single = ed.context().get::<GroupSelection>();
            let prompt = key!("Select individual objects");
            ids = match single {
                Some(single) => single.single(|| ed.get_selection(prompt))?,
                None => ed.get_selection(prompt)?,
            };
        }
        "Rename" => text = ed.get_string(key!("Enter a new group name"))?,
        "Description" => text = description_prompt(ed)?,
        "AddGroup" | "RemoveGroup" => text = read_name(ed)?,
        _ => {}
    }
    let error = ed.transaction("Edit group", move |tx| {
        let doc = tx.document();
        let key = group_key(&name);
        let mut groups = doc.groups().to_vec();
        let i = groups
            .iter()
            .position(|g| group_key(&g.name) == key)
            .ok_or(Cancelled)?;
        let group = &mut groups[i];
        let mut note = None;
        match op.as_str() {
            "Add" => {
                let space = doc
                    .group_entities(&name)
                    .first()
                    .and_then(|&id| doc.object(id))
                    .map(|o| o.layout);
                if ids
                    .iter()
                    .any(|&id| doc.object(id).map(|o| o.layout) != space)
                {
                    return Ok(Some(
                        key!("Group members must be in the same space.").into(),
                    ));
                }
                let added = ids.len();
                group.entities.extend(ids);
                note = Some(
                    Wording::new(
                        key!("%{objects} added to group %{name}."),
                        &[("name", &name)],
                    )
                    .part("objects", crate::text::objects(added)),
                );
            }
            "Remove" => {
                let before = group.entities.len();
                group.entities.retain(|id| !ids.contains(id));
                let removed = before - group.entities.len();
                note = Some(
                    Wording::new(
                        key!("%{objects} removed from group %{name}."),
                        &[("name", &name)],
                    )
                    .part("objects", crate::text::objects(removed)),
                );
                if removed == 0 {
                    return Ok(Some(
                        key!("None of the selected objects is a direct member of this group.")
                            .into(),
                    ));
                }
            }
            "Selectable" => group.selectable = !group.selectable,
            "Description" => group.description = text,
            "Rename" => {
                let renamed = group_key(&text);
                if !valid_name(text.trim()) || (renamed != key && doc.group(&text).is_some()) {
                    return Ok(Some(
                        key!("Invalid group name or a group with that name already exists.").into(),
                    ));
                }
                group.name = text.trim().to_owned();
                group.unnamed = false;
                for group in &mut groups {
                    for child in &mut group.children {
                        if group_key(child) == key {
                            *child = text.trim().to_owned();
                        }
                    }
                }
            }
            "AddGroup" => {
                let Some(child) = doc.group(&text) else {
                    return Ok(Some(key!("Group not found.").into()));
                };
                if group_key(&child.name) == key
                    || doc
                        .group_descendants(&child.name)
                        .any(|g| group_key(&g.name) == key)
                {
                    return Ok(Some(
                        key!("A group cannot contain itself or an ancestor.").into(),
                    ));
                }
                let space = |name: &str| {
                    doc.group_entities(name)
                        .first()
                        .and_then(|&id| doc.object(id))
                        .map(|o| o.layout)
                };
                if space(&name) != space(&child.name) {
                    return Ok(Some(
                        key!("Group members must be in the same space.").into(),
                    ));
                }
                if !group
                    .children
                    .iter()
                    .any(|name| group_key(name) == group_key(&child.name))
                {
                    group.children.push(child.name.clone());
                }
            }
            "RemoveGroup" => group
                .children
                .retain(|child| group_key(child) != group_key(&text)),
            _ => {}
        }
        if groups != doc.groups() {
            tx.perform(SetGroups::new(groups));
        }
        Ok(note)
    })?;
    if let Some(error) = error {
        ed.say(error);
    }
    Ok(())
}
