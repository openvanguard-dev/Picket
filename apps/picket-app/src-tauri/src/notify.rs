//! Native notifications: one per waiting request, never repeated, plus "done" when a
//! turn finishes. Copy follows spec/ui-guidelines.md §1.2 (plain, names agent and project).

use std::collections::HashSet;

use picket_protocol::{EventKind, Message, Request, RequestKind, Session};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub title: String,
    pub body: String,
}

/// Remembers which requests already raised a notification.
#[derive(Debug, Default)]
pub struct Notifier {
    seen: HashSet<String>,
}

impl Notifier {
    /// The notification for this message, if it deserves one and hasn't had one yet.
    pub fn check(&mut self, msg: &Message) -> Option<Note> {
        match msg {
            Message::RequestAdded { request } => {
                if !self.seen.insert(request.id.clone()) {
                    return None;
                }
                Some(request_note(request))
            }
            Message::RequestResolved { request_id, .. } => {
                self.seen.remove(request_id);
                None
            }
            Message::EventAdded { event } if event.kind == EventKind::TurnDone => {
                let who = agent_name(&event.session.agent);
                Some(Note {
                    title: format!("{who} is done"),
                    body: format!("{who} finished in {}.", project(&event.session)),
                })
            }
            _ => None,
        }
    }
}

fn request_note(req: &Request) -> Note {
    let who = agent_name(&req.session.agent);
    let where_ = project(&req.session);
    match req.kind {
        RequestKind::Permission => {
            let tool = req
                .permission
                .as_ref()
                .map(|p| p.tool.as_str())
                .unwrap_or("");
            let what = match tool {
                "Bash" | "shell" | "exec_command" => "run a command".to_string(),
                "Write" | "Edit" | "MultiEdit" | "NotebookEdit" | "apply_patch" => {
                    "edit a file".into()
                }
                "Read" => "read a file".into(),
                "WebFetch" | "WebSearch" => "use the web".into(),
                "" => "use a tool".into(),
                other => format!("use {other}"),
            };
            Note {
                title: format!("{who} needs your OK"),
                body: format!("{who} wants to {what} in {where_}."),
            }
        }
        RequestKind::Question => {
            let q = req
                .question
                .as_ref()
                .and_then(|q| q.questions.first())
                .map(|q| q.question.as_str());
            Note {
                title: format!("{who} has a question"),
                body: match q {
                    Some(q) => format!("{where_}: {q}"),
                    None => format!("{who} has a question about {where_}."),
                },
            }
        }
        RequestKind::Plan => Note {
            title: format!("{who} has a plan"),
            body: format!("{who} has a plan for {where_}. Take a look before it starts."),
        },
    }
}

fn agent_name(agent: &str) -> String {
    match agent {
        "claude" => "Claude".into(),
        "codex" => "Codex".into(),
        "opencode" => "opencode".into(),
        other => {
            let mut c = other.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect())
                .unwrap_or_default()
        }
    }
}

fn project(s: &Session) -> String {
    s.project.clone().unwrap_or_else(|| {
        s.cwd
            .rsplit(['/', '\\'])
            .find(|p| !p.is_empty())
            .unwrap_or(&s.cwd)
            .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::demo_snapshot;
    use picket_protocol::{Event, Resolution};

    #[test]
    fn one_notification_per_request() {
        let snap = demo_snapshot(0);
        let mut n = Notifier::default();
        let added = Message::RequestAdded {
            request: snap.pending[1].clone(),
        };
        let note = n.check(&added).unwrap();
        assert_eq!(note.title, "Claude needs your OK");
        assert_eq!(note.body, "Claude wants to run a command in api-service.");
        assert_eq!(n.check(&added), None);
        n.check(&Message::RequestResolved {
            request_id: snap.pending[1].id.clone(),
            resolution: Resolution::Allowed,
            reason: None,
        });
    }

    #[test]
    fn question_names_the_project_and_question() {
        let snap = demo_snapshot(0);
        let note = Notifier::default()
            .check(&Message::RequestAdded {
                request: snap.pending[0].clone(),
            })
            .unwrap();
        assert_eq!(note.title, "Claude has a question");
        assert_eq!(
            note.body,
            "web-app: Which database should I use for the session store?"
        );
    }

    #[test]
    fn turn_done_notifies_other_events_do_not() {
        let mut session = demo_snapshot(0).sessions[2].session.clone();
        session.project = None;
        let event = |kind| Message::EventAdded {
            event: Event {
                id: "e".into(),
                ts: "t".into(),
                session: session.clone(),
                kind,
                title: None,
                detail: None,
                data: None,
            },
        };
        let mut n = Notifier::default();
        let note = n.check(&event(EventKind::TurnDone)).unwrap();
        assert_eq!(note.title, "Codex is done");
        assert_eq!(note.body, "Codex finished in infra.");
        assert_eq!(n.check(&event(EventKind::ToolStarted)), None);
    }
}
