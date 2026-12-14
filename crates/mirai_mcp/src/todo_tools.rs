//! todo_list, todo_add, todo_update: agents read and tick the project's todos (`agent::todos`).
//! The window notices file changes by itself, so a tick shows up on the Todo page.

use agent::todos::{Filter, Priority, Status, Todo, TodoStore, is_valid_date};
use serde_json::{Value, json};

pub fn run(name: &str, arguments: &Value) -> Value {
    match handle(name, arguments) {
        Ok(value) => value,
        Err(error) => json!({ "error": error }),
    }
}

fn text(arguments: &Value, key: &str) -> Option<String> {
    arguments.get(key).and_then(Value::as_str).map(String::from)
}

fn labels_of(arguments: &Value) -> Option<Vec<String>> {
    let labels = arguments.get("labels")?.as_array()?;
    Some(labels.iter().filter_map(Value::as_str).map(|label| label.trim().to_string()).filter(|label| !label.is_empty()).collect())
}

fn status_of(arguments: &Value) -> Result<Option<Status>, String> {
    match text(arguments, "status") {
        Some(name) => Status::parse(&name).map(Some).ok_or_else(|| format!("status must be one of: {}", Status::ALL.map(Status::key).join(", "))),
        None => Ok(None),
    }
}

fn priority_of(arguments: &Value) -> Result<Option<Priority>, String> {
    match text(arguments, "priority") {
        Some(name) => Priority::parse(&name).map(Some).ok_or_else(|| format!("priority must be one of: {}", Priority::ALL.map(Priority::key).join(", "))),
        None => Ok(None),
    }
}

fn row(store: &TodoStore, todo: &Todo, with_description: bool) -> Value {
    let mut row = json!({
        "id": store.display_id(todo),
        "title": todo.title,
        "status": todo.status.key(),
        "priority": todo.priority.key(),
        "labels": todo.labels,
        "due": todo.due,
        "threadId": todo.thread_id,
    });
    if with_description {
        row["description"] = json!(todo.description);
    }
    row
}

fn checked_due(due: &str) -> Result<Option<String>, String> {
    let due = due.trim();
    if due.is_empty() {
        return Ok(None);
    }
    if is_valid_date(due) { Ok(Some(due.to_string())) } else { Err("due must be YYYY-MM-DD, or empty to clear".to_string()) }
}

fn handle(name: &str, arguments: &Value) -> Result<Value, String> {
    let folder = text(arguments, "folder").ok_or("folder is required")?;
    let mut store = TodoStore::load(&folder);
    match name {
        "todo_list" => {
            let filter = Filter { status: status_of(arguments)?, priority: priority_of(arguments)?, label: text(arguments, "label"), query: text(arguments, "query").unwrap_or_default() };
            let open_only = arguments.get("open_only").and_then(Value::as_bool).unwrap_or(false);
            let with_description = arguments.get("with_description").and_then(Value::as_bool).unwrap_or(false);
            let todos: Vec<Value> = store.filtered(&filter).into_iter().filter(|todo| !open_only || todo.status.is_open()).map(|todo| row(&store, todo, with_description)).collect();
            Ok(json!({ "total": todos.len(), "todos": todos }))
        }
        "todo_add" => {
            let title = text(arguments, "title").filter(|title| !title.trim().is_empty()).ok_or("title is required")?;
            let (status, priority) = (status_of(arguments)?, priority_of(arguments)?);
            let due = text(arguments, "due").map(|due| checked_due(&due)).transpose()?.flatten();
            let id = store.add(&title);
            if let Some(todo) = store.get_mut(id) {
                todo.description = text(arguments, "description").unwrap_or_default();
                todo.status = status.unwrap_or_default();
                todo.priority = priority.unwrap_or_default();
                todo.labels = labels_of(arguments).unwrap_or_default();
                todo.due = due;
            }
            store.save();
            let todo = store.get(id).ok_or("todo was not saved")?;
            Ok(row(&store, todo, true))
        }
        "todo_update" => {
            let wanted = text(arguments, "id").ok_or("id is required, like MIR-12")?;
            let id = store.parse_id(&wanted).filter(|id| store.get(*id).is_some()).ok_or_else(|| format!("no todo {wanted}"))?;
            let (status, priority) = (status_of(arguments)?, priority_of(arguments)?);
            let due = text(arguments, "due").map(|due| checked_due(&due)).transpose()?;
            let done = arguments.get("done").and_then(Value::as_bool);
            let todo = store.get_mut(id).ok_or("todo is gone")?;
            if let Some(title) = text(arguments, "title").filter(|title| !title.trim().is_empty()) {
                todo.title = title.trim().to_string();
            }
            if let Some(description) = text(arguments, "description") {
                todo.description = description;
            }
            if let Some(status) = status {
                todo.status = status;
            }
            if let Some(done) = done {
                todo.status = if done { Status::Done } else { Status::Todo };
            }
            if let Some(priority) = priority {
                todo.priority = priority;
            }
            if let Some(labels) = labels_of(arguments) {
                todo.labels = labels;
            }
            if let Some(due) = due {
                todo.due = due;
            }
            store.save();
            let todo = store.get(id).ok_or("todo is gone")?;
            Ok(row(&store, todo, true))
        }
        other => Err(format!("unknown todo tool {other}")),
    }
}
