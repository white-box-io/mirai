use crate::{uri_to_path, LspClient};
use lsp_types::{Range, SymbolKind};
use serde_json::Value;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub struct WorkspaceSymbolHit {
    pub name: String,
    pub kind: SymbolKind,
    pub container: Option<String>,
    pub path: PathBuf,
    pub range: Option<Range>,
}

pub(crate) fn request(client: &LspClient, query: &str) -> Result<Vec<WorkspaceSymbolHit>, String> {
    let value = client.request("workspace/symbol", serde_json::json!({ "query": query }))?;
    parse_response(value)
}

fn parse_response(value: Value) -> Result<Vec<WorkspaceSymbolHit>, String> {
    let items = value.as_array().ok_or_else(|| "unexpected answer: workspace symbols must be an array".to_string())?;
    Ok(items.iter().filter_map(parse_item).collect())
}

fn parse_item(value: &Value) -> Option<WorkspaceSymbolHit> {
    let name = value.get("name")?.as_str()?.to_string();
    let kind = serde_json::from_value::<SymbolKind>(value.get("kind")?.clone()).ok()?;
    let container = value.get("containerName").and_then(Value::as_str).map(str::to_string);
    let location = value.get("location");
    let (uri, range) = if let Some(location) = location {
        (location.get("uri")?.as_str()?, location.get("range").and_then(|range| serde_json::from_value::<Range>(range.clone()).ok()))
    } else {
        (value.get("uri")?.as_str()?, None)
    };
    Some(WorkspaceSymbolHit { name, kind, container, path: uri_to_path(uri)?, range })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_symbol_information_and_workspace_symbol_shapes() {
        let value = serde_json::json!([
            {"name":"old","kind":12,"containerName":"C","location":{"uri":"file:///tmp/a.rs","range":{"start":{"line":1,"character":2},"end":{"line":1,"character":5}}}},
            {"name":"new","kind":5,"location":{"uri":"file:///tmp/b.rs"}}
        ]);
        let hits = parse_response(value).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].range.as_ref().unwrap().start.line, 1);
        assert_eq!(hits[1].path, PathBuf::from("/tmp/b.rs"));
        assert!(hits[1].range.is_none());
    }
}
