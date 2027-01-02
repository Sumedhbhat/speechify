use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Reading {
    pub side: String,
    pub round: usize,
    pub slot: usize,
    pub item: String,
    pub metric: String,
    pub value: f64,
}
