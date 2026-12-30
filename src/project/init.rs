use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::config::version::{CLI_VERSION, MIN_REQUIRED_CLI_VERSION};
use crate::config::{LOCAL_FILE, REGISTRY_FILE};
use crate::{BoxError, Error, InternalResult as Result};

use super::{
    context::exact_root,
    selection::{STATE_DIRECTORY, create_state_directory},
};

/// Paths prepared by initialization, including any preexisting state ignore file.
#[derive(Debug)]
#[non_exhaustive]
pub struct InitReport {
    pub configuration: PathBuf,
    pub state_ignore: PathBuf,
    pub state_ignore_created: bool,
    /// Project ignore file covering the optional local overrides.
    pub project_ignore: PathBuf,
    /// True if initialization added the local rule, including in a new file.
    pub project_ignore_updated: bool,
}

/// Creates a configuration template and prepares Git ignore rules in an exact directory.
pub fn initialize(root: impl AsRef<Path>) -> crate::Result<InitReport> {
    let root = exact_root(root.as_ref())?;
    run(&root).map_err(|error| Error::new(crate::ErrorKind::Initialization, error))
}

fn run(root: &Path) -> Result<InitReport> {
    let path = root.join(REGISTRY_FILE);
    // Reserve the configuration path before touching state to exclude concurrent initializers.
    let file = File::create_new(&path).map_err(|error| {
        if error.kind() == ErrorKind::AlreadyExists {
            format!(
                "{} already exists; move or remove it before running plfw init",
                path.display()
            )
        } else {
            format!("could not create {}: {error}", path.display())
        }
    })?;
    let state_directory = root.join(STATE_DIRECTORY);
    let ignore_path = state_directory.join(".gitignore");
    let project_ignore = root.join(".gitignore");
    let mut directory_created = false;
    let mut ignore_created = false;
    let result = (|| {
        directory_created = create_state_directory(&state_directory)?;
        if let Some(ignore) = create_state_ignore(&ignore_path)? {
            ignore_created = true;
            write_created_file(ignore, &ignore_path, b"*\n")?;
        }
        write_created_file(file, &path, template().as_bytes())?;
        // Update the user's file last so no later step can require undoing a successful edit.
        add_local_ignore(&project_ignore)
    })();
    let project_ignore_updated = result.map_err(|mut error| {
        if ignore_created {
            error = rollback(error, &ignore_path, fs::remove_file(&ignore_path));
        }
        if directory_created {
            error = rollback(error, &state_directory, fs::remove_dir(&state_directory));
        }
        rollback(error, &path, fs::remove_file(&path))
    })?;
    Ok(InitReport {
        configuration: path,
        state_ignore: ignore_path,
        state_ignore_created: ignore_created,
        project_ignore,
        project_ignore_updated,
    })
}

fn add_local_ignore(path: &Path) -> Result<bool> {
    let original = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => {
            fs::read(path).map_err(|error| format!("could not read {}: {error}", path.display()))?
        }
        Ok(_) => return Err(format!("{} must be a regular file", path.display()).into()),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let file = File::create_new(path)
                .map_err(|error| format!("could not create {}: {error}", path.display()))?;
            write_created_file(file, path, format!("/{LOCAL_FILE}\n").as_bytes())
                .map_err(|error| rollback(error, path, fs::remove_file(path)))?;
            return Ok(true);
        }
        Err(error) => return Err(format!("could not inspect {}: {error}", path.display()).into()),
    };
    if original.split(|&b| b == b'\n').any(|line| {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        line.strip_prefix(b"/").unwrap_or(line) == LOCAL_FILE.as_bytes()
    }) {
        return Ok(false);
    }
    let newline = if original.windows(2).any(|pair| pair == b"\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let separator = if original.is_empty() || original.ends_with(b"\n") {
        ""
    } else {
        newline
    };
    let mut file = File::options()
        .append(true)
        .open(path)
        .map_err(|error| format!("could not open {}: {error}", path.display()))?;
    if let Err(error) = file.write_all(format!("{separator}/{LOCAL_FILE}{newline}").as_bytes()) {
        let error = format!("could not update {}: {error}", path.display());
        file.set_len(original.len() as u64)
            .map_err(|rollback| format!("{error}. Could not undo append: {rollback}"))?;
        return Err(error.into());
    }
    Ok(true)
}

fn create_state_ignore(path: &Path) -> Result<Option<File>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(None),
        Ok(_) => Err(format!("{} must be a regular file", path.display()).into()),
        Err(error) if error.kind() == ErrorKind::NotFound => File::create_new(path)
            .map(Some)
            .map_err(|error| format!("could not create {}: {error}", path.display()).into()),
        Err(error) => Err(format!("could not inspect {}: {error}", path.display()).into()),
    }
}

fn write_created_file(mut file: File, path: &Path, contents: &[u8]) -> Result<()> {
    file.write_all(contents)
        .map_err(|error| format!("could not write {}: {error}", path.display()).into())
}

fn rollback(error: BoxError, path: &Path, result: io::Result<()>) -> BoxError {
    match result {
        Err(rollback) if rollback.kind() != ErrorKind::NotFound => format!(
            "{error}\nCould not remove {} during rollback: {rollback}",
            path.display()
        )
        .into(),
        _ => error,
    }
}

fn template() -> String {
    let source = format!(
        include_str!("../../assets/polyfw.toml"),
        CLI_VERSION = CLI_VERSION,
        MIN_REQUIRED_CLI_VERSION = MIN_REQUIRED_CLI_VERSION,
    );
    let (header, body) = source
        .split_once('\n')
        .expect("initialization template must contain a schema header and a body");
    assert!(
        header.starts_with("#:schema "),
        "initialization template must start with a schema directive"
    );
    format!(
        "#:schema https://raw.githubusercontent.com/inaku-Gyan/polyfw/v{CLI_VERSION}/assets/polyfw.schema.json\n{body}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::model::Registry;
    use crate::config::version;

    #[test]
    fn the_template_uses_the_release_contract_and_authoring_minimum() {
        let source = template();
        version::preflight(&source, Path::new("polyfw.toml")).unwrap();
        let registry: Registry = toml::from_str(&source).unwrap();
        assert_eq!(registry.config_version, CLI_VERSION);
        assert_eq!(registry.min_polyfw_version, MIN_REQUIRED_CLI_VERSION);

        let schema: serde_json::Value =
            serde_json::from_str(&crate::configuration_schema().unwrap()).unwrap();
        assert_eq!(
            source.lines().next().unwrap().strip_prefix("#:schema "),
            schema["$id"].as_str()
        );
    }
}
