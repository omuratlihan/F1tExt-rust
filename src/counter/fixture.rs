//! Offline --counter-test only. Inject draft snapshots and transport bytes,
//! leaving the normal controls, request builder, cache, parser and receipt guards in use.
use super::{Request, Results, Service};
use crate::{patch, stats::Model, ui::View};
use serde_json::json;

const CASES: &[(u64, &str)] = &[
    (11, "Master Yi"),
    (11, "Maître Yi"),
    (145, "Kai'Sa"),
    (9999, "New pick"),
    (62, "Wukong"),
    (22, "Ashe"),
    (11, "Maître Yi"),
];

#[derive(Default)]
pub struct Fixture {
    step: usize,
    service: Service,
    delayed: Option<(u64, Results)>,
    jobs: usize,
    sent: usize,
    rejected: bool,
}

impl Fixture {
    pub fn select(&self, model: &mut Model, view: &mut View) {
        let (enemy, label) = CASES[self.step];
        model.draft.enemies = vec![(enemy, label.to_owned())];
        model.draft.unavailable = vec![enemy];
        view.patch = patch::State::Ready("16.24".into());
        view.select_counter(enemy, super::Role::Bottom);
        println!("step={} selected={enemy} label={label}", self.step);
    }

    pub fn advance(&mut self, model: &mut Model, view: &mut View) {
        if self.step + 1 < CASES.len() {
            self.step += 1;
            self.select(model, view);
        }
    }

    pub fn status(&self, view: &View) -> String {
        let (id, name) = CASES[self.step];
        let url = view
            .counter_pending
            .as_ref()
            .or_else(|| view.counter_result.as_ref().map(|r| &r.request))
            .filter(|r| r.enemy == id)
            .map_or_else(String::new, Request::source_url);
        format!(
            "Simulated Counter | {name} (#{id}) | {} jobs | {} requests | Enter for next case\n{url}",
            self.jobs, self.sent
        )
    }

    pub fn dispatch(&mut self, model: &Model, view: &mut View, request: Request) {
        self.jobs += 1;
        let session = view.session;
        let data = self.service.load_with(&request, |_, r| {
            self.sent += 1;
            println!("simulated GET {} session={session} generation={} game={:?} attempt={} cid={} {}",
                self.sent, r.generation, r.game, r.attempt, r.enemy, r.source_url());
            let first = if r.enemy == 62 { 222 } else { 51 };
            let body = json!({"objs":[
                {"cid":r.enemy,"champion":"6","page":"1","mode":"2","lane":"3","vsLane":"3","tier":"4","region":"4","patch":"5"},
                "counters","ranked","bottom","all","16.24",r.slug,
                {"cid":first,"vsWr":46,"d2":-3,"n":3000},
                {"cid":15,"vsWr":48,"d2":-2,"n":3000},
                {"cid":18,"vsWr":49,"d2":-1,"n":3000}
            ]});
            Ok(format!("<script type=\"qwik/json\">{body}</script>").into_bytes())
        });
        if request.enemy == 62
            && let Ok(result) = data
        {
            println!("delayed cid=62 attempt={}", request.attempt);
            self.delayed = Some((session, result));
            return;
        }
        if let Some((old_session, old)) = self.delayed.take() {
            self.rejected = !view.finish_counter(model, old_session, old.request.clone(), Ok(old));
            println!(
                "old cid=62 rejected={} current={}",
                self.rejected, request.enemy
            );
        }
        let id = request.enemy;
        if let Ok(rows) = &data {
            println!(
                "parsed cid={} patch={} lane={} rows={:?}",
                rows.request.enemy,
                rows.request.patch,
                rows.request.role.lane(),
                rows.rows.iter().map(|row| row.champion).collect::<Vec<_>>()
            );
        }
        let accepted = view.finish_counter(model, session, request, data);
        println!(
            "job={} cid={id} accepted={accepted} sent={}",
            self.jobs, self.sent
        );
    }

    pub fn complete(&self, view: &View) -> bool {
        self.step + 1 == CASES.len()
            && self.rejected
            && self.jobs == 5
            && self.sent == 4
            && view
                .counter_result
                .as_ref()
                .is_some_and(|r| r.request.enemy == 11 && r.rows.len() == 3)
    }
}
