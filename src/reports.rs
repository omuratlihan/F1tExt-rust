use crate::lcu::{Lcu, Result};
use crate::stats::Participant;
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const REPORT: &str = "/lol-player-report-sender/v1/match-history-reports";
const CATEGORY: &str = "INTENTIONAL_FEEDING";

#[derive(Clone, Default)]
pub struct Candidate {
    pub puuid: String,
    pub name: String,
    pub champion: String,
    pub lane: String,
    pub kda: String,
    pub kda_ratio: f64,
    pub observations: Vec<String>,
    pub sent: bool,
    pub unconfirmed: bool,
    pub(crate) obfuscated_puuid: String,
}

#[derive(Clone, Default)]
pub struct Model {
    pub game_id: u64,
    pub candidates: Vec<Candidate>,
    pub notice: String,
}

pub enum Action {
    Load(u64),
    Send { game_id: u64, selected: Vec<String> },
    RefreshReported(u64),
}

fn number(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .unwrap_or(0)
}

fn analyze(
    game: &Value,
    game_id: u64,
    own_puuid: &str,
    names: &HashMap<u64, String>,
) -> Result<Model> {
    if game_id == 0 || number(&game["gameId"]) != game_id {
        return Err("Match details do not match the completed game".into());
    }
    let mut model = Model {
        game_id,
        ..Model::default()
    };
    let duration = number(&game["gameDuration"]);
    let queue = number(&game["queueId"]);
    if number(&game["mapId"]) != 11 || !matches!(queue, 400 | 420 | 430 | 440 | 490 | 700) {
        model.notice = "Report review skips this game mode".into();
        return Ok(model);
    }
    let raw = game["participants"]
        .as_array()
        .ok_or("Match participants are not available yet")?;
    if duration < 12 * 60
        || raw
            .iter()
            .any(|row| row["stats"]["gameEndedInEarlySurrender"] == true)
    {
        model.notice = "Report review skips short games and remakes".into();
        return Ok(model);
    }
    let players = crate::stats::participants(game, names)?;
    let own_team = players
        .iter()
        .find(|player| !own_puuid.is_empty() && player.person.puuid == own_puuid)
        .map(|player| player.team)
        .filter(|team| matches!(team, 100 | 200))
        .ok_or("Your team could not be identified in the completed game")?;
    if players
        .iter()
        .filter(|player| player.team == own_team)
        .count()
        != 5
    {
        model.notice = "Report review needs a complete five-player team".into();
        return Ok(model);
    }
    let totals = players
        .iter()
        .filter(|player| player.team == own_team)
        .fold((0, 0, 0), |(kills, damage, gold), player| {
            (
                kills + player.kills,
                damage + player.damage,
                gold + player.gold,
            )
        });
    for (player, raw_player) in players.iter().zip(raw) {
        if player.team != own_team
            || player.person.puuid.is_empty()
            || player.person.puuid == own_puuid
            || player.lane.is_empty()
        {
            continue;
        }
        let observations = observations(player, duration, totals);
        if observations.is_empty() {
            continue;
        }
        let identity = game["participantIdentities"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|identity| {
                number(&identity["participantId"]) == number(&raw_player["participantId"])
            });
        let obfuscated_puuid = raw_player["obfuscatedPuuid"]
            .as_str()
            .or_else(|| {
                identity.and_then(|identity| identity["player"]["obfuscatedPuuid"].as_str())
            })
            .unwrap_or_default()
            .to_owned();
        model.candidates.push(Candidate {
            puuid: player.person.puuid.clone(),
            name: player.person.name.clone(),
            champion: player.champion.clone(),
            lane: player.lane.into(),
            kda: player.kda.clone(),
            kda_ratio: (player.kills + player.assists) as f64 / player.deaths as f64,
            observations,
            obfuscated_puuid,
            ..Candidate::default()
        });
    }
    model.notice = if model.candidates.is_empty() {
        "No review candidates matched the conservative stat filters".into()
    } else {
        "Review observations before reporting. Low stats do not establish intentional feeding."
            .into()
    };
    Ok(model)
}

