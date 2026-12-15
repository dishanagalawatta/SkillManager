use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

macro_rules! id_newtype {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub Uuid);

        impl $name {
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    };
}

id_newtype!(
    ProjectId,
    "Stable identifier of a user-registered project directory."
);
id_newtype!(
    CollectionId,
    "Stable identifier of a named group of projects."
);
id_newtype!(
    SkillId,
    "Stable identifier of a discovered skill (one SKILL.md)."
);
id_newtype!(
    CommandId,
    "Stable identifier of a user-defined command bundle."
);
id_newtype!(TaskId, "Stable identifier of a project task.");
id_newtype!(
    PackageId,
    "Stable identifier of an installed skill package."
);
id_newtype!(SnapId, "Stable identifier of a saved screenshot snap.");

/// A repository the user manages skills for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub path: PathBuf,
    #[serde(default)]
    pub alias: Option<String>,
}

/// A named grouping of projects (e.g. "work", "oss").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    pub id: CollectionId,
    pub name: String,
}

/// Inventory row for one discovered `SKILL.md`. The file on disk remains the
/// source for skill *content*; this row (plus `UserSkillState`) is the index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillMeta {
    pub id: SkillId,
    pub canonical_path: PathBuf,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Frontmatter `category:` (empty in storage means uncategorised;
    /// the UI groups these under "General").
    #[serde(default)]
    pub category: String,
}

/// User-owned state about a skill, independent of discovery.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UserSkillState {
    pub skill_id: SkillId,
    #[serde(default)]
    pub starred: bool,
    #[serde(default)]
    pub archived: bool,
    /// Free-form JSON annotations (points/redactions), owned by the same
    /// features that render them (inspector/snap).
    #[serde(default)]
    pub annotations: serde_json::Value,
}

/// A user-defined command bundle that carries a set of skills.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Command {
    pub id: CommandId,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: TaskId,
    pub project_id: ProjectId,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub sort: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Package {
    pub id: PackageId,
    pub name: String,
    pub source_url: String,
    #[serde(default)]
    pub version: Option<String>,
}
