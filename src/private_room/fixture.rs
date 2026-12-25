//! --bot-test renders only the private-room controls. The transport below
//! owns synthetic state and has no client or network fallback.
use super::{ADD_BOT, BOTS, Bots, LOBBY, Method, PHASE, Result, Value, json};
use crate::{stats::Job, ui::BotSelection};
use imgui::{Condition, Ui, WindowFlags};

#[derive(Default)]
pub struct Fixture {
    bots: Bots,
    server: Server,
    status: String,
}

#[derive(Default)]
struct Server {
    changed: bool,
    party: u32,
    posts: usize,
    teams: [Vec<Value>; 2],
}

impl Server {
    fn request(
        &mut self,
        method: Method,
        path: &'static str,
        body: Option<&Value>,
    ) -> Result<Value> {
        match (method, path) {
            (Method::GET, PHASE) => Ok(json!("Lobby")),
            (Method::GET, LOBBY) => Ok(json!({
                "partyId": self.party.to_string(),
                "gameConfig": { "isCustom":true, "customLobbyName":"Fixture", "queueId":3100,
                    "customTeam100":self.teams[0], "customTeam200":self.teams[1] }
            })),
            (Method::GET, BOTS) => {
                let levels = if self.changed {
                    json!(["HARD"])
                } else {
                    json!(["EASY", "MEDIUM", "EASY", "FUTURE"])
                };
                Ok(json!([
                    {"id":22,"name":"Ashe","active":true,"botDifficulties":levels},
                    {"id":122,"name":"Darius","botDifficulties":["MEDIUM"]},
                    {"id":86,"name":"Garen","botDifficulties":[]},
                    {"id":99,"name":"Lux"},
                    {"id":37,"name":"Sona","botDifficulties":null}
                ]))
            }
            (Method::POST, ADD_BOT) => {
                self.posts += 1;
                let body = body.ok_or("Missing fixture body")?;
                println!("Fixture POST {} {body}", self.posts);
                let team = usize::from(body["teamId"] == "200");
                self.teams[team].push(json!({"isBot":true, "botChampionId":body["championId"]}));
                Ok(Value::Null)
            }
            _ => Err("Unexpected bot fixture request".into()),
        }
    }
}

impl Fixture {
    #[cfg(test)]
    pub fn post_count(&self) -> usize {
        self.server.posts
    }

    pub fn draw(&mut self, ui: &Ui, selection: &mut BotSelection) {
        ui.window("Offline bot test")
            .position([0., 0.], Condition::Always)
            .size(ui.io().display_size, Condition::Always)
            .flags(WindowFlags::NO_SAVED_SETTINGS | WindowFlags::NO_RESIZE | WindowFlags::NO_MOVE)
            .build(|| {
                ui.text("Private room | Simulated client");
                ui.separator();
                ui.columns(4, "##modes", false);
                ui.text("Fixture controls");
                if ui.button("Change Ashe levels") {
                    self.server.changed = !self.server.changed;
                    println!("Fixture levels changed, POSTs {}", self.server.posts);
                }
                if ui.button("Switch lobby") {
                    self.server.party += 1;
                    self.server.teams = Default::default();
                    println!("Fixture lobby changed, POSTs {}", self.server.posts);
                }
                ui.next_column();
                ui.text("Ashe on server");
                ui.text(if self.server.changed {
                    "HARD"
                } else {
                    "EASY, MEDIUM"
                });
                ui.next_column();
                ui.text(format!("Lobby {}", self.server.party));
                ui.text(format!("POSTs {}", self.server.posts));
                ui.next_column();
                ui.text("Game | Bots");
                if let Some(job) = selection.draw(ui, &self.bots, None) {
                    let names = Default::default();
                    let mut send = |method, path, body: Option<&Value>| {
                        self.server.request(method, path, body)
                    };
                    self.status = match job {
                        Job::LoadBots => self
                            .bots
                            .load(1, &names, None, &mut send)
                            .map(|()| "Catalog loaded"),
                        Job::AddBot(choice) => self
                            .bots
                            .submit(1, &names, choice, &mut send)
                            .map(|()| "Bot added"),
                        _ => Err("Unexpected bot job".into()),
                    }
                    .map(String::from)
                    .unwrap_or_else(|e| e);
                    println!(
                        "Fixture result {}, POSTs {}",
                        self.status, self.server.posts
                    );
                }
                ui.columns(1, "##modes_end", false);
                ui.separator();
                ui.text_wrapped(&self.status);
            });
    }
}
