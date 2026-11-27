use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub fn install(root: &Path) -> (OsString, PathBuf) {
    let tools = root.join("tools");
    fs::create_dir(&tools).unwrap();
    let probe = tools.join("probe-rs");
    fs::write(
        &probe,
        r#"#!/bin/sh
printf '%s\0' "$(pwd -P)" "$@" > "$POLYFW_TEST_PROBE_LOG"
exit "${POLYFW_TEST_PROBE_STATUS:-0}"
"#,
    )
    .unwrap();
    fs::set_permissions(probe, fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let path =
        std::env::join_paths(std::iter::once(tools).chain(std::env::split_paths(&path))).unwrap();
    (path, root.join("probe-args"))
}
