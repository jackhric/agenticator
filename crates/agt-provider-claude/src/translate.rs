use std::collections::HashMap;

use agt_core::agent::AgentCommand;
use agt_domain::agents::{
    AgentEvent, Decision, PermissionRequest, PermissionRequestId, ToolUseId, TurnOutcome,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Stdout {
    System {
        subtype: String,
        model: Option<String>,
    },
    Assistant {
        message: AssistantMessage,
    },
    User {
        message: UserMessage,
    },
    ControlRequest {
        request_id: String,
        request: ControlRequest,
    },
    Result(TurnResult),
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
struct AssistantMessage {
    #[serde(default)]
    content: Vec<AssistantBlock>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum AssistantBlock {
    Text {
        text: String,
    },
    ToolUse {
        id: String,
        name: String,
        #[serde(default)]
        input: Value,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
struct UserMessage {
    #[serde(default)]
    content: Value,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum UserBlock {
    ToolResult {
        tool_use_id: String,
        #[serde(default)]
        content: Value,
        #[serde(default)]
        is_error: bool,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "subtype", rename_all = "snake_case")]
enum ControlRequest {
    CanUseTool {
        tool_name: String,
        #[serde(default)]
        input: Value,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        tool_use_id: Option<String>,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
struct TurnResult {
    subtype: String,
    #[serde(default)]
    is_error: bool,
    #[serde(default)]
    result: Option<String>,
    #[serde(default)]
    terminal_reason: Option<String>,
    #[serde(default)]
    total_cost_usd: Option<f64>,
    #[serde(default)]
    usage: Option<TokenUsage>,
}

#[derive(Debug, Deserialize)]
struct TokenUsage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
}

/// What one line from Claude leads to: events for the consumer, and lines to
/// write back to Claude.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Reaction {
    pub(crate) events: Vec<AgentEvent>,
    pub(crate) replies: Vec<String>,
}

#[derive(Debug, Default)]
pub(crate) struct Translator {
    announced: bool,
    /// Tool inputs of unanswered permission requests. An allow must echo the input back.
    pending: HashMap<PermissionRequestId, Value>,
    interrupts: u64,
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "std has no checked f64 to u64 conversion; the value is clamped first"
)]
fn micro_usd(dollars: f64) -> u64 {
    const MAX: f64 = 1e15;
    if dollars.is_finite() {
        (dollars * 1e6).round().clamp(0.0, MAX) as u64
    } else {
        0
    }
}

fn result_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Null => String::new(),
        Value::Bool(_) | Value::Number(_) | Value::Object(_) => content.to_string(),
    }
}

fn permission_response(request_id: &str, response: &Value) -> String {
    json!({
        "type": "control_response",
        "response": { "subtype": "success", "request_id": request_id, "response": response },
    })
    .to_string()
}

fn deny(request_id: &str, message: &str) -> String {
    permission_response(
        request_id,
        &json!({ "behavior": "deny", "message": message }),
    )
}

impl Translator {
    /// Lines that are not JSON, and message types this adapter does not know,
    /// produce nothing. Newer CLIs add types freely.
    pub(crate) fn on_line(&mut self, line: &str) -> Reaction {
        let mut reaction = Reaction::default();
        let Ok(message) = serde_json::from_str::<Stdout>(line) else {
            return reaction;
        };
        match message {
            Stdout::System { subtype, model } => {
                if subtype == "init" && !self.announced {
                    self.announced = true;
                    reaction.events.push(AgentEvent::SessionStarted { model });
                }
            }
            Stdout::Assistant { message } => {
                for block in message.content {
                    match block {
                        AssistantBlock::Text { text } => {
                            reaction.events.push(AgentEvent::Message { text });
                        }
                        AssistantBlock::ToolUse { id, name, input } => {
                            if let Ok(id) = ToolUseId::try_from(id) {
                                reaction.events.push(AgentEvent::ToolUse {
                                    id,
                                    name,
                                    input_json: input.to_string(),
                                });
                            }
                        }
                        AssistantBlock::Other => {}
                    }
                }
            }
            Stdout::User { message } => {
                let blocks: Vec<UserBlock> =
                    serde_json::from_value(message.content).unwrap_or_default();
                for block in blocks {
                    if let UserBlock::ToolResult {
                        tool_use_id,
                        content,
                        is_error,
                    } = block
                        && let Ok(tool_use) = ToolUseId::try_from(tool_use_id)
                    {
                        reaction.events.push(AgentEvent::ToolResult {
                            tool_use,
                            output: result_text(&content),
                            is_error,
                        });
                    }
                }
            }
            Stdout::ControlRequest {
                request_id,
                request,
            } => self.on_control_request(&request_id, request, &mut reaction),
            Stdout::Result(result) => Self::on_result(result, &mut reaction),
            Stdout::Other => {}
        }
        reaction
    }

    fn on_control_request(
        &mut self,
        request_id: &str,
        request: ControlRequest,
        reaction: &mut Reaction,
    ) {
        let ControlRequest::CanUseTool {
            tool_name,
            input,
            description,
            tool_use_id,
        } = request
        else {
            return;
        };
        // Claude waits for an answer with no timeout, so a request this
        // adapter cannot represent must be refused rather than dropped.
        let Ok(request) = PermissionRequestId::try_from(request_id) else {
            reaction.replies.push(deny(
                request_id,
                "The host could not process this permission request.",
            ));
            return;
        };
        reaction
            .events
            .push(AgentEvent::PermissionRequested(PermissionRequest {
                request: request.clone(),
                tool: tool_name,
                description: description.unwrap_or_default(),
                input_json: input.to_string(),
                tool_use: tool_use_id.and_then(|id| ToolUseId::try_from(id).ok()),
            }));
        self.pending.insert(request, input);
    }

    fn on_result(result: TurnResult, reaction: &mut Reaction) {
        if let Some(usage) = &result.usage {
            reaction.events.push(AgentEvent::Usage {
                input_tokens: usage.input_tokens,
                output_tokens: usage.output_tokens,
                cost_micro_usd: micro_usd(result.total_cost_usd.unwrap_or(0.0)),
            });
        }
        let aborted = result
            .terminal_reason
            .as_deref()
            .is_some_and(|reason| reason.starts_with("aborted"));
        let outcome = if !result.is_error {
            TurnOutcome::Completed
        } else if aborted {
            TurnOutcome::Aborted
        } else {
            TurnOutcome::Failed
        };
        let summary = result.result.unwrap_or(result.subtype);
        reaction
            .events
            .push(AgentEvent::TurnFinished { outcome, summary });
    }

    /// The line to write to Claude for a command. `None` when there is nothing
    /// to send, as for an answer to a request that is not pending.
    pub(crate) fn encode(&mut self, command: AgentCommand) -> Option<String> {
        match command {
            AgentCommand::Send(input) => Some(
                json!({
                    "type": "user",
                    "message": { "role": "user", "content": [{ "type": "text", "text": input.text }] },
                })
                .to_string(),
            ),
            AgentCommand::Answer { request, decision } => {
                let input = self.pending.remove(&request)?;
                Some(match decision {
                    Decision::Allow => {
                        permission_response(request.as_str(), &json!({ "behavior": "allow", "updatedInput": input }))
                    }
                    Decision::Deny { message } => deny(request.as_str(), &message),
                })
            }
            AgentCommand::Interrupt => {
                self.interrupts += 1;
                Some(
                    json!({
                        "type": "control_request",
                        "request_id": format!("agt_interrupt_{}", self.interrupts),
                        "request": { "subtype": "interrupt" },
                    })
                    .to_string(),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use agt_core::agent::UserInput;
    use insta::assert_json_snapshot;

    use super::*;

    struct Record {
        dir: String,
        line: String,
    }

    fn fixture(name: &str) -> Vec<Record> {
        let path = format!(
            "{}/../../spikes/claude-stream-json/fixtures/{name}.ndjson",
            env!("CARGO_MANIFEST_DIR")
        );
        fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(|raw| {
                let value: Value = serde_json::from_str(raw).unwrap();
                Record {
                    dir: value["dir"].as_str().unwrap().to_owned(),
                    line: value["line"].as_str().unwrap().to_owned(),
                }
            })
            .collect()
    }

    fn events(name: &str) -> Vec<AgentEvent> {
        let mut translator = Translator::default();
        fixture(name)
            .iter()
            .filter(|record| record.dir == "stdout")
            .flat_map(|record| translator.on_line(&record.line).events)
            .collect()
    }

    fn json(line: &str) -> Value {
        serde_json::from_str(line).unwrap()
    }

    fn stdin_line(name: &str, containing: &str) -> Value {
        let records = fixture(name);
        let record = records
            .iter()
            .find(|r| r.dir == "stdin" && r.line.contains(containing))
            .unwrap();
        json(&record.line)
    }

    fn after_permission_request(name: &str) -> (Translator, PermissionRequestId) {
        let mut translator = Translator::default();
        for record in fixture(name).iter().filter(|r| r.dir == "stdout") {
            let found = translator
                .on_line(&record.line)
                .events
                .into_iter()
                .find_map(|event| {
                    if let AgentEvent::PermissionRequested(request) = event {
                        Some(request.request)
                    } else {
                        None
                    }
                });
            if let Some(request) = found {
                return (translator, request);
            }
        }
        panic!("{name} has no permission request");
    }

    #[test]
    fn allow_then_follow_up() {
        assert_json_snapshot!(events("02-allow-then-followup"));
    }

    #[test]
    fn deny_keeps_the_turn_going() {
        assert_json_snapshot!(events("03-deny"));
    }

    #[test]
    fn resume_announces_the_session_again() {
        assert_json_snapshot!(events("05-resume"));
    }

    #[test]
    fn interrupt_aborts_the_turn_and_the_next_one_completes() {
        assert_json_snapshot!(events("07-interrupt"));
    }

    #[test]
    fn bash_permission() {
        assert_json_snapshot!(events("09-bash-permission"));
    }

    #[test]
    fn deny_with_interrupt_aborts() {
        assert_json_snapshot!(events("10-deny-interrupt"));
    }

    #[test]
    fn a_session_id_already_in_use_produces_no_events() {
        assert_eq!(events("06-session-id-reuse-error"), []);
    }

    #[test]
    fn user_messages_match_the_recorded_wire_format() {
        let mut translator = Translator::default();
        let text = "Create hello.txt containing hi, using the Write tool.".to_owned();
        let line = translator
            .encode(AgentCommand::Send(UserInput { text }))
            .unwrap();
        assert_eq!(
            json(&line),
            stdin_line("02-allow-then-followup", r#""type":"user""#)
        );
    }

    #[test]
    fn allow_echoes_the_tool_input_like_the_recording() {
        let (mut translator, request) = after_permission_request("02-allow-then-followup");
        let line = translator
            .encode(AgentCommand::Answer {
                request: request.clone(),
                decision: Decision::Allow,
            })
            .unwrap();
        assert_eq!(
            json(&line),
            stdin_line("02-allow-then-followup", "control_response")
        );

        let again = translator.encode(AgentCommand::Answer {
            request,
            decision: Decision::Allow,
        });
        assert_eq!(again, None);
    }

    #[test]
    fn deny_matches_the_recording() {
        let (mut translator, request) = after_permission_request("03-deny");
        let recorded = stdin_line("03-deny", "control_response");
        let message = recorded["response"]["response"]["message"]
            .as_str()
            .unwrap()
            .to_owned();
        let line = translator
            .encode(AgentCommand::Answer {
                request,
                decision: Decision::Deny { message },
            })
            .unwrap();
        assert_eq!(json(&line), recorded);
    }

    #[test]
    fn answers_to_unknown_requests_are_not_sent() {
        let mut translator = Translator::default();
        let answer = AgentCommand::Answer {
            request: PermissionRequestId::try_from("never-asked").unwrap(),
            decision: Decision::Allow,
        };
        assert_eq!(translator.encode(answer), None);
    }

    #[test]
    fn interrupts_get_distinct_request_ids() {
        let mut translator = Translator::default();
        let first = json(&translator.encode(AgentCommand::Interrupt).unwrap());
        let second = json(&translator.encode(AgentCommand::Interrupt).unwrap());
        assert_eq!(first["request"]["subtype"], "interrupt");
        assert_eq!(first["type"], "control_request");
        assert_ne!(first["request_id"], second["request_id"]);
    }

    #[test]
    fn a_permission_request_with_an_unusable_id_is_denied_at_once() {
        let mut translator = Translator::default();
        let line = r#"{"type":"control_request","request_id":"not a valid id!","request":{"subtype":"can_use_tool","tool_name":"Write","input":{}}}"#;
        let reaction = translator.on_line(line);
        assert_eq!(reaction.events, []);
        let reply = json(reaction.replies.first().unwrap());
        assert_eq!(reply["response"]["request_id"], "not a valid id!");
        assert_eq!(reply["response"]["response"]["behavior"], "deny");
    }

    #[test]
    fn noise_and_unknown_messages_are_ignored() {
        let mut translator = Translator::default();
        for line in [
            "",
            "not json",
            r#"{"type":"something_new","payload":1}"#,
            r#"{"type":"system","subtype":"thinking_tokens","estimated_tokens":5}"#,
            r#"{"type":"control_request","request_id":"r1","request":{"subtype":"future_thing"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":""}]}}"#,
            r#"{"type":"user","message":{"content":"plain string"}}"#,
        ] {
            assert_eq!(translator.on_line(line), Reaction::default(), "{line}");
        }
    }

    #[test]
    fn tool_results_given_as_blocks_are_joined() {
        let mut translator = Translator::default();
        let line = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","content":[{"type":"text","text":"a"},{"type":"text","text":"b"}]}]}}"#;
        assert_eq!(
            translator.on_line(line).events,
            [AgentEvent::ToolResult {
                tool_use: ToolUseId::try_from("toolu_1").unwrap(),
                output: "a\nb".to_owned(),
                is_error: false,
            }]
        );
    }

    #[test]
    fn costs_convert_to_whole_micro_dollars() {
        assert_eq!(micro_usd(0.002_349_91), 2350);
        assert_eq!(micro_usd(0.0), 0);
        assert_eq!(micro_usd(-1.0), 0);
        assert_eq!(micro_usd(f64::NAN), 0);
        assert_eq!(micro_usd(f64::INFINITY), 0);
    }
}
