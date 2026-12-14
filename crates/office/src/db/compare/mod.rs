//! Multi-database schema compare: differences, fix SQL, many-at-once.

pub mod differences;
pub mod fix_sql;
pub mod many;

pub use differences::{DiffKind, Difference, schema_differences};
pub use fix_sql::{column_definition, fix_sql};
pub use many::{compare_many, local_copy_age};
