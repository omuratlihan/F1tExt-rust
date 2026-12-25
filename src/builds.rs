use crate::lcu::{Lcu, Result};
use reqwest::Method;
use serde_json::Value;
use std::collections::HashSet;

const PAGES: &str = "/lol-perks/v1/pages";

#[derive(Clone, Default)]
pub struct Lists {
    pub account: u64,
    pub sets: Vec<(String, String)>,
    pub runes: Vec<(u64, String)>,
    pub builtin_runes: Vec<String>,
    pub notice: String,
}
pub enum Action {
    Refresh,
    DeleteSets(HashSet<String>),
    DeleteRunes(HashSet<u64>),
    DeleteImported(HashSet<String>, HashSet<u64>),
}

impl Action {
    pub fn deletion_counts(&self) -> (usize, usize) {
        match self {
            Self::DeleteSets(sets) => (sets.len(), 0),
            Self::DeleteRunes(runes) => (0, runes.len()),
            Self::DeleteImported(sets, runes) => (sets.len(), runes.len()),
            Self::Refresh => (0, 0),
        }
    }
}

pub fn imported_set(id: &str) -> bool {
    id.starts_with("F1tExt-")
}

pub fn imported_rune(name: &str) -> bool {
    name.starts_with("F1tExt ") || name.starts_with("F1t Rust ")
}

