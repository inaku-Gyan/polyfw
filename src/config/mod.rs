pub(crate) mod local_dependencies;
pub(crate) mod model;
pub(crate) mod version;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::{Error, ErrorKind, InternalResult, Result};
use local_dependencies::LocalDependencies;
use model::Registry;

pub(crate) const REGISTRY_FILE: &str = "polyfw.toml";
pub(crate) const LOCAL_FILE: &str = "polyfw.local.toml";

/// Whether to apply the optional `polyfw.local.toml` beside the project configuration.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum LocalConfig {
    #[default]
    Load,
    Ignore,
}

/// Generates the JSON Schema for this release's project configuration.
pub fn configuration_schema() -> Result<String> {
    schema_source(&registry_schema())
}

/// Generates the JSON Schema for partial overrides in `polyfw.local.toml`.
pub fn local_configuration_schema() -> Result<String> {
    let mut schema = registry_schema();
    model::local_schema(&mut schema);
    schema_source(&schema)
}

fn registry_schema() -> schemars::Schema {
    schemars::generate::SchemaSettings::draft07()
        .into_generator()
        .into_root_schema_for::<Registry>()
}

fn schema_source(schema: &schemars::Schema) -> Result<String> {
    serde_json::to_string_pretty(schema)
        .map(|source| format!("{source}\n"))
        .map_err(|error| Error::new(ErrorKind::Configuration, error))
}

/// Writes the configuration schema, creating its parent directories as needed.
pub fn write_configuration_schema(path: impl AsRef<Path>) -> Result<()> {
    crate::files::replace(path.as_ref(), configuration_schema()?.as_bytes())
        .map_err(|error| Error::new(ErrorKind::Configuration, error))
}

/// Writes the local override schema, creating its parent directories as needed.
pub fn write_local_configuration_schema(path: impl AsRef<Path>) -> Result<()> {
    crate::files::replace(path.as_ref(), local_configuration_schema()?.as_bytes())
        .map_err(|error| Error::new(ErrorKind::Configuration, error))
}

