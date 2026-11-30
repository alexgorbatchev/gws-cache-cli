use cli_command_kit::{
    HelpOptions, Mode, TreeOptions,
    clap::{self, Arg, ArgAction, Command, builder::TypedValueParser, value_parser},
};
use gws_cache::Window;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub fn help_options() -> HelpOptions {
    let width = cli_command_kit::terminal_width();
    HelpOptions {
        skill: Some(
            cli_command_kit::SkillSource::new("alexgorbatchev/gws-cache-cli", "main")
                .expect("the fixed skill source names a GitHub repository"),
        ),
        tree: TreeOptions {
            terminal_width: Some(if width == 0 { 100 } else { width }),
            ..Default::default()
        },
        ..Default::default()
    }
}
/// The cache file a command opens: an explicit nonempty path, with a quoted
/// leading `~` expanded, or the platform default.
pub fn selected_cache(explicit: Option<&Path>) -> PathBuf {
    let Some(path) = explicit.filter(|p| !p.as_os_str().is_empty()) else {
        return cache_path();
    };
    match (path.strip_prefix("~"), dirs::home_dir()) {
        (Ok(rest), Some(home)) if rest.as_os_str().is_empty() => home,
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path.into(),
    }
}
pub fn cache_path() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::cache_dir)
        .or_else(|| dirs::home_dir().map(|h| h.join(".cache")))
        .map_or_else(
            || PathBuf::from("cache.db"),
            |p| p.join("gws-cache/cache.db"),
        )
}
pub fn rules_path() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::config_dir)
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
        .map_or_else(
            || PathBuf::from("classifier.json"),
            |p| p.join("gws-cache/classifier.json"),
        )
}
fn text(value: &str) -> Result<String, String> {
    if value.trim().is_empty() {
        Err("value must contain text".into())
    } else {
        Ok(value.into())
    }
}
fn timeout(value: &str) -> Result<Duration, String> {
    let nanos = if value == "0" {
        0
    } else {
        go_duration::parse_go_duration(value)
            .map_err(|e| e.to_string())?
            .nanoseconds()
    };
    Ok(Duration::from_nanos(nanos.max(0) as u64))
}
fn window(name: &'static str, default: &'static str, help: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .allow_hyphen_values(true)
        .default_value(default)
        .value_parser(value_parser!(Window))
        .help(help)
}
fn format(values: &'static [&'static str], default: &'static str) -> Arg {
    Arg::new("format")
        .long("format")
        .value_parser(values.to_vec())
        .ignore_case(true)
        .default_value(default)
        .help(if default == "table" {
            "Output style: table or json"
        } else {
            "Output style: markdown or json"
        })
}
/// A string flag. Values may start with a dash, as excluding Gmail terms do.
fn string(name: &'static str, help: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .allow_hyphen_values(true)
        .help(help)
}
fn boolean(name: &'static str, default: &'static str, help: &'static str) -> Arg {
    Arg::new(name)
        .long(name)
        .action(ArgAction::Set)
        .num_args(0..=1)
        .require_equals(true)
        .default_missing_value("true")
        .default_value(default)
        .value_parser(clap::builder::BoolishValueParser::new())
        .help(help)
}
fn topic() -> Arg {
    Arg::new("topic").value_name("topic").value_parser(text)
}
fn calendar(help: &'static str) -> Arg {
    string("calendar-id", help).default_value("primary")
}
const HUMAN_ONLY: &str = "Leave out automatic notifications and receipts";
fn search(subject: &'static str, since: &'static str) -> Command {
    let message = subject == "message";
    let command = Command::new("search")
        .about(if message {
            "Search saved email without going online"
        } else {
            "Search saved calendar entries without going online"
        })
        .arg(Arg::new("words").value_name("words"))
        .arg(string(
            "topic",
            if message {
                "Only look inside this topic"
            } else {
                "Only show entries matched to this topic"
            },
        ))
        .arg(window(
            "since",
            since,
            if message {
                "How far back to search: a span like 14d, a date like 2026-06-01, or all"
            } else {
                "How far back to include: a span like 4w, a date like 2026-06-01, or all"
            },
        ))
        .arg(format(&["table", "json"], "table"));
    if message {
        command.arg(boolean("human-only", "false", HUMAN_ONLY))
    } else {
        command.arg(calendar("Which calendar to read"))
    }
}
pub fn command(mode: Mode) -> Command {
    let command = Command::new("gws-cache")
        .about("Keep a fast local copy of your email and calendar")
        .long_about(
            "gws-cache keeps a local copy of your Gmail threads and Google Calendar events so you can search and export them without waiting on the network.",
        )
        .arg(
            string("db", "Path to the local cache file")
                .global(true)
                .value_parser(clap::builder::OsStringValueParser::new().map(PathBuf::from)),
        )
        .arg(
            Arg::new("timeout")
                .long("timeout")
                .global(true)
                .allow_hyphen_values(true)
                .default_value("2m0s")
                .value_parser(timeout)
                .help("How long to wait for a single Google Workspace request; zero or less waits without a limit"),
        )
        .arg(
            Arg::new("version")
                .short('v')
                .long("version")
                .action(ArgAction::SetTrue)
                .help("Print the version and exit"),
        )
        .subcommand(
            Command::new("cache")
                .about("Inspect the local copy itself")
                .subcommand(
                    Command::new("status").about("Show what the local copy currently holds"),
                ),
        )
        .subcommand(
            Command::new("event")
                .about("Fetch and read your calendar entries")
                .subcommand(search("event", "4w"))
                .subcommand(
                    Command::new("sync")
                        .about("Fetch calendar entries into the local copy")
                        .arg(calendar("Which calendar to copy"))
                        .arg(window(
                            "past",
                            "4w",
                            "How far back to include: a span like 4w, a date like 2026-06-01, or all",
                        ))
                        .arg(window(
                            "future",
                            "4w",
                            "How far ahead to include: a span like 4w, a date like 2026-12-01, or all",
                        ))
                        .arg(boolean(
                            "force-full",
                            "false",
                            "Fetch the whole window again instead of only what changed",
                        ))
                        .arg(format(&["table", "json"], "table")),
                ),
        )
        .subcommand(
            Command::new("message")
                .about("Fetch and read your email")
                .subcommand(
                    Command::new("export")
                        .about("Write a topic's email out as a timeline")
                        .arg(topic().required(true))
                        .arg(boolean("human-only", "true", HUMAN_ONLY))
                        .arg(window(
                            "since",
                            "4w",
                            "How far back to include: a span like 4w, a date like 2026-06-01, or all",
                        ))
                        .arg(format(&["markdown", "json"], "markdown")),
                )
                .subcommand(search("message", "14d"))
                .subcommand(
                    Command::new("sync")
                        .about("Fetch new email into the local copy")
                        .long_about("Fetch new email into the local copy.\n\nName a topic to sync the search it stands for, pass --all for every topic, or pass --query to fetch a one-off search without tracking it.")
                        .arg(topic())
                        .arg(boolean("all", "false", "Sync every topic you track"))
                        .arg(string(
                            "query",
                            "Fetch a one-off search instead of a topic (for example 'is:unread')",
                        ))
                        .arg(boolean(
                            "force-full",
                            "false",
                            "Fetch everything again instead of only what changed",
                        ))
                        .arg(window(
                            "since",
                            "4w",
                            "How far back to look: a span like 4w or 30d, a date like 2026-06-01, or all",
                        ))
                        .arg(
                            Arg::new("max-threads")
                                .long("max-threads")
                                .allow_negative_numbers(true)
                                .default_value("25")
                                .value_parser(value_parser!(i64))
                                .help("New conversations to download in one run; any left over are reported and collected next run"),
                        )
                        .arg(format(&["table", "json"], "table")),
                ),
        )
        .subcommand(
            Command::new("topic")
                .about("Name the searches you want kept up to date")
                .subcommand(
                    Command::new("add")
                        .about("Start tracking a new topic")
                        .arg(topic().value_name("name").required(true))
                        .arg(
                            string("name", "Friendly name to show in listings").default_value(""),
                        )
                        .arg(
                            string(
                                "query",
                                "Email search to collect for this topic (for example 'category:promotions')",
                            )
                            .default_value(""),
                        ),
                )
                .subcommand(Command::new("list").about("Show the topics you are tracking"))
                .subcommand(
                    Command::new("rm")
                        .visible_alias("remove")
                        .about("Stop tracking a topic and keep its saved email")
                        .arg(topic().value_name("name").required(true)),
                ),
        );
    cli_command_kit::setup(command, mode, &help_options()).expect("unique skill command")
}