pub fn account(lcu: &mut Lcu, generation: u64) -> Result<u64> {
    let data = lcu.get(generation, "/lol-login/v1/session")?;
    data["summonerId"]
        .as_u64()
        .or_else(|| data["summonerId"].as_str()?.parse().ok())
        .filter(|id| *id > 0)
        .ok_or("No account connected".into())
}
pub fn endpoint(id: u64) -> String {
    format!("/lol-item-sets/v1/item-sets/{id}/sets")
}
fn remove_sets(data: &mut Value, selected: &HashSet<String>) -> Result<usize> {
    let sets = data["itemSets"]
        .as_array_mut()
        .ok_or("Invalid item-set collection")?;
    let previous = sets.len();
    sets.retain(|set| {
        !set["uid"]
            .as_str()
            .is_some_and(|uid| selected.contains(uid))
    });
    Ok(previous - sets.len())
}
fn allowed_pages(data: &Value) -> Result<impl Iterator<Item = (u64, &str)>> {
    Ok(data
        .as_array()
        .ok_or("Invalid rune page list")?
        .iter()
        .filter_map(|p| {
            if p["isDeletable"].as_bool() != Some(true) {
                return None;
            }
            let id = p["id"]
                .as_u64()
                .or_else(|| p["id"].as_str()?.parse().ok())?;
            (id > 0).then(|| (id, p["name"].as_str().unwrap_or("-")))
        }))
}
pub fn run(lcu: &mut Lcu, generation: u64, lists: &mut Lists, action: Action) -> Result<()> {
    let id = account(lcu, generation)?;
    if !matches!(action, Action::Refresh) && lists.account != id {
        return Err("Account changed; refresh the build lists first".into());
    }
    let path = endpoint(id);
    let (sets, runes, imported) = match action {
        Action::Refresh => (None, None, false),
        Action::DeleteSets(sets) => (Some(sets), None, false),
        Action::DeleteRunes(runes) => (None, Some(runes), false),
        Action::DeleteImported(sets, runes) => (Some(sets), Some(runes), true),
    };
    let mut notices = Vec::new();
    lists.notice.clear();
    if let Some(mut selected) = sets {
        if imported {
            selected.retain(|id| imported_set(id));
        }
        let mut data = lcu.get(generation, &path)?;
        let count = remove_sets(&mut data, &selected)?;
        if count > 0 {
            lcu.request(generation, Method::PUT, &path, Some(&data))?;
        }
        notices.push(if count == 0 {
            "No matching item sets".into()
        } else {
            format!("Item-set removal acknowledged for {count} sets")
        });
        lists.notice = notices.join(" | ");
    }
    if let Some(selected) = runes {
        let pages = lcu.get(generation, PAGES)?;
        let mut acknowledged = 0;
        let mut attempted = HashSet::new();
        let mut uncertain = None;
        for (id, name) in allowed_pages(&pages)?
            .filter(|(id, name)| selected.contains(id) && (!imported || imported_rune(name)))
        {
            if !lists
                .runes
                .iter()
                .any(|(original, label)| *original == id && label == name)
                || !attempted.insert(id)
            {
                continue;
            }
            match lcu.request(generation, Method::DELETE, &format!("{PAGES}/{id}"), None) {
                Ok(_) => acknowledged += 1,
                Err(error) => {
                    // Never repeat an uncertain delete or continue the batch
                    // on a changed account or lost connection.
                    uncertain = Some(error);
                    break;
                }
            }
        }
        notices.push(format!(
            "Rune page removals acknowledged: {acknowledged}/{} requested. Built-in pages kept.",
            selected.len()
        ));
        if let Some(error) = uncertain {
            notices.push(format!(
                "Batch stopped. Removal unconfirmed. Check the client before retrying. {error}"
            ));
        } else if attempted.len() != selected.len() {
            notices.push("Changed or unavailable pages were skipped.".into());
        }
    }
    // Keep the action status even if a follow-up read fails.
    lists.notice = notices.join(" | ");
    let sets = lcu.get(generation, &path)?;
    let pages = lcu.get(generation, PAGES)?;
    // Publish the refreshed lists together, never partially after a malformed reply.
    let refreshed_sets = sets["itemSets"]
        .as_array()
        .ok_or("Invalid item-set collection")?
        .iter()
        .filter_map(|s| {
            Some((
                s["uid"].as_str()?.to_owned(),
                s["title"].as_str().unwrap_or("-").to_owned(),
            ))
        })
        .collect();
    let refreshed_runes = allowed_pages(&pages)?
        .map(|(id, name)| (id, name.to_owned()))
        .collect();
    lists.sets = refreshed_sets;
    lists.runes = refreshed_runes;
    lists.builtin_runes = pages
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["isDeletable"] != true)
        .filter_map(|row| row["name"].as_str().map(str::to_owned))
        .collect();
    lists.account = id;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn unknown_rune_removal_stops_the_batch_and_keeps_the_last_complete_lists() {
        use crate::lcu::MockRequest;
        let get = |endpoint, value| MockRequest {
            method: Method::GET,
            endpoint,
            body: None,
            result: Ok(value),
        };
        let mut lcu = Lcu::mocked([
            get("/lol-login/v1/session", json!({"summonerId":7})),
            get(
                PAGES,
                json!([
                    {"id":1,"name":"Built in","isDeletable":false},
                    {"id":2,"name":"Personal","isDeletable":true},
                    {"id":2,"name":"Personal","isDeletable":true},
                    {"id":3,"name":"Other","isDeletable":true}
                ]),
            ),
            MockRequest {
                method: Method::DELETE,
                endpoint: "/lol-perks/v1/pages/2",
                body: None,
                result: Err("Client request timed out".into()),
            },
            get("/lol-item-sets/v1/item-sets/7/sets", json!({"itemSets":[]})),
            get(PAGES, json!({})),
        ]);
        let mut lists = Lists {
            account: 7,
            sets: vec![("first".into(), "Set".into())],
            runes: vec![(2, "Personal".into()), (3, "Other".into())],
            ..Lists::default()
        };
        let job = Action::DeleteRunes(HashSet::from([2, 3]));
        assert_eq!(
            run(&mut lcu, 1, &mut lists, job).unwrap_err(),
            "Invalid rune page list"
        );
        assert!(lists.notice.contains("acknowledged: 0/2") && lists.notice.contains("unconfirmed"));
        assert_eq!((lists.sets.len(), lists.runes.len()), (1, 2));
        lcu.assert_mock_complete();
    }

    #[test]
    fn keeps_personal_sets_and_builtin_pages_when_not_selected() {
        let mut v = json!({"itemSets":[{"uid":"personal"},{"uid":"generated"}],"timestamp":19});
        assert_eq!(
            remove_sets(&mut v, &HashSet::from(["generated".to_owned()])).unwrap(),
            1
        );
        assert_eq!(v, json!({"itemSets":[{"uid":"personal"}],"timestamp":19}));
        let pages = json!([{"id":1,"name":"Built-in","isDeletable":false},{"id":"2","name":"Personal","isDeletable":true}]);
        assert_eq!(
            allowed_pages(&pages).unwrap().collect::<Vec<_>>(),
            [(2, "Personal")]
        );
    }
}
