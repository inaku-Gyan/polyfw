use std::fmt::Display;
use std::io::{self, IsTerminal};
use std::time::Duration;

use clap::ColorChoice;
use comfy_table::{Attribute, Cell, CellAlignment, ContentArrangement, Row, Table, presets};
use dialoguer::FuzzySelect;
use dialoguer::console::{self, Term, style, truncate_str};
use dialoguer::theme::ColorfulTheme;

use polyfw::{
    CommandSummary, FirmwareInfo, InitReport, PickRequest, Profile, ProgressEvent, ProjectInfo,
    StageKind, StageTarget,
};

pub(crate) struct Ui {
    unicode: bool,
    width: usize,
}

pub(crate) fn color_enabled(color: ColorChoice) -> bool {
    match color {
        ColorChoice::Always => true,
        ColorChoice::Never => false,
        ColorChoice::Auto => {
            io::stdout().is_terminal()
                && io::stderr().is_terminal()
                && std::env::var_os("NO_COLOR").is_none()
        }
    }
}

impl Ui {
    pub(crate) fn new(color: ColorChoice) -> Self {
        let stdout_is_terminal = io::stdout().is_terminal();
        let stderr_is_terminal = io::stderr().is_terminal();
        let enabled = color_enabled(color);
        console::set_colors_enabled(enabled);
        console::set_colors_enabled_stderr(enabled);

        Self {
            unicode: stdout_is_terminal && stderr_is_terminal,
            width: usize::from(Term::stdout().size().1).max(20),
        }
    }

    pub(crate) fn error(&self, error: &dyn Display) {
        eprintln!("{} {error}", style("error:").red().bold());
    }

    pub(crate) fn warning(&self, warning: &dyn Display) {
        eprintln!("{} {warning}", style("warning:").yellow().bold());
    }

    pub(crate) fn command_header(&self, index: usize, total: usize, name: &str) -> String {
        format!(
            "{} {}",
            style(format!("[{index}/{total}]")).cyan().bold(),
            style(name).bold()
        )
    }

    pub(crate) fn preview_command(&self, command: &std::process::Command, header: Option<&str>) {
        let indent = if let Some(header) = header {
            println!("{header}");
            "  "
        } else {
            ""
        };
        // Preserve argument boundaries without dumping the child's environment.
        println!("{indent}program = {:?}", command.get_program());
        println!(
            "{indent}args = {:?}",
            command.get_args().collect::<Vec<_>>()
        );
        println!(
            "{indent}working-dir = {:?}",
            command
                .get_current_dir()
                .expect("project command directory")
        );
    }

    pub(crate) fn initialized(&self, report: &InitReport) {
        println!(
            "{} {}",
            style("created").green().bold(),
            report.configuration.display()
        );
        if report.state_ignore_created {
            println!(
                "{} {}",
                style("created").green().bold(),
                report.state_ignore.display()
            );
        } else {
            println!(
                "Using existing ignore rules in {}.",
                report.state_ignore.display()
            );
        }
        if report.project_ignore_updated {
            println!(
                "Added /polyfw.local.toml to {}.",
                report.project_ignore.display()
            );
        }
        println!("Edit the TODO values in polyfw.toml to match your Cargo firmware project.");
        println!("Add /target/ and /.vscode/launch.json to the project's .gitignore.");
        println!("Then run plfw info from that directory, or pass --project-root <DIR>.");
    }

    pub(crate) fn selected(&self, firmware: &str, profile: Option<&Profile>) {
        let profile = profile
            .map(|profile| format!(" ({})", profile.name()))
            .unwrap_or_default();
        println!(
            "{} {}{profile}",
            style("selected").green().bold(),
            style(firmware).bold()
        );
    }

    pub(crate) fn removal(&self, path: &str, result: &io::Result<()>) {
        match result {
            Ok(()) => println!("{} {path}", style("removed").green().bold()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                println!("{} {path}", style("not found").yellow());
            }
            Err(error) => eprintln!("{} {path}: {error}", style("failed").red().bold()),
        }
    }

    pub(crate) fn cleaning_directories(&self, platform: &str, firmwares: &[String]) {
        println!(
            "{} {} (firmwares: {})",
            style("cleaning Cargo directories").cyan().bold(),
            style(platform).yellow().bold(),
            firmwares.join(", ")
        );
    }

