use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use crate::cargo::model::Selection;
use crate::cargo::runner::{firmware_elf_path, firmware_target_dir};
use crate::{Error, ErrorKind, Profile, Result};

use super::Context;

pub(super) fn validate_build_artifacts(selections: &[Selection]) -> Result<()> {
    let mut images = BTreeMap::new();
    for selection in selections {
        let path = firmware_elf_path(selection, None);
        let other = images
            .entry(path_for_comparison(&path))
            .or_insert(selection);
        if !same_image(selection, other) {
            return Err(ambiguous_image(selection, &path, &[image_label(other)]));
        }
    }
    Ok(())
}

impl Context {
    pub(super) fn validate_artifact(&self, selection: &Selection, path: &Path) -> Result<()> {
        let resolved_path = path_for_comparison(path);
        let mut conflicts = Vec::new();
        for id in self.registry.firmwares.keys() {
            let mut other = self.selection(id)?;
            for profile in comparison_profiles(&other, selection.profile.as_ref()) {
                other.profile = Some(profile);
                if same_image(selection, &other) {
                    continue;
                }
                let other_path = firmware_elf_path(&other, None);
                if other_path == path || path_for_comparison(&other_path) == resolved_path {
                    conflicts.push(image_label(&other));
                }
            }
        }
        if conflicts.is_empty() {
            return Ok(());
        }
        Err(ambiguous_image(selection, path, &conflicts))
    }
}

fn comparison_profiles(selection: &Selection, requested: Option<&Profile>) -> Vec<Profile> {
    let mut profiles = BTreeMap::new();
    for name in ["dev", "release"] {
        let profile = name
            .parse::<Profile>()
            .expect("valid built-in profile name");
        profiles.insert(profile.directory().to_owned(), profile);
    }
    if let Some(profile) = requested {
        profiles.insert(profile.directory().to_owned(), profile.clone());
    }

    // Custom profiles can come from Cargo configuration as well as the workspace manifest.
    if let Ok(entries) = firmware_target_dir(selection).read_dir() {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if let Some(name) = name.to_str()
                && let Ok(profile) = name.parse::<Profile>()
                && profile.directory() == name
                && entry.path().is_dir()
            {
                profiles.entry(name.to_owned()).or_insert(profile);
            }
        }
    }
    profiles.into_values().collect()
}

fn image_label(selection: &Selection) -> String {
    let profile = selection.profile.as_ref().map_or("dev", Profile::name);
    format!("`{}` (profile `{profile}`)", selection.id)
}

fn ambiguous_image(selection: &Selection, path: &Path, conflicts: &[String]) -> Error {
    Error::new(
        ErrorKind::AmbiguousArtifact,
        format!(
            "ambiguous firmware image at {}. Firmware {} shares this path with {} across \
             different Cargo builds or chips. Configure distinct `target-dir` values or restore \
             separate profile directories",
            path.display(),
            image_label(selection),
            conflicts.join(", ")
        ),
    )
}

fn same_image(left: &Selection, right: &Selection) -> bool {
    let left_build_dir = left
        .cargo
        .build_dir
        .as_deref()
        .unwrap_or(&left.cargo.target_dir);
    let right_build_dir = right
        .cargo
        .build_dir
        .as_deref()
        .unwrap_or(&right.cargo.target_dir);
    left.profile_directory() == right.profile_directory()
        && left.platform.chip == right.platform.chip
        && left.resolved_bin.package_id == right.resolved_bin.package_id
        && left.resolved_bin.name == right.resolved_bin.name
        && left.cargo.workspace == right.cargo.workspace
        && left.cargo.working_dir == right.cargo.working_dir
        && left.cargo.target == right.cargo.target
        && (left_build_dir == right_build_dir
            || path_for_comparison(left_build_dir) == path_for_comparison(right_build_dir))
}

fn path_for_comparison(path: &Path) -> PathBuf {
    // The editor can refer to an image before Cargo has created its output directories.
    let Some((ancestor, mut resolved)) = path
        .ancestors()
        .find_map(|ancestor| Some((ancestor, ancestor.canonicalize().ok()?)))
    else {
        return path.to_owned();
    };
    let tail = path.strip_prefix(ancestor).expect("ancestor is a prefix");
    for component in tail.components() {
        if component == Component::ParentDir {
            resolved.pop();
        } else {
            resolved.push(component.as_os_str());
            if let Ok(canonical) = resolved.canonicalize() {
                resolved = canonical;
            }
        }
    }
    resolved
}
