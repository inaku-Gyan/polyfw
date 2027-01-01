use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const REGISTRY_NAME_PATTERN: &str = "^[a-z][a-z0-9]*(-[a-z0-9]+)*$";

pub(super) const VERSION_FIELDS: [&str; 2] = ["config-version", "min-polyfw-version"];

// A local file supplies only the fields it replaces. Keep their types and descriptions
// in sync with the registry without maintaining a second set of partial model types.
pub(super) fn local_schema(schema: &mut schemars::Schema) {
    fn partial(schema: &mut schemars::Schema) {
        for key in ["required", "minProperties", "default"] {
            schema.remove(key);
        }
        schemars::transform::transform_subschemas(&mut partial, schema);
    }
    partial(schema);
    schema.insert(
        "$id".into(),
        concat!(
            "https://raw.githubusercontent.com/inaku-Gyan/polyfw/v",
            env!("CARGO_PKG_VERSION"),
            "/assets/polyfw.local.schema.json"
        )
        .into(),
    );
    schema.insert("title".into(), "polyfw local overrides".into());
    schema.insert("description".into(),
        "Optional overrides for polyfw.toml. Platform and firmware IDs must already exist in the project.".into());
    let fields = schema
        .get_mut("properties")
        .and_then(|v| v.as_object_mut())
        .expect("registry schema has properties");
    for key in VERSION_FIELDS {
        fields.remove(key);
    }
}

/// Project configuration for registered embedded firmware.
/// Cargo metadata additionally validates firmware workspace membership and binary targets at runtime.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "polyfw registry", extend(
    "$id" = concat!(
        "https://raw.githubusercontent.com/inaku-Gyan/polyfw/v",
        env!("CARGO_PKG_VERSION"),
        "/assets/polyfw.schema.json"
    )
))]
pub(crate) struct Registry {
    /// Full polyfw release version whose configuration contract this file follows.
    /// Includes any prerelease suffix. Does not change merely because a newer CLI runs.
    #[serde(rename = "config-version")]
    pub(crate) config_version: String,
    /// Oldest polyfw CLI release expected to interpret and execute this configuration
    /// correctly. Must not exceed config-version. The CLI also checks its own
    /// oldest supported configuration version before loading the registry.
    #[serde(rename = "min-polyfw-version")]
    pub(crate) min_polyfw_version: String,

    /// Optional tool settings; omitted values keep their defaults.
    #[serde(default)]
    pub(crate) config: Config,

    /// Literal string values available as `${vars.NAME}` in command templates.
    #[serde(default)]
    pub(crate) vars: BTreeMap<String, String>,
    /// Project commands available by name or alias through `plfw exec NAME`.
    #[serde(default)]
    #[schemars(extend("propertyNames" = {"type": "string", "pattern": REGISTRY_NAME_PATTERN}))]
    pub(crate) commands: BTreeMap<String, CommandConfig>,

    /// Reusable hardware/compiler settings, keyed by platform ID such as demo-board.
    #[schemars(extend("minProperties" = 1, "propertyNames" = {
        "type": "string",
        "description": "ID starting with a lowercase letter, followed by lowercase letters, digits or single hyphens.",
        "pattern": REGISTRY_NAME_PATTERN,
    }))]
    pub(crate) platforms: BTreeMap<String, Platform>,
    /// Selectable software entries, keyed by firmware ID such as `led-demo` or `buzzer-demo`.
    #[schemars(extend("minProperties" = 1, "propertyNames" = {
        "type": "string",
        "description": "ID starting with a lowercase letter, followed by lowercase letters, digits or single hyphens.",
        "pattern": REGISTRY_NAME_PATTERN,
    }))]
    pub(crate) firmwares: BTreeMap<String, Firmware>,
}

