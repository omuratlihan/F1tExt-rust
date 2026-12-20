#[derive(Clone, Default, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Config {
    pub enabled: bool,
    pub delay_ms: i32,
    pub honor: bool,
    pub auto_lobby: bool,
    pub report_review: bool,
    #[serde(skip)]
    pub session_generation: u64,
    #[serde(skip)]
    pub preferred: Vec<(String, String)>,
    pub draft: crate::champ_select::Config,
}

impl Config {
    pub fn saved(&self) -> Self {
        let mut config = self.clone();
        config.preferred.clear();
        config.session_generation = 0;
        config.draft.bench = None;
        config
    }

    pub fn clear_session(&mut self) {
        self.preferred.clear();
        self.session_generation = 0;
        self.draft.bench = None;
    }
}
