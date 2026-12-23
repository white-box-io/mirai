//! The Database page: connection and database pickers, a tab row (query, table, compare, pull, activity),
//! a card sidebar, a right drawer, query templates. Live stays read-only; local runs anything.
//! Settings → Databases (saved connections) lives in `connections`.

mod activity;
mod compare;
mod connections;
mod drawer;
mod import;
mod inputs;
mod loading;
mod page;
mod prelude;
mod pull;
mod query;
mod shell;
mod sidebar;
mod sql_schema;
mod state;
mod table_list;
mod table_menu;
mod templates;

pub(crate) use templates::keys::bind_keys;
#[cfg(test)]
pub(crate) use templates::keys::default_bindings;
pub(crate) use sql_schema::register_editor_schema_loader;
pub(crate) use inputs::{MysqlInputs, subscribe_database_pickers};
