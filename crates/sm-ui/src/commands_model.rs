//! View-model for command bundles on the QuickCopy page (lane 04d
//! follow-up, spec F4): named bundles of skills carried together.
//!
//! Driven by the small [`CommandsSource`] trait defined here. The
//! production implementation is
//! `crate::store_source::StoreCommandsSource` (merges via
//! `sm_core::commands::plan_carry`); [`InMemoryCommandsSource`] is
//! the DEMO fake for tests/dev. Everything is pure/headless — no
//! widgets, no clipboard.

/// One command bundle row (skills in carry order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRow {
    pub id: String,
    pub name: String,
    pub skill_ids: Vec<String>,
}

impl CommandRow {
    pub fn new(id: &str, name: &str, skill_ids: Vec<String>) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            skill_ids,
        }
    }
}

/// Data source for the QuickCopy "Commands" section.
///
/// Errors are `String` (verbatim-displayable in the status line).
pub trait CommandsSource {
    /// All commands, in display order (sorted by name).
    fn commands(&self) -> Vec<CommandRow>;

    /// Create a command (name trimmed, non-empty). Returns its id.
    fn create_command(&mut self, name: &str) -> Result<String, String>;

    /// Merge `skill_ids` into a command's skills (existing order
    /// preserved, incoming de-duplicated — `plan_carry` semantics).
    fn add_skills(&mut self, command_id: &str, skill_ids: &[String]) -> Result<(), String>;

    /// Remove one skill from a command.
    fn remove_skill(&mut self, command_id: &str, skill_id: &str) -> Result<(), String>;
}

/// DEMO ONLY — in-memory [`CommandsSource`] fake.
///
/// Merge semantics mirror `sm_core::commands::plan_carry` exactly
/// (existing verbatim, then incoming not already present, deduped
/// within incoming) implemented over string ids — the fake's skill
/// ids are slugs, not UUIDs, so it cannot call the typed core fn;
/// the Store-backed impl uses the real `plan_carry`.
#[derive(Debug, Default)]
pub struct InMemoryCommandsSource {
    commands: Vec<CommandRow>,
    next_id: usize,
}

impl InMemoryCommandsSource {
    pub fn new() -> Self {
        Self::default()
    }

    /// Demo seed: one command carrying one demo skill.
    pub fn demo() -> Self {
        Self {
            commands: vec![CommandRow::new(
                "demo-command-1",
                "Daily driver",
                vec!["commit-messages".to_string()],
            )],
            next_id: 1,
        }
    }
}

impl CommandsSource for InMemoryCommandsSource {
    fn commands(&self) -> Vec<CommandRow> {
        self.commands.clone()
    }

    fn create_command(&mut self, name: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Command name must not be empty.".to_string());
        }
        self.next_id += 1;
        let id = format!("demo-command-{}", self.next_id);
        self.commands.push(CommandRow {
            id: id.clone(),
            name: name.to_string(),
            skill_ids: Vec::new(),
        });
        Ok(id)
    }

    fn add_skills(&mut self, command_id: &str, skill_ids: &[String]) -> Result<(), String> {
        let Some(command) = self.commands.iter_mut().find(|c| c.id == command_id) else {
            return Err(format!("command not found: {command_id}"));
        };
        for skill_id in skill_ids {
            if !command.skill_ids.contains(skill_id) {
                command.skill_ids.push(skill_id.clone());
            }
        }
        Ok(())
    }

    fn remove_skill(&mut self, command_id: &str, skill_id: &str) -> Result<(), String> {
        let Some(command) = self.commands.iter_mut().find(|c| c.id == command_id) else {
            return Err(format!("command not found: {command_id}"));
        };
        command.skill_ids.retain(|id| id != skill_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_create_add_dedup_remove_roundtrip() {
        let mut source = InMemoryCommandsSource::demo();
        assert_eq!(source.commands().len(), 1);
        assert_eq!(source.commands()[0].skill_ids, ["commit-messages"]);

        assert!(source.create_command("   ").is_err());
        let id = source.create_command("  Release bundle  ").unwrap();
        let created = source.commands().into_iter().find(|c| c.id == id).unwrap();
        assert_eq!(created.name, "Release bundle", "stored trimmed");
        assert!(created.skill_ids.is_empty());

        // plan_carry semantics: existing first, incoming deduped both
        // against existing and within itself, order preserved.
        source
            .add_skills(&id, &["b".to_string(), "a".to_string(), "b".to_string()])
            .unwrap();
        source
            .add_skills(&id, &["a".to_string(), "c".to_string()])
            .unwrap();
        let command = source.commands().into_iter().find(|c| c.id == id).unwrap();
        assert_eq!(command.skill_ids, ["b", "a", "c"]);

        source.remove_skill(&id, "a").unwrap();
        let command = source.commands().into_iter().find(|c| c.id == id).unwrap();
        assert_eq!(command.skill_ids, ["b", "c"]);

        // Unknown command errors verbatim; removing an absent skill
        // from a known command is a no-op Ok.
        assert!(source.add_skills("nope", &["x".to_string()]).is_err());
        assert!(source.remove_skill("nope", "x").is_err());
        source.remove_skill(&id, "not-present").unwrap();
    }
}