    pub(crate) fn cleaning_package(&self, package: &str, platform: &str, firmwares: &[String]) {
        println!(
            "{} {} (target-dir: {}; firmwares: {})",
            style("cleaning package").cyan().bold(),
            style(package).yellow().bold(),
            style(platform).dim(),
            firmwares.join(", ")
        );
    }

    pub(crate) fn label(
        &self,
        action: &str,
        packages: &[&str],
        target: Option<StageTarget>,
    ) -> String {
        let target = match target {
            Some(StageTarget::Host) => "(host)",
            Some(StageTarget::Embedded) => "(emb)",
            None => "",
        };
        format!("{} {}: {}", action, target, packages.join(", "))
    }

    pub(crate) fn print_commands(
        &self,
        commands: &[CommandSummary<'_>],
        conflicts: impl Fn(&str, &str) -> bool,
        overrides: &[(&str, &str)],
    ) {
        self.section("commands", Some(commands.len()), false);
        if commands.is_empty() {
            self.print_note("No project commands configured.");
            println!();
            self.print_note("Define [commands.NAME] in polyfw.toml or polyfw.local.toml.");
            return;
        }

        let show_aliases = commands.iter().any(|cmd| !cmd.aliases.is_empty());
        let show_descriptions = commands
            .iter()
            .any(|cmd| !cmd.description.unwrap_or_default().trim().is_empty());
        let mut headers = vec!["name"];
        if show_aliases {
            headers.push("aliases");
        }
        if show_descriptions {
            headers.push("description");
        }

        let mut has_conflicts = false;
        let mut label = |name: &str, primary: &str| {
            if conflicts(name, primary) {
                has_conflicts = true;
                format!("{name}*")
            } else {
                name.to_owned()
            }
        };
        let rows = commands.iter().map(|command| {
            let mut row = vec![Cell::new(
                style(label(command.name, command.name)).yellow().bold(),
            )];
            if !command.aliases.is_empty() {
                let aliases = command
                    .aliases
                    .iter()
                    .map(|alias| label(alias, command.name))
                    .collect::<Vec<_>>();
                row.push(Cell::new(aliases.join(", ")).add_attribute(Attribute::Dim));
            } else if show_aliases {
                row.push(Cell::new(""));
            }
            if show_descriptions {
                row.push(Cell::new(command.description.unwrap_or_default()));
            }
            row
        });
        self.print_table(&headers, rows);
        if has_conflicts {
            println!();
            self.print_note("* Use plfw x <name> to avoid conflicts with built-in commands.");
        }
        if !overrides.is_empty() {
            self.section("overrides", Some(overrides.len()), true);
            let rows = overrides.iter().map(|&(builtin, target)| {
                [
                    Cell::new(builtin),
                    Cell::new(self.arrow()),
                    Cell::new(target).add_attribute(Attribute::Bold),
                ]
            });
            self.print_table(&[], rows);
            println!();
            self.print_note("Use plfw --builtin <name> to bypass an override.");
        }
    }

    fn arrow(&self) -> &'static str {
        if self.unicode { "→" } else { "->" }
    }

    pub(crate) fn command_override(&self, builtin: &str, target: &str) {
        eprintln!(
            "{} {} {}",
            style(builtin).cyan().bold(),
            self.arrow(),
            style(target).yellow().bold()
        );
    }

