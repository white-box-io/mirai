use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrLink { pub number: u64, pub url: String, pub branch: String, pub folder: String }
