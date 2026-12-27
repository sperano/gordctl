use clap::Parser;

use super::*;

fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
    Cli::try_parse_from([&["gordctl", "--server", "https://g.example"], args].concat())
}

#[test]
fn no_subcommand_is_the_interactive_client() {
    let cli = parse(&[]).unwrap();
    assert!(cli.command.is_none());
    assert_eq!(cli.conn.server.as_deref(), Some("https://g.example"));
    assert!(!cli.conn.allow_http);
}

#[test]
fn ask_takes_one_target_and_joins_the_question() {
    let cli = parse(&["ask", "--task", "151", "why", "this?"]).unwrap();
    let Some(Command::Ask {
        task,
        project,
        global,
        timeout,
        question,
    }) = cli.command
    else {
        panic!()
    };
    assert_eq!(target(task, project, global), Target::Task("151".into()));
    assert_eq!(question.join(" "), "why this?");
    assert_eq!(timeout, ask::DEFAULT_TIMEOUT.as_secs());
    let cli = parse(&["ask", "--project", "gordon", "--timeout", "5", "q"]).unwrap();
    let Some(Command::Ask {
        task,
        project,
        global,
        timeout,
        ..
    }) = cli.command
    else {
        panic!()
    };
    assert_eq!(
        target(task, project, global),
        Target::Chat(Chat::Project("gordon".into()))
    );
    assert_eq!(timeout, 5);
    let cli = parse(&["ask", "--global", "q"]).unwrap();
    let Some(Command::Ask {
        task,
        project,
        global,
        ..
    }) = cli.command
    else {
        panic!()
    };
    assert_eq!(target(task, project, global), Target::Chat(Chat::Global));
}

#[test]
fn ask_refuses_no_target_two_targets_or_no_question() {
    use clap::error::ErrorKind;
    assert_eq!(
        parse(&["ask", "q"]).unwrap_err().kind(),
        ErrorKind::MissingRequiredArgument
    );
    assert_eq!(
        parse(&["ask", "--task", "1", "--global", "q"])
            .unwrap_err()
            .kind(),
        ErrorKind::ArgumentConflict
    );
    assert_eq!(
        parse(&["ask", "--project", "p", "--global", "q"])
            .unwrap_err()
            .kind(),
        ErrorKind::ArgumentConflict
    );
    assert_eq!(
        parse(&["ask", "--task", "1"]).unwrap_err().kind(),
        ErrorKind::MissingRequiredArgument
    );
}

#[test]
fn the_cli_is_well_formed() {
    use clap::CommandFactory;
    Cli::command().debug_assert();
}

#[test]
fn the_server_flag_is_optional() {
    let cli = Cli::try_parse_from(["gordctl"]).unwrap();
    assert!(cli.command.is_none());
}

#[test]
fn version_prints_the_name_and_version() {
    use clap::CommandFactory;
    let e = Cli::try_parse_from(["gordctl", "--version"]).unwrap_err();
    assert_eq!(e.kind(), clap::error::ErrorKind::DisplayVersion);
    assert_eq!(
        Cli::command().render_version(),
        format!("gordctl {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn help_names_the_gordctl_config_directory() {
    use clap::CommandFactory;
    let help = Cli::command().render_long_help().to_string();
    assert!(help.contains("Usage: gordctl"), "{help}");
    assert!(help.contains("$XDG_CONFIG_HOME/gordctl/server"), "{help}");
    assert!(help.contains("$XDG_CONFIG_HOME/gordctl/token"), "{help}");
}

fn script(shell: Shell) -> String {
    String::from_utf8(completions(shell)).unwrap()
}

#[test]
fn completions_parse_a_shell() {
    let cli = Cli::try_parse_from(["gordctl", "completions", "zsh"]).unwrap();
    let Some(Command::Completions { shell }) = cli.command else {
        panic!()
    };
    assert_eq!(shell, Shell::Zsh);
    assert_eq!(
        Cli::try_parse_from(["gordctl", "completions", "tcsh"])
            .unwrap_err()
            .kind(),
        clap::error::ErrorKind::InvalidValue
    );
    assert_eq!(
        Cli::try_parse_from(["gordctl", "completions"])
            .unwrap_err()
            .kind(),
        clap::error::ErrorKind::MissingRequiredArgument
    );
}

#[test]
fn completion_scripts_complete_gordctl_and_its_subcommands() {
    let bash = script(Shell::Bash);
    assert!(bash.contains("complete -F _gordctl"), "{bash}");
    assert!(bash.contains("gordctl,ask)"), "{bash}");
    let zsh = script(Shell::Zsh);
    assert!(zsh.starts_with("#compdef gordctl\n"), "{zsh}");
    assert!(zsh.contains("'--server=["), "{zsh}");
    let fish = script(Shell::Fish);
    assert!(fish.contains("complete -c gordctl"), "{fish}");
    assert!(
        fish.contains("__fish_gordctl_using_subcommand ask\" -l task"),
        "{fish}"
    );
}

struct ClosedPipe;

impl Write for ClosedPipe {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn print_completions_writes_the_script_and_succeeds() {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert_eq!(
        print_completions(Shell::Zsh, &mut out, &mut err),
        ExitCode::SUCCESS
    );
    assert_eq!(out, completions(Shell::Zsh));
    assert!(err.is_empty());
}

#[test]
fn print_completions_reports_a_failed_write_and_fails() {
    let mut err = Vec::new();
    assert_eq!(
        print_completions(Shell::Bash, &mut ClosedPipe, &mut err),
        ExitCode::FAILURE
    );
    assert_eq!(
        String::from_utf8(err).unwrap(),
        format!(
            "gordctl: {}\n",
            std::io::Error::from(std::io::ErrorKind::BrokenPipe)
        )
    );
}

/// A writer that takes every byte and then fails to flush them.
struct FailingFlush(Vec<u8>);

impl Write for FailingFlush {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::ErrorKind::BrokenPipe.into())
    }
}

#[test]
fn print_completions_reports_a_failed_flush_and_fails() {
    let (mut out, mut err) = (FailingFlush(Vec::new()), Vec::new());
    assert_eq!(
        print_completions(Shell::Fish, &mut out, &mut err),
        ExitCode::FAILURE
    );
    assert_eq!(out.0, completions(Shell::Fish));
    assert_eq!(
        String::from_utf8(err).unwrap(),
        format!(
            "gordctl: {}\n",
            std::io::Error::from(std::io::ErrorKind::BrokenPipe)
        )
    );
}

#[test]
fn the_web_url_is_read_for_the_interactive_client_only() {
    let cli = parse(&["--web-url", "https://web.example"]).unwrap();
    assert_eq!(cli.web_url.as_deref(), Some("https://web.example"));
    assert_eq!(
        web_url(None, Some("https://web.example")),
        Ok(Some(WebUrl::parse("https://web.example").unwrap()))
    );
    assert_eq!(web_url(None, None), Ok(None));
    assert_eq!(web_url(None, Some("  ")), Ok(None), "empty is unset");
    assert_eq!(
        web_url(None, Some("web.example")),
        Err(ConfigError::BadWebUrl("web.example".into()))
    );
    let ask = parse(&["ask", "--global", "q"]).unwrap();
    assert_eq!(
        web_url(ask.command.as_ref(), Some("web.example")),
        Ok(None),
        "ask opens no page: a bad one is not refused there"
    );
}