/// A project command has either a program or a non-empty list of steps. References in
/// pre, steps and post must use primary command names. Repeated references run each time.
#[derive(Clone, Debug, Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
// Keep the exclusions in both branches when local_schema strips the required fields.
#[schemars(extend("anyOf" = [
    {"required": ["program"], "properties": {"steps": false}},
    {"required": ["steps"], "properties": {
        "program": false, "args": false, "env": false, "working-dir": false
    }}
]))]
pub(crate) struct CommandConfig {
    /// Optional description shown by `plfw exec --list`.
    pub(crate) description: Option<String>,
    /// One alias or an array of aliases. Names and aliases must be unique across project
    /// commands. A local override replaces all aliases. Use an empty array to clear them.
    #[serde(default, rename = "alias", deserialize_with = "deserialize_names")]
    #[schemars(schema_with = "alias_schema")]
    pub(crate) aliases: Vec<String>,
    /// One project command or a list to run in order before the program or steps.
    /// A local override replaces the entire list. Use an empty array to clear it.
    #[serde(default, deserialize_with = "deserialize_names")]
    #[schemars(schema_with = "names_schema")]
    pub(crate) pre: Vec<String>,
    /// One project command or a list to run in order after the program or steps succeed.
    /// A local override replaces the entire list. Use an empty array to clear it.
    #[serde(default, deserialize_with = "deserialize_names")]
    #[schemars(schema_with = "names_schema")]
    pub(crate) post: Vec<String>,
    /// Run these project commands in order, stopping on failure. Replaces program.
    /// A local override replaces the entire list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Vec<String>", extend("minItems" = 1, "items" = {
        "type": "string", "pattern": REGISTRY_NAME_PATTERN
    }))]
    pub(crate) steps: Option<Vec<String>>,
    /// Executable name on PATH or path relative to the project root or absolute.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "String")]
    pub(crate) program: Option<String>,
    /// Each string supplies one argument. No shell splitting or quoting is applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Vec<String>")]
    pub(crate) args: Option<Vec<String>>,
    /// Additional environment variables. Values support templates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "BTreeMap<String, String>")]
    pub(crate) env: Option<BTreeMap<String, String>>,
    /// Child working directory, absolute or relative to the project root. Defaults to the root.
    pub(crate) working_dir: Option<String>,
    /// Accept firmware, profile and --select arguments and allow an interactive firmware picker.
    /// Only the entry command controls this choice. All steps share the same selection.
    /// By default a template needing firmware data requires a saved selection.
    #[serde(default)]
    pub(crate) allow_selection_args: bool,
}

fn deserialize_names<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged, expecting = "a command name or an array of names")]
    enum Names {
        One(String),
        Many(Vec<String>),
    }
    Ok(match Names::deserialize(deserializer)? {
        Names::One(name) => vec![name],
        Names::Many(names) => names,
    })
}

fn name_or_list(unique: bool) -> schemars::Schema {
    let name = serde_json::json!({"type": "string", "pattern": REGISTRY_NAME_PATTERN});
    schemars::json_schema!({
        "oneOf": [name, {"type": "array", "items": name, "uniqueItems": unique}]
    })
}

fn names_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    name_or_list(false)
}

fn alias_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    name_or_list(true)
}

/// Project-wide checking and editor settings.
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Config {
    /// Directory globs selecting reachable path packages for fmt, lint, test, verify
    /// and detailed info. Defaults to `["./**"]`; `[]` selects no dependency packages.
    /// The firmware itself is always included; registry and Git dependencies are excluded.
    ///
    /// Match each package's canonical Cargo.toml directory. Relative patterns start
    /// beside polyfw.toml; absolute paths and leading `..` can include external packages.
    /// `shared` matches only that directory, `shared/*` its immediate children, and
    /// `shared/**` the directory and all descendants. Literal prefixes are canonicalized;
    /// `..` must precede wildcards. Unmatched valid patterns select nothing; invalid
    /// patterns are errors. These globs select checks, not Cargo's dependency builds.
    #[serde(rename = "local-dependencies")]
    pub(crate) local_dependencies: Vec<String>,
    /// Redirect a hardware command and its CLI aliases to a primary name in [commands].
    /// Set a key to false to restore its built-in behavior, including in polyfw.local.toml.
    #[serde(
        rename = "command-overrides",
        deserialize_with = "deserialize_command_overrides"
    )]
    #[schemars(with = "BTreeMap<HardwareCommand, CommandOverride>")]
    pub(crate) command_overrides: BTreeMap<HardwareCommand, String>,
    /// Editor-file management when saving or clearing firmware selection.
    pub(crate) vscode: VscodeConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            local_dependencies: vec!["./**".into()],
            command_overrides: BTreeMap::new(),
            vscode: VscodeConfig::default(),
        }
    }
}

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub(crate) enum HardwareCommand {
    Attach,
    Flash,
    Reset,
    Run,
}