fn observations(player: &Participant, duration: u64, totals: (u64, u64, u64)) -> Vec<String> {
    let (team_kills, team_damage, team_gold) = totals;
    if player.deaths < 8 || duration == 0 || team_kills == 0 {
        return Vec::new();
    }
    let minutes = duration as f64 / 60.;
    let ratio = (player.kills + player.assists) as f64 / player.deaths as f64;
    let deaths_per_minute = player.deaths as f64 / minutes;
    let participation = (player.kills + player.assists) as f64 / team_kills as f64;
    if ratio >= 0.75 || deaths_per_minute < 0.35 || participation > 0.2 {
        return Vec::new();
    }
    // These are conservative review hints. Neither these filters nor the scoreline determine intent.
    let role_observations = if player.lane == "support" {
        let vision_per_minute = player.vision as f64 / minutes;
        if vision_per_minute >= 0.4 {
            return Vec::new();
        }
        vec![format!("Vision score {:.1}/min", vision_per_minute)]
    } else {
        if team_damage == 0 || team_gold == 0 {
            return Vec::new();
        }
        let damage_share = player.damage as f64 / team_damage as f64;
        let gold_share = player.gold as f64 / team_gold as f64;
        if damage_share >= 0.1 || gold_share >= 0.14 {
            return Vec::new();
        }
        vec![format!(
            "{:.0}% of team champion damage, {:.0}% of team gold",
            damage_share * 100.,
            gold_share * 100.
        )]
    };
    let mut observations = vec![
        format!(
            "KDA {ratio:.2}; {:.0}% kill participation",
            participation * 100.
        ),
        format!(
            "{} deaths in {:.0} minutes ({deaths_per_minute:.2}/min)",
            player.deaths, minutes
        ),
    ];
    observations.extend(role_observations);
    observations
}

fn refresh_reported(lcu: &mut Lcu, generation: u64, model: &mut Model) -> Result<()> {
    let value = lcu.get(
        generation,
        &format!(
            "/lol-player-report-sender/v1/reported-players/gameId/{}",
            model.game_id
        ),
    )?;
    let reported = value
        .as_array()
        .filter(|rows| rows.iter().all(Value::is_string))
        .ok_or("Could not verify the client's reported-player list")?;
    for candidate in &mut model.candidates {
        if reported.iter().any(|id| {
            id.as_str().is_some_and(|id| {
                id == candidate.puuid
                    || (!candidate.obfuscated_puuid.is_empty() && id == candidate.obfuscated_puuid)
            })
        }) {
            candidate.sent = true;
            candidate.unconfirmed = false;
        }
    }
    Ok(())
}

pub fn run(
    lcu: &mut Lcu,
    model: &mut Model,
    generation: u64,
    action: Action,
    own_puuid: &str,
    names: &HashMap<u64, String>,
) -> Result<()> {
    let result = match action {
        Action::Load(game_id) => {
            if model.game_id == game_id && game_id != 0 {
                return Ok(());
            }
            let payload = lcu.get(
                generation,
                &format!("/lol-match-history/v1/games/{game_id}"),
            )?;
            *model = analyze(&payload, game_id, own_puuid, names)?;
            Ok(())
        }
        Action::RefreshReported(game_id) => {
            if game_id == 0 || game_id != model.game_id {
                return Err("The report review no longer matches this game".into());
            }
            refresh_reported(lcu, generation, model)?;
            model.notice = if model
                .candidates
                .iter()
                .any(|candidate| candidate.unconfirmed)
            {
                "Some sends remain unconfirmed. They will not be sent again during this session."
                    .into()
            } else {
                "Report status refreshed".into()
            };
            Ok(())
        }
        Action::Send { game_id, selected } => send(lcu, generation, model, game_id, selected),
    };
    if let Err(error) = &result {
        model.notice.clone_from(error);
    }
    result
}