impl Registry {
    pub(crate) fn load(root: &Path, local: LocalConfig) -> Result<Self> {
        let path = root.join(REGISTRY_FILE);
        let source = fs::read_to_string(&path).map_err(|error| {
            Error::context(
                ErrorKind::Configuration,
                format!("could not read {}", path.display()),
                error,
            )
        })?;
        let document = version::preflight(&source, &path)
            .map_err(|error| Error::new(ErrorKind::Configuration, error))?;
        let registry: Self = toml::from_str(&source).map_err(|error| {
            Error::context(
                ErrorKind::Configuration,
                format!("invalid registry {}", path.display()),
                error,
            )
        })?;
        registry
            .validate_structure(root)
            .map_err(|error| Error::new(ErrorKind::Configuration, error))?;
        if local == LocalConfig::Ignore {
            return Ok(registry);
        }
        let path = root.join(LOCAL_FILE);
        let overrides = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(registry),
            Err(error) => {
                return Err(Error::context(
                    ErrorKind::Configuration,
                    format!("could not read {}", path.display()),
                    error,
                ));
            }
        };
        Self::with_overrides(root, document, &overrides).map_err(|error| {
            Error::context(
                ErrorKind::Configuration,
                format!("invalid overrides in {}", path.display()),
                error,
            )
        })
    }

    fn with_overrides(
        root: &Path,
        mut document: toml::Table,
        source: &str,
    ) -> InternalResult<Self> {
        let overrides: toml::Table = toml::from_str(source)?;
        for field in model::VERSION_FIELDS {
            if overrides.contains_key(field) {
                return Err(format!("{field} can only be set in {REGISTRY_FILE}").into());
            }
        }
        for group in ["platforms", "firmwares"] {
            if let Some(entries) = overrides.get(group).and_then(toml::Value::as_table) {
                for id in entries.keys() {
                    if document[group].get(id).is_none() {
                        return Err(
                            format!("{group}.{id} is not registered in {REGISTRY_FILE}").into()
                        );
                    }
                }
            }
        }
        merge(&mut document, overrides);
        let registry: Self = document.try_into()?;
        registry.validate_structure(root)?;
        Ok(registry)
    }

    pub(crate) fn validate_structure(&self, root: &Path) -> InternalResult<()> {
        version::check(
            &self.config_version,
            &self.min_polyfw_version,
            &root.join(REGISTRY_FILE),
        )?;
        LocalDependencies::new(root, &self.config.local_dependencies)?;
        if self.platforms.is_empty() {
            return Err("registry has no platforms".into());
        }
        if self.firmwares.is_empty() {
            return Err("registry has no firmwares".into());
        }
        for name in self
            .platforms
            .keys()
            .chain(self.firmwares.keys())
            .chain(self.commands.keys())
        {
            if !valid_name(name) {
                return Err(format!("invalid registry name: {name}").into());
            }
        }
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
            if command.program.trim().is_empty() || command.program.contains('\0') {
                return Err(format!("command {name} has an empty or invalid program").into());
            }
            if command
                .working_dir
                .as_ref()
                .is_some_and(|dir| dir.trim().is_empty() || dir.contains('\0'))
            {
                return Err(format!("command {name} has an empty or invalid working-dir").into());
            }
            for key in command.env.keys() {
                if key.is_empty() || key.contains(['=', '\0']) {
                    return Err(
                        format!("command {name} has an invalid environment key {key:?}").into(),
                    );
                }
            }
        }
        for (id, platform) in &self.platforms {
            for (field, value) in [("target", &platform.target), ("chip", &platform.chip)] {
                if value.trim().is_empty() {
                    return Err(format!("platform {id} has empty {field}").into());
                }
            }
            validate_directories(
                id,
                [
                    &platform.working_dir,
                    &platform.build_dir,
                    &platform.target_dir,
                ],
            )?;
        }
        for (id, firmware) in &self.firmwares {
            if !self.platforms.contains_key(&firmware.platform) {
                return Err(format!(
                    "firmware {id} refers to unknown platform {}",
                    firmware.platform
                )
                .into());
            }
            validate_directories(
                id,
                [
                    &firmware.working_dir,
                    &firmware.build_dir,
                    &firmware.target_dir,
                ],
            )?;
        }
        Ok(())
    }
}

fn merge(base: &mut toml::Table, overrides: toml::Table) {
    for (key, value) in overrides {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(table)), toml::Value::Table(fields)) => merge(table, fields),
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

fn validate_directories(id: &str, values: [&Option<String>; 3]) -> InternalResult<()> {
    for value in values.into_iter().flatten() {
        if value.trim().is_empty() || value.contains('\0') {
            return Err(format!("{id} has an empty or invalid directory value").into());
        }
    }
    Ok(())
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.as_bytes()[0].is_ascii_lowercase()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !name.ends_with('-')
        && !name.contains("--")
}

#[cfg(test)]
mod tests {
    use super::valid_name;

    #[test]
    fn the_local_schema_makes_settings_optional_and_excludes_version_declarations() {
        let source = super::local_configuration_schema().unwrap();
        assert_eq!(
            source,
            include_str!("../../assets/polyfw.local.schema.json")
        );
        let schema: serde_json::Value = serde_json::from_str(&source).unwrap();
        assert!(
            schema["$id"]
                .as_str()
                .unwrap()
                .ends_with("/assets/polyfw.local.schema.json")
        );
        assert_eq!(schema["additionalProperties"], false);
        for key in super::model::VERSION_FIELDS {
            assert!(schema["properties"].get(key).is_none());
        }
        assert!(schema.get("required").is_none());
        assert!(schema["definitions"]["Firmware"].get("required").is_none());
        assert!(schema["definitions"]["Platform"].get("required").is_none());
    }

    #[test]
    fn registry_names_are_lowercase_slug_names() {
        assert!(valid_name("sentry-chassis"));
        assert!(valid_name("bringup-dm-mc02"));
        assert!(!valid_name("Sentry"));
        assert!(!valid_name("sentry--chassis"));
        assert!(!valid_name("sentry-"));
    }
}
