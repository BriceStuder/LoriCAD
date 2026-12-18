//! A sum typed at the command line when no command takes it (`5+2`,
//! `(40+12)*3`) is worked out and its result shown, instead of being refused
//! as an unknown command: a quick calculation needs no command.

use crate::state::AppState;

impl AppState {
    /// Show `text`'s result when it is a sum. A plain number is not a sum and
    /// is left to the caller, as before. Returns whether it was one.
    pub(crate) fn quick_calc(&mut self, text: &str) -> bool {
        let text = text.trim();
        if text.parse::<f64>().is_ok() {
            return false;
        }
        let Some(value) = loricad_core::calc::arithmetic(text) else {
            return false;
        };
        let line = format!("{} {text} = {}", self.cmd_prompt().plain(), result(value));
        self.cmdline.say(line);
        true
    }
}

/// A result with up to ten decimals and no trailing zeros: `7`, `12.6`,
/// `0.3333333333`.
fn result(value: f64) -> String {
    let text = format!("{value:.10}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "-0" => "0".to_owned(),
        text => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn last_line(state: &AppState) -> String {
        state
            .cmdline
            .log
            .last()
            .map(ToString::to_string)
            .unwrap_or_default()
    }

    #[test]
    fn a_sum_at_the_command_line_shows_its_result() {
        let mut state = AppState::new();
        assert_eq!(state.cmd_submit("5+2"), None);
        assert!(
            last_line(&state).ends_with("5+2 = 7"),
            "{}",
            last_line(&state)
        );
        state.cmd_submit("(40+12)*3/2");
        assert!(last_line(&state).ends_with("(40+12)*3/2 = 78"));
        state.cmd_submit("1/3");
        assert!(last_line(&state).ends_with("1/3 = 0.3333333333"));
    }

    #[test]
    fn what_is_not_a_sum_is_still_an_unknown_command() {
        let mut state = AppState::new();
        for text in ["5+", "pi*2", "1/0", "nonsense"] {
            state.cmd_submit(text);
            assert!(last_line(&state).contains("Unknown command"), "{text}");
        }
    }

    #[test]
    fn results_are_written_without_trailing_zeros() {
        assert_eq!(result(7.0), "7");
        assert_eq!(result(12.6), "12.6");
        assert_eq!(result(-2.5), "-2.5");
        assert_eq!(result(-1e-12), "0");
    }
}
