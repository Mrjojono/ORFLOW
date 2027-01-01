//! How a run was asked for: by whom, and for which part of the pipeline. Kept in the history,
//! so that a run that stopped goes on the same way.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct How {
    /// What started it. None: the user.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<Cause>,
    /// Files whose change started it, from the folder of the project.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// None: the whole pipeline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<Part>,
    /// The run whose results are used by the steps of that part.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// The task it works on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<i64>,
    /// Steps that have test data give it instead of doing their work.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub samples: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cause {
    Schedule,
    Files,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub extent: Extent,
    /// Id of a step. Not one that a group runs.
    pub step: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Extent {
    /// The step and all it needs.
    Until,
    /// The step and all that follows, with the results of an earlier run.
    From,
    /// The step alone, with the results of an earlier run.
    Only,
}
