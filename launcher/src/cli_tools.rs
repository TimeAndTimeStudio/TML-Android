//! docs/launcher-commands.md: every launcher CLI command and its arguments, from the CLI's own
//! definition (clap). A test keeps the file equal to this.
#[cfg(test)]
use clap::{ArgAction, Command};

/// docs/launcher-commands.md, from the CLI's definition. A test keeps the file equal to this.
#[cfg(test)]
fn markdown() -> String {
    let mut out = String::from(
        "# Launcher commands\n\n<!-- Generated from launcher/src/cli.rs by cli_tools::markdown(); a test fails when this file is out of date. Update it with: HORIZON_WRITE_DOCS=1 cargo test --manifest-path launcher/Cargo.toml the_launcher_reference -->\n\n\
Every command of `horizon-launcher` and its arguments.\n\n",
    );
    let mut rows = Vec::new();
    collect(&crate::cli::command(), &mut Vec::new(), &mut rows);
    for (words, cmd) in rows {
        let usage = cmd
            .clone()
            .bin_name(format!("horizon-launcher {words}"))
            .render_usage()
            .to_string();
        let usage = usage
            .trim_start_matches("Usage: ")
            .replace(" [OPTIONS]", "");
        out += &format!("## `horizon-launcher {words}`\n\n");
        if let Some(about) = cmd.get_about() {
            out += &format!("{about}.\n\n");
        }
        out += &format!("    {usage}\n\n");
        let args: Vec<&clap::Arg> = cmd.get_arguments().filter(|a| shown(a)).collect();
        for arg in &args {
            let name = match arg.get_long() {
                Some(long) => format!("--{long}"),
                None => arg.get_id().as_str().to_uppercase(),
            };
            let help = arg.get_help().map(ToString::to_string).unwrap_or_default();
            let choices: Vec<String> = arg
                .get_possible_values()
                .iter()
                .map(|v| v.get_name().to_owned())
                .collect();
            let choices = if choices.is_empty() || matches!(arg.get_action(), ArgAction::SetTrue) {
                String::new()
            } else {
                format!(" ({})", choices.join(", "))
            };
            let help = if help.is_empty() {
                String::new()
            } else {
                format!(": {help}")
            };
            out += &format!("- `{name}`{choices}{help}\n");
        }
        if !args.is_empty() {
            out += "\n";
        }
    }
    out.truncate(out.trim_end().len());
    out.push('\n');
    out
}

/// Every command a player can type, groups included when they run on their own.
#[cfg(test)]
fn collect(cmd: &Command, path: &mut Vec<String>, out: &mut Vec<(String, Command)>) {
    for sub in cmd.get_subcommands().filter(|c| c.get_name() != "help") {
        path.push(sub.get_name().to_owned());
        if sub.has_subcommands() {
            collect(sub, path, out);
        } else {
            out.push((path.join(" "), sub.clone()));
        }
        path.pop();
    }
}

/// Whether an argument is part of the reference (not --help, --version or the global --json).
#[cfg(test)]
fn shown(arg: &clap::Arg) -> bool {
    !arg.is_hide_set() && !matches!(arg.get_id().as_str(), "help" | "version" | "json")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether the reference on disk says `want`, whatever line endings the checkout gave it: Git
    /// for Windows checks text out with CRLF (core.autocrlf) where .gitattributes does not pin LF.
    fn up_to_date(have: &str, want: &str) -> bool {
        have.replace("\r\n", "\n") == want
    }

    #[test]
    fn a_windows_checkout_of_the_reference_is_up_to_date() {
        let want = markdown();
        assert!(up_to_date(&want, &want));
        assert!(up_to_date(&want.replace('\n', "\r\n"), &want));
        assert!(!up_to_date(&want.replacen("## ", "### ", 1), &want));
    }

    #[test]
    fn the_launcher_reference_is_up_to_date() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/launcher-commands.md");
        let want = markdown();
        if std::env::var_os("HORIZON_WRITE_DOCS").is_some() {
            std::fs::write(&path, &want).unwrap();
        }
        let have = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            up_to_date(&have, &want),
            "docs/launcher-commands.md is out of date: HORIZON_WRITE_DOCS=1 cargo test --manifest-path launcher/Cargo.toml the_launcher_reference"
        );
    }
}