fn send(
    lcu: &mut Lcu,
    generation: u64,
    model: &mut Model,
    game_id: u64,
    selected: Vec<String>,
) -> Result<()> {
    if game_id == 0 || game_id != model.game_id {
        return Err("The report review no longer matches this game".into());
    }
    if selected.is_empty() {
        return Err("Select a player after reviewing the observations".into());
    }
    let mut unique = HashSet::new();
    let mut indexes = Vec::new();
    for puuid in selected {
        let index = model
            .candidates
            .iter()
            .position(|candidate| candidate.puuid == puuid)
            .ok_or("Selected player is no longer in this game's review")?;
        if unique.insert(puuid) {
            indexes.push(index);
        }
    }
    if indexes.iter().all(|&index| model.candidates[index].sent) {
        model.notice = "Selected players have already been reported".into();
        return Ok(());
    }
    refresh_reported(lcu, generation, model)?;
    if indexes
        .iter()
        .any(|&index| model.candidates[index].unconfirmed)
    {
        return Err("A previous report is still unconfirmed. Refresh status; this session will not resend it.".into());
    }
    let mut sent = 0;
    for index in indexes {
        let candidate = &mut model.candidates[index];
        if candidate.sent {
            continue;
        }
        let body = json!({
            "offenderPuuid": candidate.puuid,
            "obfuscatedOffenderPuuid": candidate.obfuscated_puuid,
            "categories": [CATEGORY],
            "gameId": game_id,
            "comment": "",
        });
        candidate.unconfirmed = true;
        if let Err(error) = lcu.request(generation, Method::POST, REPORT, Some(&body)) {
            return Err(format!(
                "Sent {sent} reports; the send for {} is unconfirmed: {error}. Refresh status before continuing.",
                candidate.name
            ));
        }
        candidate.sent = true;
        candidate.unconfirmed = false;
        sent += 1;
    }
    model.notice = if sent == 0 {
        "Selected players have already been reported".into()
    } else {
        format!("Sent {sent} selected reports")
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lcu::MockRequest;

    fn game() -> Value {
        let mut participants = Vec::new();
        let mut identities = Vec::new();
        for (id, lane, role) in [
            (1, "TOP", "SOLO"),
            (2, "JUNGLE", "NONE"),
            (3, "MIDDLE", "SOLO"),
            (4, "BOTTOM", "DUO_CARRY"),
            (5, "BOTTOM", "DUO_SUPPORT"),
        ] {
            participants.push(json!({
                "participantId":id, "teamId":100, "championId":103,
                "timeline":{"lane":lane,"role":role}, "spell1Id":if id==2 {11} else {4},
                "stats":{"kills":5,"deaths":3,"assists":10,"totalDamageDealtToChampions":20000,"goldEarned":10000,"visionScore":20}
            }));
            identities.push(json!({"participantId":id,"player":{"puuid":format!("p{id}"),"gameName":format!("Player{id}"),"tagLine":"TEST"}}));
        }
        // A deliberately low contribution score is only a review candidate.
        participants[2]["stats"] = json!({"kills":0,"deaths":12,"assists":1,"totalDamageDealtToChampions":1000,"goldEarned":2000,"visionScore":2});
        for index in 0..5 {
            let mut enemy = participants[index].clone();
            let id = index + 6;
            enemy["participantId"] = json!(id);
            enemy["teamId"] = json!(200);
            participants.push(enemy);
            identities.push(json!({"participantId":id,"player":{"puuid":format!("p{id}"),"gameName":format!("Enemy{id}"),"tagLine":"TEST"}}));
        }
        json!({"gameId":42,"mapId":11,"queueId":440,"gameDuration":1500,"participants":participants,"participantIdentities":identities})
    }

    fn get(endpoint: &'static str, value: Value) -> MockRequest {
        MockRequest {
            method: Method::GET,
            endpoint,
            body: None,
            result: Ok(value),
        }
    }

    #[test]
    fn review_excludes_self_enemies_short_games_and_unknown_roles() {
        let names = HashMap::new();
        let mut payload = game();
        let review = analyze(&payload, 42, "p1", &names).unwrap();
        assert_eq!(review.candidates.len(), 1);
        assert_eq!(review.candidates[0].puuid, "p3");
        assert!(!review.candidates[0].sent);
        assert!(!review.candidates[0].unconfirmed);
        assert!(
            analyze(&payload, 42, "p3", &names)
                .unwrap()
                .candidates
                .is_empty()
        );
        payload["participants"][2]["timeline"]["lane"] = json!("TOP");
        assert!(
            analyze(&payload, 42, "p1", &names)
                .unwrap()
                .candidates
                .is_empty()
        );
        payload = game();
        payload["participants"][2]["teamId"] = json!(200);
        assert!(
            analyze(&payload, 42, "p1", &names)
                .unwrap()
                .candidates
                .is_empty()
        );
        payload = game();
        payload["gameDuration"] = json!(600);
        assert!(
            analyze(&payload, 42, "p1", &names)
                .unwrap()
                .candidates
                .is_empty()
        );
        payload["gameDuration"] = json!(1500);
        payload["queueId"] = json!(450);
        assert!(
            analyze(&payload, 42, "p1", &names)
                .unwrap()
                .candidates
                .is_empty()
        );
        assert!(analyze(&payload, 43, "p1", &names).is_err());
    }

    #[test]
    fn support_assists_and_vision_protect_low_kill_scorelines() {
        let mut payload = game();
        payload["participants"][2]["stats"]["deaths"] = json!(3);
        payload["participants"][4]["stats"] =
            json!({"kills":0,"deaths":6,"assists":18,"visionScore":40});
        assert!(
            analyze(&payload, 42, "p1", &HashMap::new())
                .unwrap()
                .candidates
                .is_empty()
        );
        payload["participants"][4]["stats"] =
            json!({"kills":0,"deaths":12,"assists":1,"visionScore":40});
        assert!(
            analyze(&payload, 42, "p1", &HashMap::new())
                .unwrap()
                .candidates
                .is_empty()
        );
        payload["participants"][4]["stats"]["visionScore"] = json!(2);
        let review = analyze(&payload, 42, "p1", &HashMap::new()).unwrap();
        assert_eq!(review.candidates.len(), 1);
        assert_eq!(review.candidates[0].lane, "support");
    }

    #[test]
    fn manual_send_deduplicates_server_records_and_never_blindly_retries_a_timeout() {
        let mut model = Model {
            game_id: 42,
            candidates: vec![
                Candidate {
                    puuid: "a".into(),
                    name: "First".into(),
                    ..Candidate::default()
                },
                Candidate {
                    puuid: "b".into(),
                    name: "Second".into(),
                    ..Candidate::default()
                },
            ],
            ..Model::default()
        };
        let mut lcu = Lcu::mocked([
            get(
                "/lol-player-report-sender/v1/reported-players/gameId/42",
                json!(["a"]),
            ),
            MockRequest {
                method: Method::POST,
                endpoint: REPORT,
                body: Some(
                    json!({"offenderPuuid":"b","obfuscatedOffenderPuuid":"","categories":[CATEGORY],"gameId":42,"comment":""}),
                ),
                result: Err("Client request timed out".into()),
            },
            get(
                "/lol-player-report-sender/v1/reported-players/gameId/42",
                json!(["a"]),
            ),
            get(
                "/lol-player-report-sender/v1/reported-players/gameId/42",
                json!(["a", "b"]),
            ),
        ]);
        let selected = vec!["a".into(), "a".into(), "b".into()];
        assert!(send(&mut lcu, 1, &mut model, 42, selected.clone()).is_err());
        assert!(model.candidates[0].sent);
        assert!(model.candidates[1].unconfirmed);
        assert!(send(&mut lcu, 1, &mut model, 42, selected).is_err());
        refresh_reported(&mut lcu, 1, &mut model).unwrap();
        assert!(model.candidates[1].sent);
        assert!(!model.candidates[1].unconfirmed);
        send(&mut lcu, 1, &mut model, 42, vec!["a".into(), "b".into()]).unwrap();
        lcu.assert_mock_complete();
    }

    #[test]
    fn a_partial_failure_keeps_successful_sends_and_rejects_stale_selections() {
        let mut model = Model {
            game_id: 42,
            candidates: vec![
                Candidate {
                    puuid: "a".into(),
                    ..Candidate::default()
                },
                Candidate {
                    puuid: "b".into(),
                    ..Candidate::default()
                },
            ],
            ..Model::default()
        };
        let post = |puuid, result| MockRequest {
            method: Method::POST,
            endpoint: REPORT,
            body: Some(
                json!({"offenderPuuid":puuid,"obfuscatedOffenderPuuid":"","categories":[CATEGORY],"gameId":42,"comment":""}),
            ),
            result,
        };
        let mut lcu = Lcu::mocked([
            get(
                "/lol-player-report-sender/v1/reported-players/gameId/42",
                json!([]),
            ),
            post("a", Ok(Value::Null)),
            post("b", Err("Closed ballot".into())),
        ]);
        assert!(send(&mut lcu, 1, &mut model, 41, vec!["a".into()]).is_err());
        assert!(
            send(
                &mut lcu,
                1,
                &mut model,
                42,
                vec!["a".into(), "unknown".into()]
            )
            .is_err()
        );
        assert!(send(&mut lcu, 1, &mut model, 42, vec![]).is_err());
        assert!(send(&mut lcu, 1, &mut model, 42, vec!["a".into(), "b".into()]).is_err());
        assert!(model.candidates[0].sent);
        assert!(!model.candidates[0].unconfirmed);
        assert!(model.candidates[1].unconfirmed);
        lcu.assert_mock_complete();
    }
}
