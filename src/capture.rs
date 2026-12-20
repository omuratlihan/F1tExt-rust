//! Evidence for one application window. Only Preferences owns the saved choice.
use windows_sys::Win32::UI::WindowsAndMessaging::{WDA_EXCLUDEFROMCAPTURE, WDA_MONITOR, WDA_NONE};

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    NoWindow,
    Windows {
        set: Result<(), u32>,
        read: Result<u32, u32>,
    },
}

pub fn affinity(enabled: bool) -> u32 {
    if enabled {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct State {
    pub pending: Option<bool>,
    last: Option<(bool, Outcome)>,
}

impl State {
    pub fn startup(preference: bool, apply: impl FnOnce(bool) -> Outcome) -> Self {
        Self {
            pending: None,
            last: preference.then(|| (true, apply(true))),
        }
    }

    pub fn invalidate(&mut self) {
        *self = Self::default();
    }

    // Preserve the existing save policy. A failed attempt or a readback
    // alone never edits the preference. Return whether it needs saving.
    pub fn change(&mut self, preference: &mut bool, requested: bool, outcome: Outcome) -> bool {
        let changed =
            *preference != requested && matches!(outcome, Outcome::Windows { set: Ok(()), .. });
        self.last = Some((requested, outcome));
        if changed {
            *preference = requested;
        }
        changed
    }

    pub fn warning(&self) -> Option<&'static str> {
        let (requested, outcome) = self.last.as_ref()?;
        match outcome {
            Outcome::NoWindow | Outcome::Windows { set: Err(_), .. } => Some(if *requested {
                "Windows capture request failed. See Settings."
            } else {
                "Windows capture setting removal failed. See Settings."
            }),
            Outcome::Windows {
                read: Ok(value), ..
            } if *value != affinity(*requested) => {
                Some("Windows reported a different capture setting. See Settings.")
            }
            _ => None,
        }
    }

    // If the preference is already unchecked, never require an On request
    // just to clear an uncertain or contradictory result.
    pub fn may_need_removal(&self) -> bool {
        self.last.as_ref().is_some_and(|(_, outcome)| {
            !matches!(
                outcome,
                Outcome::Windows {
                    read: Ok(WDA_NONE),
                    ..
                }
            )
        })
    }

    pub fn status(&self, preference: bool) -> String {
        let Some((requested, outcome)) = &self.last else {
            let choice = if preference { "On" } else { "Off" };
            return format!("{choice} requested. No request sent to Windows. Setting unverified.");
        };
        let action = if *requested { "On request" } else { "Removal" };
        let Outcome::Windows { set, read } = outcome else {
            return format!("{action} failed. Window unavailable. Current setting unknown.");
        };
        let attempt = match set {
            Ok(()) => {
                let choice = if *requested { "On" } else { "Off" };
                format!("{choice} requested. Windows accepted the request.")
            }
            Err(code) => format!("{action} failed{}.", diagnostic(*code)),
        };
        let observation = match read {
            Ok(value) => {
                let reported = match *value {
                    WDA_NONE => "no restriction".into(),
                    WDA_MONITOR => "monitor only".into(),
                    WDA_EXCLUDEFROMCAPTURE => "the exclusion setting".into(),
                    value => format!("unrecognized value 0x{value:08X}"),
                };
                let comparison = if *value == affinity(*requested) {
                    "matches"
                } else {
                    "differs from"
                };
                format!("Windows reported {reported}. This {comparison} the request.")
            }
            Err(code) => {
                let uncertainty = if !requested && set.is_err() {
                    "The previous setting may remain."
                } else {
                    "Current setting unknown."
                };
                format!("Readback unavailable{}. {uncertainty}", diagnostic(*code))
            }
        };
        format!("{attempt} {observation}")
    }
}

fn diagnostic(code: u32) -> String {
    if code == 0 {
        String::new()
    } else {
        format!(" (Win32 {code})")
    }
}

// Standalone offline settings cases. Never receives an HWND or a native callback.
#[derive(Clone, Copy)]
pub enum Fixture {
    Off,
    Rejected,
    Unavailable,
    Removal,
    Mismatch,
}

impl Fixture {
    pub fn parse(case: &str) -> Option<Self> {
        Some(match case {
            "off" => Self::Off,
            "rejected" => Self::Rejected,
            "unavailable" => Self::Unavailable,
            "removal" => Self::Removal,
            "mismatch" => Self::Mismatch,
            _ => return None,
        })
    }

    pub fn preference(self) -> bool {
        !matches!(self, Self::Off)
    }

    pub fn apply(self, enabled: bool) -> Outcome {
        let (set, read) = match (self, enabled) {
            (Self::Rejected, true) | (Self::Removal, false) => (Err(5), Err(87)),
            (Self::Unavailable, _) => (Ok(()), Err(87)),
            (Self::Mismatch, true) => (Ok(()), Ok(WDA_MONITOR)),
            _ => (Ok(()), Ok(affinity(enabled))),
        };
        println!("Simulated capture request on={enabled} set={set:?} read={read:?}");
        Outcome::Windows { set, read }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accepted(value: u32) -> Outcome {
        Outcome::Windows {
            set: Ok(()),
            read: Ok(value),
        }
    }

    fn rejected() -> Outcome {
        Outcome::Windows {
            set: Err(5),
            read: Err(87),
        }
    }

    #[test]
    fn default_off_never_sends_or_verifies_a_request() {
        let preference = crate::preferences::Preferences::default().stream_proof;
        let state = State::startup(preference, |_| panic!("unexpected Windows call"));
        assert_eq!(state, State::default());
        assert_eq!(
            state.status(preference),
            "Off requested. No request sent to Windows. Setting unverified."
        );
        assert_eq!(state.warning(), None);
        assert!(!state.may_need_removal());
    }

    #[test]
    fn saved_on_startup_rejection_is_visible() {
        let mut view = crate::ui::View::default();
        view.prefs.stream_proof = true;
        view.capture = State::startup(view.prefs.stream_proof, |on| {
            assert!(on);
            rejected()
        });
        let status = "On request failed (Win32 5). Readback unavailable (Win32 87). Current setting unknown.";
        for _ in 0..3 {
            assert!(view.prefs.stream_proof);
            assert_eq!(view.capture.status(true), status);
            assert!(view.capture.warning().unwrap().contains("request failed"));
            assert_eq!(view.capture.pending, None);
            assert!(view.saves.deadline().is_none());
        }
    }

    #[test]
    fn success_without_readback_is_only_an_acknowledgement() {
        let state = State::startup(true, |_| Outcome::Windows {
            set: Ok(()),
            read: Err(87),
        });
        assert_eq!(
            state.status(true),
            "On requested. Windows accepted the request. Readback unavailable (Win32 87). Current setting unknown."
        );
        assert!(state.may_need_removal());
    }

    #[test]
    fn readback_distinguishes_matches_monitor_only_and_unexpected_values() {
        for (value, text, matches) in [
            (0x11, "the exclusion setting", true),
            (1, "monitor only", false),
            (0, "no restriction", false),
            (u32::MAX, "unrecognized value 0xFFFFFFFF", false),
        ] {
            let state = State::startup(true, |_| accepted(value));
            let status = state.status(true);
            assert!(status.contains(text));
            assert_eq!(status.contains("matches the request"), matches);
            assert_eq!(status.contains("differs from the request"), !matches);
            assert_eq!(state.warning().is_none(), matches);
        }
    }

    #[test]
    fn failed_removal_keeps_the_preference_and_discards_stale_readback() {
        let mut preference = true;
        let mut state = State::startup(preference, |_| accepted(0x11));
        assert!(!state.change(&mut preference, false, rejected()));
        assert!(preference);
        assert_eq!(
            state.status(preference),
            "Removal failed (Win32 5). Readback unavailable (Win32 87). The previous setting may remain."
        );
        assert!(state.warning().unwrap().contains("removal failed"));
        let conflict = Outcome::Windows {
            set: Err(5),
            read: Ok(0),
        };
        assert!(!state.change(&mut preference, false, conflict));
        assert!(state.status(preference).contains("Removal failed"));
        assert!(state.status(preference).contains("reported no restriction"));
        assert!(state.warning().is_some() && preference);
        assert!(state.change(&mut preference, false, accepted(0)));
        assert!(!preference && state.warning().is_none());
        assert!(!state.may_need_removal());
    }

    #[test]
    fn unchecked_preference_can_request_removal_without_enabling_or_saving() {
        let mut preference = false;
        let mut state = State::default();
        assert!(!state.change(&mut preference, true, rejected()));
        assert!(!preference && state.may_need_removal());
        assert!(state.status(preference).starts_with("On request failed"));
        assert!(!state.change(&mut preference, false, accepted(0)));
        assert!(!state.may_need_removal());
        assert!(state.change(&mut preference, true, accepted(0x11)));
        assert!(preference);
        assert!(state.change(&mut preference, false, accepted(0x11)));
        assert!(!preference && state.may_need_removal());
        assert!(
            state
                .status(preference)
                .contains("differs from the request")
        );
        assert!(!state.change(&mut preference, false, accepted(0)));
        assert!(!state.may_need_removal());
    }

    #[test]
    fn a_client_reset_keeps_window_evidence_but_destruction_drops_even_pending_requests() {
        let mut view = crate::ui::View::default();
        view.prefs.stream_proof = true;
        view.capture = State::startup(true, |_| rejected());
        view.reset_session();
        assert!(view.capture.warning().is_some() && view.prefs.stream_proof);
        view.capture.pending = Some(false);
        view.capture.invalidate();
        assert_eq!(view.capture, State::default());
        assert!(view.capture.status(true).contains("unverified"));
        assert!(view.prefs.stream_proof);
        let next = State::startup(true, |_| Outcome::NoWindow);
        assert_eq!(
            next.status(true),
            "On request failed. Window unavailable. Current setting unknown."
        );
        assert!(next.warning().is_some());
    }
}
