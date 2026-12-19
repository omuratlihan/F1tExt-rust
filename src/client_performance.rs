use crate::lcu::{Lcu, Result};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io::Write, os::windows::fs::OpenOptionsExt, path::Path};

const SETTINGS: &str = "/lol-settings/v2/local/lol-user-experience";
const PHASE: &str = "/lol-gameflow/v1/gameflow-phase";
const READY: &str = "/lol-settings/v2/ready";
const PLAYER: &str = "/lol-summoner/v1/current-summoner";
const KEYS: [&str; 3] = [
    "potatoModeEnabled",
    "motionEffectsDisabled",
    "abilityPreviewsDisabled",
];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Backup {
    version: u32,
    owner: String,
    schema_version: i64,
    original: BTreeMap<String, bool>,
}

fn settings(value: &Value) -> Result<(i64, BTreeMap<String, bool>)> {
    let schema = value["schemaVersion"]
        .as_i64()
        .filter(|v| i32::try_from(*v).is_ok())
        .ok_or("Client performance settings have no valid schema version")?;
    let mut data = BTreeMap::new();
    for key in KEYS {
        data.insert(
            key.into(),
            value["data"][key].as_bool().ok_or_else(|| {
                format!("Client does not expose a boolean {key}; nothing changed")
            })?,
        );
    }
    Ok((schema, data))
}

fn check_phase(lcu: &mut Lcu, generation: u64) -> Result<()> {
    if !matches!(lcu.get(generation, PHASE)?.as_str(), Some("None" | "Lobby")) {
        return Err("Apply client performance settings outside a queue or game".into());
    }
    Ok(())
}

fn owner(lcu: &mut Lcu, generation: u64) -> Result<String> {
    lcu.get(generation, PLAYER)?["puuid"]
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "Current account unavailable; nothing changed".into())
}

fn read_backup(path: &Path, owner: &str, schema: i64) -> Result<Option<Backup>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Could not read performance backup: {error}")),
    };
    let backup: Backup = serde_json::from_slice(&bytes)
        .map_err(|_| "Invalid performance backup; existing file preserved")?;
    if backup.version != 1
        || backup.original.is_empty()
        || backup
            .original
            .keys()
            .any(|key| !KEYS.contains(&key.as_str()))
    {
        return Err("Unsupported performance backup; existing file preserved".into());
    }
    if backup.owner != owner {
        return Err(
            "Performance backup belongs to another account; existing file preserved".into(),
        );
    }
    if backup.schema_version != schema {
        return Err("Client settings schema changed; performance backup needs review".into());
    }
    Ok(Some(backup))
}

fn save_backup(path: &Path, backup: &Backup) -> Result<()> {
    let bytes =
        serde_json::to_vec_pretty(backup).map_err(|_| "Could not encode performance backup")?;
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp).map_err(|_| "Could not create performance backup")?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| "Could not write performance backup; nothing changed")?;
    drop(file);
    fs::rename(tmp, path)
        .map_err(|_| "Could not replace performance backup; nothing changed".into())
}

pub fn run(lcu: &mut Lcu, generation: u64, restore: bool) -> Result<String> {
    let base = std::env::var_os("APPDATA").ok_or("APPDATA unavailable")?;
    let path = std::path::PathBuf::from(base).join("F1tExt/client_performance_backup.JSON");
    run_at(lcu, generation, restore, &path)
}

