//! Group commands work on membership records, leaving object geometry alone.

mod edit;
pub(crate) mod registry;

pub use edit::{group_edit, group_manager};

use std::collections::HashSet;

use loricad_commands::{Answer, Cancelled, Editor, Options, SetGroups, Wording};
use loricad_core::{group_key, EntityId, ObjectGroup};
use loricad_ui::key;

pub fn group(ed: &mut Editor) -> Result<(), Cancelled> {
    let mut name = None;
    let mut description = String::new();
    let mut ids = ed.pickset().to_vec();
    while ids.is_empty() {
        let options = Options::new(key!("Select objects to group"))
            .keyword("Name", "N")
            .keyword("Description", "D");
        match ed.ask_selection_option(options)? {
            Answer::Value(selection) => ids = selection,
            Answer::Keyword(option) if option == "Name" => {
                name = Some(ed.get_string(key!("Enter a group name"))?);
            }
            Answer::Keyword(_) => description = description_prompt(ed)?,
            Answer::Enter => return Ok(()),
        }
    }
    create(ed, name, description, ids)
}

pub fn named_group(ed: &mut Editor) -> Result<(), Cancelled> {
    let name = ed.ask_string(key!(
        "Enter a group name or press Enter for an unnamed group"
    ))?;
    let name = match name {
        Answer::Value(name) => Some(name),
        _ => None,
    };
    let description = description_prompt(ed)?;
    let ids = ed.pickset_or_select(key!("Select objects to group"))?;
    create(ed, name, description, ids)
}

pub(super) fn description_prompt(ed: &Editor) -> Result<String, Cancelled> {
    match ed.ask_string(key!("Enter a group description"))? {
        Answer::Value(value) => Ok(value),
        _ => Ok(String::new()),
    }
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && !name.starts_with('*')
        && !name
            .chars()
            .any(|c| c.is_control() || "<>/\\\":;?*|=,".contains(c))
}

fn create(
    ed: &mut Editor,
    name: Option<String>,
    description: String,
    ids: Vec<EntityId>,
) -> Result<(), Cancelled> {
    let error = ed.transaction("Group", move |tx| {
        let doc = tx.document();
        let unnamed = name.is_none();
        let name = match name {
            Some(name) if valid_name(name.trim()) && doc.group(&name).is_none() => name,
            Some(_) => {
                return Ok(Some(
                    key!("Invalid group name or a group with that name already exists.").into(),
                ))
            }
            None => (1..)
                .map(|n| format!("*A{n}"))
                .find(|name| doc.group(name).is_none())
                .ok_or(Cancelled)?,
        };
        let children = doc.whole_groups(&ids);
        let nested: HashSet<_> = children
            .iter()
            .flat_map(|g| doc.group_entities(&g.name))
            .collect();
        let mut group = ObjectGroup::new(name, unnamed);
        group.description = description;
        group.children = children.iter().map(|g| g.name.clone()).collect();
        group.entities = ids.into_iter().filter(|id| !nested.contains(id)).collect();
        let said = Wording::new(
            key!("Group %{name} created with %{objects}."),
            &[("name", &group.name)],
        )
        .part(
            "objects",
            crate::text::objects(group.entities.len() + nested.len()),
        );
        let mut groups = doc.groups().to_vec();
        groups.push(group);
        tx.perform(SetGroups::new(groups));
        Ok(Some(said))
    })?;
    if let Some(error) = error {
        ed.say(error);
    }
    Ok(())
}

pub fn ungroup(ed: &mut Editor) -> Result<(), Cancelled> {
    let mut ids = ed.pickset().to_vec();
    if ids.is_empty() {
        match ed.ask_object(
            Options::new(key!("Select a group"))
                .keyword("Name", "N")
                .keyword("All", "ALL"),
        )? {
            Answer::Value(object) => ids.push(object.id),
            Answer::Keyword(option) if option == "All" => {
                return ed.transaction("Ungroup all", |tx| {
                    if !tx.document().groups().is_empty() {
                        tx.perform(SetGroups::new(Vec::new()));
                    }
                    Ok(())
                });
            }
            Answer::Keyword(_) => {
                let name = read_name(ed)?;
                return dissolve(ed, vec![name]);
            }
            Answer::Enter => return Ok(()),
        }
    }
    let (roots, candidates) = ed.read(move |doc| {
        let candidates = doc.groups_containing(&ids);
        let roots: Vec<_> = doc
            .outer_groups(candidates.clone())
            .iter()
            .map(|g| g.name.clone())
            .collect();
        let mut names = roots.clone();
        names.extend(
            candidates
                .into_iter()
                .map(|g| g.name.clone())
                .filter(|name| !roots.contains(name)),
        );
        (roots, names)
    })?;
    match candidates.len() {
        0 => ed.say(key!("The selection contains no group.")),
        1 => return dissolve(ed, roots),
        _ => {
            let mut index = 0;
            loop {
                ed.say(format!("Group {}", candidates[index]));
                let options = Options::new(key!("Choose the group to ungroup"))
                    .keyword("Accept", "A")
                    .keyword("Next", "N")
                    .keyword("AllSelected", "S")
                    .default("Accept".to_owned());
                match ed.get_keyword(options)?.as_str() {
                    "Next" => index = (index + 1) % candidates.len(),
                    "AllSelected" => return dissolve(ed, roots),
                    _ => return dissolve(ed, vec![candidates[index].clone()]),
                }
            }
        }
    }
    Ok(())
}

pub(super) fn read_name(ed: &Editor) -> Result<String, Cancelled> {
    loop {
        let name = ed.get_string(key!("Enter a group name or ? to list groups"))?;
        if name != "?" {
            return Ok(name);
        }
        list(ed)?;
    }
}

pub(super) fn list(ed: &Editor) -> Result<(), Cancelled> {
    let groups = ed.read(|doc| {
        doc.groups()
            .iter()
            .map(|g| {
                format!(
                    "{}  [{}]  {}",
                    g.name,
                    doc.group_entities(&g.name).len(),
                    g.description
                )
            })
            .collect::<Vec<_>>()
    })?;
    for row in groups {
        ed.say(row);
    }
    Ok(())
}

pub(super) fn dissolve(ed: &mut Editor, names: Vec<String>) -> Result<(), Cancelled> {
    let found = ed.transaction("Ungroup", move |tx| {
        let mut groups = tx.document().groups().to_vec();
        let mut changed = false;
        for name in names {
            let key = group_key(&name);
            let Some(index) = groups.iter().position(|g| group_key(&g.name) == key) else {
                continue;
            };
            let removed = groups.remove(index);
            changed = true;
            for group in &mut groups {
                if let Some(i) = group
                    .children
                    .iter()
                    .position(|child| group_key(child) == key)
                {
                    group
                        .children
                        .splice(i..=i, removed.children.iter().cloned());
                    group.entities.extend(removed.entities.iter().copied());
                }
            }
        }
        if changed {
            tx.perform(SetGroups::new(groups));
        }
        Ok(changed)
    })?;
    if !found {
        ed.say(key!("Group not found."));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
