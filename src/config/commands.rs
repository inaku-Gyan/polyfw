use std::collections::BTreeMap;

use crate::InternalResult;

use super::model::{CommandConfig, Registry};
use super::valid_name;

impl Registry {
    pub(super) fn validate_commands(&self) -> InternalResult<()> {
        let mut aliases = BTreeMap::new();
        for (name, command) in &self.commands {
            for alias in &command.aliases {
                if !valid_name(alias) {
                    return Err(format!("command {name} has an invalid alias {alias:?}").into());
                }
                if self.commands.contains_key(alias) {
                    return Err(format!(
                        "command {name} alias {alias:?} conflicts with command {alias}"
                    )
                    .into());
                }
                if let Some(owner) = aliases.insert(alias, name) {
                    if owner == name {
                        return Err(format!("command {name} has duplicate alias {alias:?}").into());
                    }
                    return Err(format!(
                        "command {name} alias {alias:?} is already used by command {owner}"
                    )
                    .into());
                }
            }
            command.validate_body(name)?;
        }
        for (builtin, name) in &self.config.command_overrides {
            if !self.commands.contains_key(name) {
                return Err(format!(
                    "config.command-overrides.{} refers to unknown project command {name:?}. Use a primary name from [commands]",
                    builtin.name()
                )
                .into());
            }
        }
        self.command_order(self.commands.keys().map(String::as_str))?;
        Ok(())
    }

    // Visit each command once, children before parents. An explicit stack keeps even
    // deeply nested configurations independent of the host thread's stack size.
    pub(crate) fn command_order<'a>(
        &'a self,
        roots: impl IntoIterator<Item = &'a str>,
    ) -> InternalResult<Vec<&'a str>> {
        enum Visit {
            Active(usize),
            Done,
        }
        let mut order = Vec::new();
        let mut visited = BTreeMap::new();
        for root in roots {
            if visited.contains_key(root) {
                continue;
            }
            let mut stack = vec![(root, self.commands[root].references())];
            visited.insert(root, Visit::Active(0));
            while let Some((name, children)) = stack.last_mut() {
                let Some((field, child)) = children.next() else {
                    visited.insert(*name, Visit::Done);
                    order.push(*name);
                    stack.pop();
                    continue;
                };
                match visited.get(child) {
                    Some(Visit::Done) => continue,
                    Some(Visit::Active(start)) => {
                        let mut cycle: Vec<_> =
                            stack[*start..].iter().map(|(name, _)| *name).collect();
                        cycle.push(child);
                        return Err(format!("command cycle: {}", cycle.join(" -> ")).into());
                    }
                    None => {}
                }
                let command = self.commands.get(child).ok_or_else(|| {
                    format!("command {name} {field} refers to unknown project command {child:?}. Use primary names from [commands]")
                })?;
                visited.insert(child, Visit::Active(stack.len()));
                stack.push((child, command.references()));
            }
        }
        Ok(order)
    }
}

impl CommandConfig {
    pub(crate) fn references(&self) -> impl Iterator<Item = (&'static str, &str)> {
        self.pre
            .iter()
            .map(|id| ("pre", id.as_str()))
            .chain(self.steps.iter().flatten().map(|id| ("steps", id.as_str())))
            .chain(self.post.iter().map(|id| ("post", id.as_str())))
    }

    fn validate_body(&self, name: &str) -> InternalResult<()> {
        let program = match (&self.program, &self.steps) {
            (Some(program), None) => program,
            (None, Some(steps)) => {
                if steps.is_empty() {
                    return Err(format!("command {name} steps must be a non-empty array").into());
                }
                if self.args.is_some() || self.env.is_some() || self.working_dir.is_some() {
                    return Err(format!(
                        "command {name} with steps cannot set args, env or working-dir"
                    )
                    .into());
                }
                return Ok(());
            }
            _ => {
                return Err(
                    format!("command {name} must define exactly one of program or steps").into(),
                );
            }
        };
        if program.trim().is_empty() || program.contains('\0') {
            return Err(format!("command {name} has an empty or invalid program").into());
        }
        if self
            .working_dir
            .as_ref()
            .is_some_and(|dir| dir.trim().is_empty() || dir.contains('\0'))
        {
            return Err(format!("command {name} has an empty or invalid working-dir").into());
        }
        for (key, _) in self.env.iter().flatten() {
            if key.is_empty() || key.contains(['=', '\0']) {
                return Err(
                    format!("command {name} has an invalid environment key {key:?}").into(),
                );
            }
        }
        Ok(())
    }
}