    pub(crate) fn print_info(&self, report: &ProjectInfo, show_saved_selection: bool) {
        if let Some(saved) = report
            .saved_selection
            .as_ref()
            .filter(|_| show_saved_selection)
        {
            let profile = saved
                .profile
                .as_ref()
                .map(|profile| format!(" ({})", profile.name()))
                .unwrap_or_default();
            println!("saved selection: {}{profile}\n", saved.firmware);
        }
        if let Some((id, firmware)) = report
            .firmwares
            .iter()
            .find(|(_, firmware)| firmware.local_dependencies.is_some())
        {
            self.print_firmware_info(report, id, firmware);
            return;
        }
        let platform_rows = report
            .platforms
            .iter()
            .map(|(name, platform)| {
                vec![
                    name.clone(),
                    platform.registered_firmwares.to_string(),
                    platform.target.clone(),
                    platform.chip.clone(),
                    platform.description.clone().unwrap_or_default(),
                ]
            })
            .collect::<Vec<_>>();
        self.section("platforms", Some(platform_rows.len()), false);
        self.print_table(
            &["name", "firmwares", "target", "chip", "description"],
            &platform_rows,
        );

        let mut headers = vec![
            "status".to_owned(),
            "name".to_owned(),
            "platform".to_owned(),
        ];
        if let Some(firmware) = report.firmwares.values().next() {
            headers.extend(firmware.artifacts.iter().map(|artifact| {
                format!(
                    "{} ELF",
                    artifact.profile.as_ref().map_or("dev", Profile::name)
                )
            }));
        }
        headers.push("description".to_owned());
        let firmware_rows = report
            .firmwares
            .iter()
            .map(|(name, firmware)| {
                let saved = report
                    .saved_selection
                    .as_ref()
                    .filter(|saved| saved.firmware == *name);
                let mut row = if let Some(saved) = saved {
                    let profile = saved
                        .profile
                        .as_ref()
                        .map(|profile| format!(" ({})", profile.name()))
                        .unwrap_or_default();
                    vec![
                        style(format!("[saved]{profile}"))
                            .green()
                            .bold()
                            .to_string(),
                        style(name).yellow().to_string(),
                        style(&firmware.platform).yellow().to_string(),
                    ]
                } else {
                    vec![String::new(), name.clone(), firmware.platform.clone()]
                };
                row.extend(
                    firmware
                        .artifacts
                        .iter()
                        .map(|artifact| artifact_status(artifact.exists)),
                );
                let description = firmware.description.as_deref().unwrap_or_default();
                row.push(if saved.is_some() {
                    style(description).yellow().to_string()
                } else {
                    description.to_owned()
                });
                row
            })
            .collect::<Vec<_>>();
        self.section("firmwares", Some(firmware_rows.len()), true);
        self.print_table(
            &headers.iter().map(String::as_str).collect::<Vec<_>>(),
            &firmware_rows,
        );
    }

    fn print_firmware_info(&self, report: &ProjectInfo, id: &str, firmware: &FirmwareInfo) {
        let platform = &report.platforms[&firmware.platform];
        self.section("firmware", None, false);
        let mut fields = vec![("name", id.to_owned())];
        if let Some(description) = &firmware.description {
            fields.push(("description", description.clone()));
        }
        fields.push(("platform", firmware.platform.clone()));
        if let Some(description) = &platform.description {
            fields.push(("platform description", description.clone()));
        }
        fields.extend([
            ("workspace", firmware.workspace.display().to_string()),
            ("working-dir", firmware.working_dir.display().to_string()),
            ("target-dir", firmware.target_dir.display().to_string()),
            (
                "build-dir",
                firmware
                    .build_dir
                    .as_ref()
                    .map(|directory| directory.display().to_string())
                    .unwrap_or_else(|| "not reported by Cargo".into()),
            ),
            ("target", platform.target.clone()),
            ("chip", platform.chip.clone()),
            ("package", firmware.package.clone()),
            ("bin", firmware.bin.clone()),
        ]);
        let rows = fields
            .into_iter()
            .map(|(key, value)| vec![key.to_owned(), value])
            .collect::<Vec<_>>();
        self.print_table(&["field", "value"], &rows);

        self.section("artifacts", Some(firmware.artifacts.len()), true);
        let rows = firmware
            .artifacts
            .iter()
            .map(|artifact| {
                vec![
                    artifact
                        .profile
                        .as_ref()
                        .map_or("dev", Profile::name)
                        .to_owned(),
                    artifact_status(artifact.exists),
                    artifact.path.display().to_string(),
                ]
            })
            .collect::<Vec<_>>();
        self.print_table(&["profile", "ELF", "path"], &rows);

        if let Some(packages) = &firmware.local_dependencies {
            self.section("local dependencies", Some(packages.len()), true);
            let rows = packages
                .iter()
                .map(|package| {
                    vec![
                        package.name.clone(),
                        if package.embedded { "embedded" } else { "host" }.to_owned(),
                        package.manifest_path.display().to_string(),
                    ]
                })
                .collect::<Vec<_>>();
            self.print_table(&["package", "target", "manifest"], &rows);
        }
    }