impl HardwareCommand {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Attach => "attach",
            Self::Flash => "flash",
            Self::Reset => "reset",
            Self::Run => "run",
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged, expecting = "a primary project command name or false")]
enum CommandOverride {
    Name(#[schemars(extend("pattern" = REGISTRY_NAME_PATTERN))] String),
    Flag(#[schemars(extend("const" = false))] bool),
}

fn deserialize_command_overrides<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<HardwareCommand, String>, D::Error> {
    let overrides = BTreeMap::<HardwareCommand, CommandOverride>::deserialize(deserializer)?;
    let mut active = BTreeMap::new();
    for (builtin, value) in overrides {
        match value {
            CommandOverride::Name(name) => {
                active.insert(builtin, name);
            }
            // A local false replaces the shared name in the raw TOML before this pass.
            CommandOverride::Flag(false) => {}
            CommandOverride::Flag(true) => {
                return Err(serde::de::Error::custom(format!(
                    "config.command-overrides.{} must be a primary project command name or false",
                    builtin.name()
                )));
            }
        }
    }
    Ok(active)
}

/// VS Code launch-file generation settings.
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct VscodeConfig {
    /// Replace the entire `.vscode/launch.json` on selection save and delete it on clear.
    /// Defaults to true. Set false to leave editor files untouched, including existing
    /// files generated while this option was enabled.
    pub(crate) enabled: bool,
}

impl Default for VscodeConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Reusable hardware and compilation settings, independent of Cargo workspace ownership.
#[derive(Debug, Default, Deserialize, Clone, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Platform {
    /// Literal string values available as `${platform.vars.NAME}` for this platform.
    #[serde(default)]
    pub(crate) vars: BTreeMap<String, String>,
    /// Optional human-readable label for platform information, independent of firmware descriptions.
    pub(crate) description: Option<String>,
    /// Explicit Cargo compilation target, including host-tuple or a custom JSON target.
    pub(crate) target: String,
    /// probe-rs chip name for hardware commands and editor sessions, for example `STM32H723VGTx`.
    pub(crate) chip: String,
    /// Default Cargo working directory. Firmware may override it. Defaults to `"."` beside
    /// `polyfw.toml` when omitted at both levels; absolute paths and `..` are supported.
    #[serde(rename = "working-dir")]
    #[schemars(extend("default" = "."))]
    pub(crate) working_dir: Option<String>,
    /// Default intermediate/cache directory override (Cargo 1.91+). Omit at both levels
    /// to retain Cargo's configuration/environment defaults. Relative to `polyfw.toml`.
    #[serde(rename = "build-dir")]
    pub(crate) build_dir: Option<String>,
    /// Default final-output directory override. Omit at both levels for Cargo defaults.
    /// Relative to `polyfw.toml`, independently of `working-dir`.
    #[serde(rename = "target-dir")]
    pub(crate) target_dir: Option<String>,
}

/// A selectable software entry referring to one platform and Cargo package.
#[derive(Debug, Default, Deserialize, Clone, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Firmware {
    /// Literal string values available as `${firmware.vars.NAME}` for this firmware.
    #[serde(default)]
    pub(crate) vars: BTreeMap<String, String>,
    /// Optional human-readable label for firmware lists and the picker.
    /// Omission leaves the firmware without a description; it does not inherit the platform's.
    pub(crate) description: Option<String>,
    /// Platform ID declared in this registry's platforms table.
    pub(crate) platform: String,
    /// Cargo package name in the workspace discovered from the effective working directory.
    /// It must declare at least one firmware binary.
    pub(crate) package: String,
    /// Firmware binary target name. Omit only if the package declares exactly one binary,
    /// counting feature-gated binaries independently of Cargo's default-run setting.
    pub(crate) bin: Option<String>,
    /// Cargo working directory overriding the platform; relative to `polyfw.toml`.
    #[serde(rename = "working-dir")]
    pub(crate) working_dir: Option<String>,
    /// Intermediate/cache directory overriding the platform; relative to `polyfw.toml`.
    #[serde(rename = "build-dir")]
    pub(crate) build_dir: Option<String>,
    /// Final-output directory overriding the platform; relative to `polyfw.toml`.
    #[serde(rename = "target-dir")]
    pub(crate) target_dir: Option<String>,
}
