//! The drawing's comment commands: kition-sdk's (`kition_kit::comments`, KitCommon CM-C), with
//! the drawing's anchor ([`kdm_model::comments::VectorAnchors`]): `comment.list`, the six that
//! write threads, and the editor's `comment.goto`, `comment.next` and `comment.previous`. They run
//! on the drawing's KDM state, beside the drawing: a write is a transaction of the caller's principal
//! that is no undo step, so Undo and Redo never take a comment back. A `.kvector` keeps the threads
//! in its content, and so does an SVG's editing data ([`VectorDocument::save`](kition_kit::KitDocument::save)).
//! A person who may only comment runs them on a read-only drawing (the editor's engine manifest
//! names them as `commentCommands`).

use kdm_model::comments::VectorAnchors;
use kition_kit::KitCommand;
use kition_kit::comments::Caller;
use serde_json::{Value, json};

use crate::VectorDocument;

/// The editor's comment navigation: it selects the thread answered and shows its place.
pub const NAVIGATION: [&str; 3] = ["comment.goto", "comment.next", "comment.previous"];

/// Whether `command` is one of the comment commands.
pub fn is_comment(command: &str) -> bool {
    command == "comment.list" || kition_kit::comments::WRITES.contains(&command) || NAVIGATION.contains(&command)
}

/// The navigation commands as the editor lists them.
fn navigation_commands() -> Vec<KitCommand> {
    let rows = [
        ("comment.goto", "Go to Comment", "Shows the thread `id`, a resolved one too.", "{ id: string }"),
        ("comment.next", "Next Comment", "Shows the next open thread after `id`, or the first without one; wraps at the end.", "{ id?: string }"),
        (
            "comment.previous",
            "Previous Comment",
            "Shows the open thread before `id`, or the last without one; wraps at the start.",
            "{ id?: string }",
        ),
    ];
    rows.into_iter()
        .map(|(id, title, action, params)| KitCommand {
            id: id.into(),
            title: title.into(),
            description: format!("{action} Answers its id and anchor, `{{}}` when there is none. Changes nothing."),
            params: Some(params.into()),
            schema: Some(if id == "comment.goto" {
                json!({ "id": { "type": "string", "description": "The thread's id, `thread:…` as comment.list gives it", "required": true } })
            } else {
                json!({ "id": { "type": "string", "description": "The thread to start from, `thread:…` as comment.list gives it" } })
            }),
            output_schema: Some(json!({ "type": "object", "additionalProperties": false, "properties": {
                "id": { "type": "string", "description": "The thread's id" },
                "anchor": { "type": "json", "description": "The thread's anchor" },
            } })),
            enabled: true,
            mutates: false,
            ..Default::default()
        })
        .collect()
}

/// The thread `command` (one of [`NAVIGATION`]) goes to in `listed` (`comment.list`'s answer):
/// `{ id, anchor }`, or `{}` when there is none. A thread that lost its place is gone to by no
/// command; `comment.next` and `comment.previous` pass over resolved ones.
fn navigate(command: &str, params: &Value, listed: &Value) -> Result<Value, String> {
    if let Some(key) = params.as_object().and_then(|fields| fields.keys().find(|key| *key != "id")) {
        return Err(format!("invalid-params: {command} takes no `{key}`; it takes `id`"));
    }
    let threads = listed.get("threads").and_then(Value::as_array).cloned().unwrap_or_default();
    let start = match params.get("id") {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) => Some(
            threads
                .iter()
                .position(|thread| thread.get("id").and_then(Value::as_str) == Some(id.as_str()))
                .ok_or_else(|| format!("not-found: no thread {id}; comment.list gives the ids"))?,
        ),
        Some(other) => return Err(format!("invalid-params: `id` is {other}: a thread's `thread:…` id")),
    };
    let live = |thread: &Value| thread.get("orphaned") != Some(&Value::Bool(true)) && thread.get("anchor").is_some_and(Value::is_object);
    let open = |thread: &&Value| live(thread) && thread.get("resolved") != Some(&Value::Bool(true));
    let selected = match command {
        "comment.goto" => {
            let index = start.ok_or_else(|| "invalid-params: comment.goto needs the thread's `id` from comment.list".to_owned())?;
            Some(threads.get(index).filter(|thread| live(thread)).ok_or_else(|| "not-found: the thread's place is gone".to_owned())?)
        }
        "comment.next" => {
            let (before, after) = threads.split_at(start.map_or(0, |index| index + 1));
            after.iter().chain(before).find(open)
        }
        _ => {
            let (before, after) = threads.split_at(start.unwrap_or(threads.len()));
            before.iter().rev().chain(after.iter().rev()).find(open)
        }
    };
    Ok(match selected {
        Some(thread) => json!({ "id": thread.get("id"), "anchor": thread.get("anchor") }),
        None => json!({}),
    })
}

/// The comment commands as the person's editor lists them: kition-sdk's, with the drawing's
/// anchor, and the editor's navigation (`comment.goto`, `comment.next`, `comment.previous`).
pub fn commands() -> Vec<KitCommand> {
    let mut commands = kition_kit::comments::commands(&VectorAnchors::default());
    for command in commands.iter_mut().filter(|command| command.id == "comment.list") {
        if let Some(members) = command
            .output_schema
            .as_mut()
            .and_then(|schema| schema.pointer_mut("/properties/threads/items/properties"))
            .and_then(Value::as_object_mut)
        {
            members.insert("orphaned".into(), json!({ "type": "boolean", "description": "true when its objects (or its artboard) are gone" }));
        }
        command.description.push_str(" A thread whose objects (or artboard) are all gone is `orphaned`; it keeps its anchor.");
    }
    commands.extend(navigation_commands());
    commands
}

impl VectorDocument {
    /// Runs comment command `command` (see [`is_comment`]) as `origin` (the local person without one).
    pub(crate) fn comment_command(&mut self, command: &str, params: &Value, origin: Option<&kition_vector_engine::Origin>) -> Result<Value, String> {
        let doc = self.active()?.doc.clone();
        if command == "comment.list" || NAVIGATION.contains(&command) {
            let listed = {
                let kdm = self.shared().comments_kdm_state().map_err(crate::engine_error)?;
                let list_params = if command == "comment.list" { params.clone() } else { json!({}) };
                kdm_model::comments::list(&doc, kdm.kdm_state(), &list_params).map_err(|error| error.to_string())?
            };
            if command == "comment.list" {
                return Ok(listed);
            }
            return navigate(command, params, &listed);
        }
        let origin = origin.cloned().unwrap_or_else(|| self.session.origin());
        // The person's name goes on their comments and on those of a step the editor runs for them
        // (`editor.commands.run`, an `ai/run` origin); any other agent keeps its own.
        let caller = Caller::serving(&origin, self.comment_role, self.comment_name.as_deref());
        let anchors = VectorAnchors { doc: Some(&doc) };
        let written = self.shared().write_comments(&origin, |_, tx| kition_kit::comments::write(tx, command, params, &caller, &anchors))?;
        self.comments_written = self.comments_written.wrapping_add(1);
        Ok(written)
    }
}