    pub(crate) fn prompt_firmware(
        &self,
        request: PickRequest<'_>,
        no_terminal_hint: &str,
    ) -> io::Result<Option<String>> {
        if !Term::stderr().is_term() {
            return Err(io::Error::other(format!(
                "no firmware selected; {no_terminal_hint}"
            )));
        }
        let firmware_width = request
            .firmwares
            .iter()
            .map(|firmware| firmware.id.chars().count())
            .max()
            .unwrap_or(5)
            .min(24);
        let platform_width = request
            .firmwares
            .iter()
            .map(|firmware| firmware.platform.chars().count())
            .max()
            .unwrap_or(3)
            .min(12);
        let description_width = self
            .width
            .saturating_sub(firmware_width + platform_width + 8) // 8 is the width of the marker
            .min(30);
        let names: Vec<String> = request
            .firmwares
            .iter()
            .map(|firmware| {
                let id = firmware.id;
                let marker = if request.default == Some(id) {
                    " [saved]"
                } else {
                    ""
                };
                let description = firmware
                    .description
                    .map(|description| {
                        format!(
                            "  {:<description_width$}",
                            truncate_str(
                                description,
                                description_width,
                                if self.unicode { "…" } else { "..." },
                            )
                        )
                    })
                    .unwrap_or_default();
                format!(
                    "{id:<firmware_width$}  {:<platform_width$}{description}{marker}",
                    firmware.platform,
                )
            })
            .collect();
        let initial = request
            .default
            .and_then(|id| {
                request
                    .firmwares
                    .iter()
                    .position(|candidate| candidate.id == id)
            })
            .unwrap_or(0);
        let theme = ColorfulTheme {
            prompt_prefix: style("?".to_owned()).cyan().bold(),
            success_prefix: style("ok".to_owned()).green(),
            error_prefix: style("!".to_owned()).red(),
            active_item_prefix: style(">".to_owned()).cyan().bold(),
            ..ColorfulTheme::default()
        };
        eprintln!(
            "{}",
            style("type to filter; arrows to move; Enter to choose; Esc to cancel").dim()
        );

        let index = FuzzySelect::with_theme(&theme)
            .with_prompt("firmware")
            .items(&names)
            .default(initial)
            .max_length(14)
            .highlight_matches(true)
            .report(false)
            .interact_opt()
            .map_err(io::Error::other)?;
        Ok(index.map(|index| request.firmwares[index].id.to_owned()))
    }

    pub(crate) fn progress_event(&self, event: ProgressEvent<'_>) {
        match event {
            ProgressEvent::Cleaning(scope) => {
                let directory = scope.target_dir.display().to_string();
                if let Some(package) = &scope.package {
                    self.cleaning_package(package, &directory, &scope.firmwares);
                } else {
                    self.cleaning_directories(&directory, &scope.firmwares);
                }
            }
            ProgressEvent::Started(stage) => {
                let action = match stage.kind {
                    StageKind::Build => "build",
                    StageKind::Lock => "sync lockfile",
                    StageKind::Clean => "clean",
                    StageKind::Format => "format",
                    StageKind::FormatCheck => "format check",
                    StageKind::Lint => "lint",
                    StageKind::Test => "test",
                    _ => "cargo",
                };
                let profiled;
                let mut subjects = stage
                    .subjects
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>();
                if let (Some(profile), Some(subject)) = (stage.profile, subjects.first_mut()) {
                    profiled = format!("{} ({})", subject, profile.name());
                    *subject = &profiled;
                }
                self.start_progress(
                    stage.index,
                    stage.total,
                    &self.label(action, &subjects, stage.target),
                );
                if stage.kind == StageKind::Lock
                    && let Some(directory) = stage.working_dir
                {
                    eprintln!("    Cargo working directory {}", directory.display());
                }
                self.command(stage.command);
            }
            ProgressEvent::Finished {
                elapsed, success, ..
            } => self.finish_progress(elapsed, success),
            _ => {}
        }
    }

    pub(crate) fn start_progress(&self, index: usize, total: usize, label: &str) {
        let arrow = if self.unicode { "▶" } else { ">" };
        eprintln!(
            "{} {} {}",
            style(format!("[{index}/{total}]")).cyan().bold(),
            style(arrow).cyan().bold(),
            style(label).bold()
        );
    }

    pub(crate) fn finish_progress(&self, elapsed: Duration, success: bool) {
        let (marker, word) = if success {
            let marker = if self.unicode { "✓" } else { "[ok]" };
            (style(marker).green().bold(), "done")
        } else {
            let marker = if self.unicode { "✗" } else { "[fail]" };
            (style(marker).red().bold(), "failed")
        };
        eprintln!(
            "  {} {} ({})",
            marker,
            style(word).bold(),
            style(format_duration(elapsed)).dim()
        );
    }