fn run_at(lcu: &mut Lcu, generation: u64, restore: bool, path: &Path) -> Result<String> {
    fs::create_dir_all(path.parent().ok_or("Invalid performance backup path")?)
        .map_err(|_| "Could not create performance backup directory")?;
    // The OS releases this exclusive handle on exit, including a crash. Multiple F1t
    // instances must not replace or remove each other's backup during an API write.
    let _lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(path.with_extension("lock"))
        .map_err(
            |_| "Another F1t instance is using the performance backup, or it is inaccessible",
        )?;
    check_phase(lcu, generation)?;
    if lcu.get(generation, READY)? != true {
        return Err("Client settings are not ready; retry shortly".into());
    }
    let (schema, current) = settings(&lcu.get(generation, SETTINGS)?)?;
    let account = owner(lcu, generation)?;
    let saved = read_backup(path, &account, schema)?;
    if restore && saved.is_none() {
        return Err("No client performance backup found; nothing to restore".into());
    }
    let mut backup = saved.unwrap_or(Backup {
        version: 1,
        owner: account.clone(),
        schema_version: schema,
        original: BTreeMap::new(),
    });
    let targets: BTreeMap<String, bool> = if restore {
        backup.original.clone()
    } else {
        KEYS.into_iter().map(|key| (key.into(), true)).collect()
    };
    let changes: BTreeMap<_, _> = targets
        .into_iter()
        .filter(|(key, value)| current.get(key) != Some(value))
        .collect();
    if !changes.is_empty() {
        if !restore {
            for key in changes.keys() {
                backup.original.entry(key.clone()).or_insert(current[key]);
            }
            save_backup(path, &backup)?;
        }
        check_phase(lcu, generation)?;
        if owner(lcu, generation)? != account {
            return Err("Account changed; no performance request sent; backup retained".into());
        }
        let response = lcu.request(
            generation,
            Method::PATCH,
            SETTINGS,
            Some(&json!({"schemaVersion":schema,"data":changes})),
        );
        // A timeout can follow an accepted write. Read back before reporting the outcome;
        // never blindly resend or discard the recovery data after an uncertain result.
        let verified = lcu
            .get(generation, SETTINGS)
            .and_then(|value| settings(&value))
            .map_err(|error| {
                format!("Performance verification failed: {error}; backup retained")
            })?;
        let failed: Vec<_> = changes
            .iter()
            .filter(|(key, value)| verified.0 != schema || verified.1.get(*key) != Some(*value))
            .map(|(key, _)| key.as_str())
            .collect();
        if !failed.is_empty() {
            return Err(format!(
                "Client performance not fully applied: {}{}; backup retained",
                failed.join(", "),
                response
                    .err()
                    .map_or(String::new(), |error| format!(" ({error})"))
            ));
        }
    }
    if restore {
        fs::remove_file(path)
            .map_err(|_| "Client settings restored, but backup cleanup failed; retry Restore")?;
        Ok("Client performance settings restored and verified".into())
    } else if changes.is_empty() {
        Ok(
            "Client already optimized: low spec ON, motion effects OFF, ability previews OFF"
                .into(),
        )
    } else {
        Ok(format!(
            "Client performance applied and verified ({} settings).\nLow spec ON, motion effects OFF, ability previews OFF.\nRestore is available.",
            changes.len()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lcu::MockRequest;

    struct Folder(crate::test_dir::TestDir);
    impl Folder {
        fn new() -> Self {
            Self(crate::test_dir::TestDir::new())
        }
        fn path(&self) -> std::path::PathBuf {
            self.0.join("backup.json")
        }
    }
    fn step(
        method: Method,
        endpoint: &'static str,
        body: Option<Value>,
        result: Result<Value>,
    ) -> MockRequest {
        MockRequest {
            method,
            endpoint,
            body,
            result,
        }
    }
    fn get(endpoint: &'static str, value: Value) -> MockRequest {
        step(Method::GET, endpoint, None, Ok(value))
    }
    fn state(value: bool) -> Value {
        json!({"schemaVersion":3,"data":{
            "potatoModeEnabled":value,"motionEffectsDisabled":value,
            "abilityPreviewsDisabled":value,"closeLeagueClientDuringGame":false,
            "unrelatedSetting":"keep"}})
    }
    fn reads(current: Value) -> Vec<MockRequest> {
        vec![
            get(PHASE, json!("None")),
            get(READY, json!(true)),
            get(SETTINGS, current),
            get(PLAYER, json!({"puuid":"account-a"})),
        ]
    }
    fn write(value: bool, result: Result<Value>, verified: Value) -> Vec<MockRequest> {
        vec![
            get(PHASE, json!("Lobby")),
            get(PLAYER, json!({"puuid":"account-a"})),
            step(
                Method::PATCH,
                SETTINGS,
                Some(json!({"schemaVersion":3,"data":{
                "potatoModeEnabled":value,"motionEffectsDisabled":value,"abilityPreviewsDisabled":value}})),
                result,
            ),
            get(SETTINGS, verified),
        ]
    }

    #[test]
    fn in_progress_backup_is_exclusive_until_verification_finishes() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        let folder = crate::test_dir::TestDir::new();
        let backup = folder.join("fresh/backup.json");
        assert!(!backup.parent().unwrap().exists());
        let mut steps = reads(state(false));
        steps.extend(write(true, Ok(Value::Null), state(true)));
        let mut client = Lcu::mocked(steps);
        let path = backup.clone();
        let calls = Arc::new(AtomicUsize::new(0));
        let settings_calls = calls.clone();
        client.after_mock = Some(Box::new(move |endpoint| {
            if endpoint != SETTINGS {
                return;
            }
            if settings_calls.fetch_add(1, Ordering::Relaxed) > 0 {
                // Both PATCH and its verification GET must hold the same lock.
                let saved = fs::read(&path).unwrap();
                let mut other = Lcu::mocked([]);
                let error = run_at(&mut other, 1, true, &path).unwrap_err();
                assert!(error.contains("Another F1t instance"));
                assert_eq!(fs::read(&path).unwrap(), saved);
                other.assert_mock_complete();
            }
        }));
        run_at(&mut client, 1, false, &backup).unwrap();
        client.assert_mock_complete();
        assert_eq!(calls.load(Ordering::Relaxed), 3);
        let mut next = Lcu::mocked(reads(state(true)));
        run_at(&mut next, 1, false, &backup).unwrap();
        next.assert_mock_complete();
    }

    #[test]
    fn failed_backup_replacement_preserves_original_and_releases_lock() {
        let folder = Folder::new();
        let path = folder.path();
        let saved = serde_json::to_vec(&Backup {
            version: 1,
            owner: "account-a".into(),
            schema_version: 3,
            original: BTreeMap::from([("potatoModeEnabled".into(), false)]),
        })
        .unwrap();
        fs::write(&path, &saved).unwrap();
        fs::create_dir(path.with_extension("tmp")).unwrap();
        let mut client = Lcu::mocked(reads(state(false)));
        assert_eq!(
            run_at(&mut client, 1, false, &path).unwrap_err(),
            "Could not create performance backup"
        );
        client.assert_mock_complete();
        assert_eq!(fs::read(&path).unwrap(), saved);
        let mut next = Lcu::mocked(reads(state(true)));
        run_at(&mut next, 1, false, &path).unwrap();
        next.assert_mock_complete();
        assert_eq!(fs::read(path).unwrap(), saved);
    }

    #[test]
    fn optimized_client_needs_no_write_or_backup() {
        let folder = Folder::new();
        let mut client = Lcu::mocked(reads(state(true)));
        assert!(
            run_at(&mut client, 1, false, &folder.path())
                .unwrap()
                .contains("already optimized")
        );
        assert!(!folder.path().exists());
        client.assert_mock_complete();
    }

    #[test]
    fn apply_repeat_restore_preserves_original_backup_and_only_patches_client_flags() {
        let folder = Folder::new();
        let mut steps = reads(state(false));
        steps.extend(write(true, Ok(Value::Null), state(true)));
        let mut client = Lcu::mocked(steps);
        run_at(&mut client, 1, false, &folder.path()).unwrap();
        client.assert_mock_complete();
        let saved = fs::read(folder.path()).unwrap();
        let mut client = Lcu::mocked(reads(state(true)));
        run_at(&mut client, 1, false, &folder.path()).unwrap();
        client.assert_mock_complete();
        assert_eq!(fs::read(folder.path()).unwrap(), saved);
        let mut steps = reads(state(true));
        steps.extend(write(false, Ok(Value::Null), state(false)));
        let mut client = Lcu::mocked(steps);
        run_at(&mut client, 1, true, &folder.path()).unwrap();
        assert!(!folder.path().exists());
        client.assert_mock_complete();
    }

    #[test]
    fn uncertain_write_is_verified_and_partial_failure_keeps_recovery_data() {
        for partial in [false, true] {
            let folder = Folder::new();
            let mut verified = state(true);
            if partial {
                verified["data"]["motionEffectsDisabled"] = json!(false);
            }
            let mut steps = reads(state(false));
            steps.extend(write(
                true,
                Err("Client request timed out".into()),
                verified,
            ));
            let mut client = Lcu::mocked(steps);
            let result = run_at(&mut client, 1, false, &folder.path());
            if partial {
                assert!(result.unwrap_err().contains("motionEffectsDisabled"));
            } else {
                assert!(result.is_ok());
            }
            assert!(folder.path().is_file());
            client.assert_mock_complete();
        }
    }

    #[test]
    fn queue_and_account_changes_stop_mutations() {
        let folder = Folder::new();
        let mut client = Lcu::mocked([get(PHASE, json!("ChampSelect"))]);
        assert!(run_at(&mut client, 1, false, &folder.path()).is_err());
        client.assert_mock_complete();
        let mut steps = reads(state(false));
        steps.extend([
            get(PHASE, json!("None")),
            get(PLAYER, json!({"puuid":"account-b"})),
        ]);
        let mut client = Lcu::mocked(steps);
        assert!(
            run_at(&mut client, 1, false, &folder.path())
                .unwrap_err()
                .contains("Account changed")
        );
        client.assert_mock_complete();
        assert!(folder.path().is_file());
        let mut current = state(false);
        current["data"]["abilityPreviewsDisabled"] = Value::Null;
        let mut steps = reads(current);
        steps.pop();
        let mut client = Lcu::mocked(steps);
        assert!(run_at(&mut client, 1, false, &folder.path()).is_err());
        client.assert_mock_complete();
    }

    #[test]
    fn invalid_and_foreign_backups_are_preserved_without_a_patch() {
        let folder = Folder::new();
        fs::create_dir_all(&folder.0).unwrap();
        for bytes in [
            b"broken".to_vec(),
            serde_json::to_vec(&Backup {
                version: 1,
                owner: "other-account".into(),
                schema_version: 3,
                original: BTreeMap::from([("potatoModeEnabled".into(), false)]),
            })
            .unwrap(),
        ] {
            fs::write(folder.path(), &bytes).unwrap();
            let mut client = Lcu::mocked(reads(state(false)));
            assert!(run_at(&mut client, 1, false, &folder.path()).is_err());
            assert_eq!(fs::read(folder.path()).unwrap(), bytes);
            client.assert_mock_complete();
        }
    }
}
