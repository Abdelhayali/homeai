//! Fork: stops a model that keeps making the same tool call.
//!
//! A local model can get stuck writing the exact same tool call step after
//! step; each step adds its call and result to the chat until the context
//! window is full and the server refuses the request. A call is held back
//! (not run) when the same calls, with the same arguments, already ran
//! [`RUNS_BEFORE_HOLD`] times in a row and gave the same results each time:
//! the model gets [`held_note`] instead. After [`HOLDS_BEFORE_STOP`] held
//! steps in a row the turn ends with [`stop_message`].
//!
//! Polling that sees new output is not affected: a different result resets
//! the count.

use appv3_providers::ToolCall;
use serde_json::Value;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Identical runs (same calls, same results) allowed in a row.
pub const RUNS_BEFORE_HOLD: usize = 3;
/// Held steps in a row before the turn stops.
pub const HOLDS_BEFORE_STOP: usize = 3;

#[derive(Default)]
pub struct RepeatGuard {
    last_calls: Option<u64>,
    last_results: Option<u64>,
    /// Steps in a row with the same calls and the same results.
    same_runs: usize,
    /// Steps in a row that were held back.
    held: usize,
}

pub enum Verdict {
    Run,
    Hold,
    Stop,
}

/// The calls of one step, independent of call ids and JSON key order.
pub fn calls_signature(calls: &[ToolCall]) -> u64 {
    let mut parts: Vec<String> = calls
        .iter()
        .map(|tc| {
            let args = serde_json::from_str::<Value>(&tc.function.arguments).map(|v| canonical(&v)).unwrap_or_else(|_| tc.function.arguments.trim().to_string());
            format!("{}\u{1}{}", tc.function.name, args)
        })
        .collect();
    parts.sort();
    hash(&parts)
}

fn canonical(v: &Value) -> String {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            let inner: Vec<String> = keys.iter().map(|k| format!("{:?}:{}", k, canonical(&m[*k]))).collect();
            format!("{{{}}}", inner.join(","))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(canonical).collect::<Vec<_>>().join(",")),
        other => other.to_string(),
    }
}

fn hash<T: Hash>(t: &T) -> u64 {
    let mut h = DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

impl RepeatGuard {
    /// Before running a step's calls.
    pub fn check(&mut self, calls: u64) -> Verdict {
        if self.last_calls == Some(calls) && self.same_runs >= RUNS_BEFORE_HOLD {
            self.held += 1;
            if self.held >= HOLDS_BEFORE_STOP {
                return Verdict::Stop;
            }
            return Verdict::Hold;
        }
        self.held = 0;
        Verdict::Run
    }

    /// After a step's calls ran; `results` are their texts in call order, or
    /// `None` when a call was cancelled or paused (the step is not counted).
    pub fn record(&mut self, calls: u64, results: Option<&[&str]>) {
        let Some(results) = results else {
            *self = Self::default();
            return;
        };
        let r = hash(&results);
        if self.last_calls == Some(calls) && self.last_results == Some(r) {
            self.same_runs += 1;
        } else {
            self.same_runs = 1;
        }
        self.last_calls = Some(calls);
        self.last_results = Some(r);
    }
}

pub fn held_note(name: &str) -> String {
    format!(
        "Not run: you made this exact `{name}` call {RUNS_BEFORE_HOLD} times in a row and it returned the same result each time, so running it again will not change anything. \
Do not repeat it. Use the result you already have, try a different command or approach, or finish and tell the user what is blocking you."
    )
}

pub fn stop_message(name: &str) -> String {
    format!(
        "Stopped: the model kept repeating the same `{name}` call with the same result ({} times in a row) instead of moving on. Send a message to continue, for example with a hint on what to do differently.",
        RUNS_BEFORE_HOLD + HOLDS_BEFORE_STOP
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use appv3_providers::ToolCall;

    fn call(id: &str, name: &str, args: &str) -> ToolCall {
        serde_json::from_value(serde_json::json!({"id": id, "type": "function", "function": {"name": name, "arguments": args}})).unwrap()
    }

    #[test]
    fn same_call_same_result_is_held_then_stopped() {
        let mut g = RepeatGuard::default();
        let s = calls_signature(&[call("a", "shell", r#"{"command":"ls","timeout":5}"#)]);
        for _ in 0..RUNS_BEFORE_HOLD {
            assert!(matches!(g.check(s), Verdict::Run));
            g.record(s, Some(&["same"]));
        }
        for _ in 1..HOLDS_BEFORE_STOP {
            assert!(matches!(g.check(s), Verdict::Hold));
        }
        assert!(matches!(g.check(s), Verdict::Stop));
    }

    #[test]
    fn key_order_and_ids_do_not_matter() {
        let a = calls_signature(&[call("a", "shell", r#"{"command":"ls","timeout":5}"#)]);
        let b = calls_signature(&[call("b", "shell", r#"{"timeout":5, "command":"ls"}"#)]);
        assert_eq!(a, b);
    }

    #[test]
    fn new_output_resets() {
        let mut g = RepeatGuard::default();
        let s = calls_signature(&[call("a", "shell", r#"{"command":"tail log"}"#)]);
        for i in 0..10 {
            assert!(matches!(g.check(s), Verdict::Run));
            let out = format!("line {i}");
            g.record(s, Some(&[out.as_str()]));
        }
    }

    #[test]
    fn a_different_call_runs_and_clears_holds() {
        let mut g = RepeatGuard::default();
        let s = calls_signature(&[call("a", "shell", r#"{"command":"ls"}"#)]);
        let t = calls_signature(&[call("a", "shell", r#"{"command":"pwd"}"#)]);
        for _ in 0..RUNS_BEFORE_HOLD {
            g.check(s);
            g.record(s, Some(&["x"]));
        }
        assert!(matches!(g.check(s), Verdict::Hold));
        assert!(matches!(g.check(t), Verdict::Run));
        g.record(t, Some(&["y"]));
        assert!(matches!(g.check(s), Verdict::Run));
    }
}