    fn section(&self, title: &str, count: Option<usize>, blank_before: bool) {
        if blank_before {
            println!();
        }
        let title = style(title).cyan().bold();
        match count {
            Some(count) => println!("{title} {}", style(format!("({count})")).dim()),
            None => println!("{title}"),
        }
    }

    pub(crate) fn command(&self, command: &str) {
        eprintln!("  {} {}", style("$").yellow().bold(), style(command).cyan());
    }

    fn print_note(&self, text: &str) {
        self.print_table(&[], [[text]]);
    }

    fn print_table(&self, headers: &[&str], rows: impl IntoIterator<Item = impl Into<Row>>) {
        for line in render_table(headers, rows, self.width).lines() {
            println!("  {line}");
        }
    }
}

fn artifact_status(exists: bool) -> String {
    if exists {
        style("present").green().to_string()
    } else {
        style("unbuilt").dim().to_string()
    }
}

fn render_table(
    headers: &[&str],
    rows: impl IntoIterator<Item = impl Into<Row>>,
    width: usize,
) -> String {
    let mut table = Table::new();
    table
        .load_style(presets::NOTHING)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_width(width.saturating_sub(2).min(u16::MAX as usize) as u16)
        .force_no_tty();
    // Apply attributes after measuring the text so ANSI codes don't affect wrapping.
    if console::colors_enabled() {
        table.enforce_styling();
        table.style_text_only();
    }
    if !headers.is_empty() {
        table.set_header(headers.iter().map(|header| {
            Cell::new(header)
                .add_attribute(Attribute::Dim)
                .add_attribute(Attribute::Bold)
        }));
    }
    table.add_rows(rows);
    for (index, column) in table.column_iter_mut().enumerate() {
        column.set_padding((0, 2));
        if headers
            .get(index)
            .is_some_and(|header| header.ends_with(" ELF"))
        {
            column.set_cell_alignment(CellAlignment::Center);
        }
    }
    if let Some(column) = table.column_iter_mut().last() {
        column.set_padding((0, 0));
    }
    table.trim_fmt()
}

fn format_duration(duration: Duration) -> String {
    let milliseconds = duration.as_millis();
    if milliseconds < 1_000 {
        format!("{milliseconds}ms")
    } else if milliseconds < 60_000 {
        format!("{:.1}s", milliseconds as f64 / 1_000.0)
    } else {
        format!(
            "{}m {}s",
            milliseconds / 60_000,
            (milliseconds % 60_000) / 1_000
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_fit_narrow_terminals_without_losing_cell_contents() {
        let headers = ["name", "firmwares", "workspace", "target", "chip"];
        let rows: Vec<Vec<String>> = vec![vec![
            "dm-mc02".into(),
            "12".into(),
            "platform/dm-mc02".into(),
            "thumbv7em-none-eabihf".into(),
            "STM32H723VGTx".into(),
        ]];
        for width in [20, 48, 80] {
            let rendered = render_table(&headers, &rows, width);
            assert!(
                rendered
                    .lines()
                    .all(|line| console::measure_text_width(line) + 2 <= width),
                "table exceeded {width} columns: {rendered}"
            );
            for cell in &rows[0] {
                let rendered = render_table(&["value"], &[vec![cell.clone()]], width);
                let compact: String = console::strip_ansi_codes(&rendered)
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect();
                assert!(compact.contains(cell), "lost {cell}: {rendered}");
            }
        }
    }

    #[test]
    fn styled_unicode_cells_wrap_using_their_terminal_display_width() {
        let styled = style("界界界界界界界界界界界界")
            .green()
            .force_styling(true)
            .to_string();
        let rendered = render_table(&["x"], &[vec![styled]], 20);
        assert!(
            rendered
                .lines()
                .all(|line| console::measure_text_width(line) + 2 <= 20)
        );
        assert_eq!(
            console::strip_ansi_codes(&rendered).matches('界').count(),
            12
        );
        assert!(rendered.contains("\x1b["));
    }

    #[test]
    fn durations_use_milliseconds_below_one_second() {
        assert_eq!(format_duration(Duration::from_millis(240)), "240ms");
        assert_eq!(format_duration(Duration::from_millis(1_240)), "1.2s");
    }
}
