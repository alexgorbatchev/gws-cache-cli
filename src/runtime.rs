use crate::{
    Error, args,
    output::{self, Tag},
};
use chrono::{DateTime, SecondsFormat, SubsecRound, Utc};
use cli_command_kit::{
    Mode,
    clap::{ArgMatches, parser::ValueSource},
};
use gws_cache::{
    CalendarOptions, Classifier, Client, EventFilter, ExportFormat, ExportOptions, MailOptions,
    MessageFilter, Progress, Store, Window, model::MailSyncResult,
};
use std::{future::Future, io::Write, path::PathBuf, pin::pin, time::Duration};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

fn text<'a>(matches: &'a ArgMatches, key: &str) -> &'a str {
    matches.get_one::<String>(key).map_or("", String::as_str)
}
fn window(matches: &ArgMatches, key: &str) -> Window {
    *matches.get_one::<Window>(key).expect("validated window")
}
fn explicit(matches: &ArgMatches, key: &str) -> bool {
    matches.value_source(key) == Some(ValueSource::CommandLine)
}
fn rfc3339(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::Secs, true)
}
fn enabled(matches: &ArgMatches, key: &str) -> bool {
    matches.get_flag(key)
}
/// An empty value means the filter is not set.
fn filter(matches: &ArgMatches, key: &str) -> Option<String> {
    matches
        .get_one::<String>(key)
        .filter(|value| !value.is_empty())
        .cloned()
}
fn date(value: Option<DateTime<Utc>>, mode: Mode) -> String {
    value.map_or_else(
        || "never".into(),
        |d| {
            if mode == Mode::Agent {
                rfc3339(d)
            } else {
                d.format("%Y-%m-%d %H:%M").to_string()
            }
        },
    )
}

fn json(matches: &ArgMatches) -> bool {
    text(matches, "format").eq_ignore_ascii_case("json")
}
/// How dates are shown to people; agents get the stored timestamps.
const DATE: &str = "%b %d, %Y";

fn require_one_target(sub: &ArgMatches) -> Result<(), Error> {
    let chosen = [
        sub.contains_id("topic"),
        enabled(sub, "all"),
        filter(sub, "query").is_some(),
    ];
    match chosen.into_iter().filter(|c| *c).count() {
        0 => Err(Error::Usage(
            "name a topic to sync, or pass --all for every topic, or --query for a one-off search",
        )),
        1 => Ok(()),
        _ => Err(Error::Usage("choose one of a topic name, --all or --query")),
    }
}
/// The installed Google Workspace CLI. Looking it up on PATH first also finds
/// the script wrappers npm installs on Windows.
fn workspace(root: &ArgMatches) -> Result<Client, gws_cache::Error> {
    Client::new(
        which::which("gws").unwrap_or_else(|_| "gws".into()),
        *root
            .get_one::<Duration>("timeout")
            .expect("validated timeout"),
    )
}
fn channel() -> (Progress, mpsc::UnboundedReceiver<String>) {
    let (sender, lines) = mpsc::unbounded_channel();
    (Progress::new(sender), lines)
}
/// Runs a synchronization while printing its status lines as they arrive.
async fn reporting<T>(
    sync: impl Future<Output = T>,
    mut lines: mpsc::UnboundedReceiver<String>,
    err: &mut dyn Write,
    mode: Mode,
) -> T {
    let mut sync = pin!(sync);
    loop {
        // A closed stderr must not stop a running synchronization.
        tokio::select! {
            biased;
            Some(line) = lines.recv() => {
                let _ = output::progress(err, mode, &line);
            }
            result = &mut sync => {
                while let Ok(line) = lines.try_recv() {
                    let _ = output::progress(err, mode, &line);
                }
                return result;
            }
        }
    }
}
/// Prints one outcome, leading with the shortfall: a caller that reads only the
/// success line must not mistake a partial sync for a complete one.
fn report(out: &mut dyn Write, mode: Mode, result: &MailSyncResult) -> std::io::Result<()> {
    let target = &result.target;
    if let Some(error) = &result.error {
        return output::status(out, mode, Tag::Error, &format!("{target}: {error}"));
    }
    if result.threads_remaining > 0 {
        output::status(
            out,
            mode,
            Tag::Warn,
            &format!(
                "{target}: {} of {} new conversations fetched; {} remaining, run again or raise --max-threads",
                result.threads_fetched,
                result.threads_fetched + result.threads_remaining,
                result.threads_remaining
            ),
        )?;
    }
    output::status(
        out,
        mode,
        Tag::Ok,
        &format!(
            "{target}: {} conversations, {} messages",
            result.threads_fetched, result.messages_ingested
        ),
    )
}

pub async fn run(
    root: &ArgMatches,
    out: &mut dyn Write,
    err: &mut dyn Write,
    mode: Mode,
    cancel: &CancellationToken,
) -> Result<(), Error> {
    let path = args::selected_cache(root.get_one::<PathBuf>("db").map(PathBuf::as_path));
    let (subject, group) = root.subcommand().expect("required subject");
    let (verb, sub) = group.subcommand().expect("required verb");
    let now = Utc::now().trunc_subsecs(0);
    if subject == "message" && verb == "sync" {
        require_one_target(sub)?;
    }
    // Cross-flag calendar validation is entirely offline and precedes file access.
    if subject == "event"
        && verb == "sync"
        && window(sub, "past")
            .start(now)?
            .zip(window(sub, "future").end(now)?)
            .is_some_and(|(s, e)| e <= s)
    {
        return Err(gws_cache::Error::Invalid(
            "calendar window end must be later than its start".into(),
        )
        .into());
    }
    if cancel.is_cancelled() {
        return Err(gws_cache::Error::Cancelled.into());
    }
    let mut store = Store::open(&path)?;
    match (subject, verb) {
        ("topic", "add") => {
            let topic =
                store.create_topic(text(sub, "topic"), text(sub, "name"), text(sub, "query"))?;
            output::status(
                out,
                mode,
                Tag::Ok,
                &format!("Now tracking {:?} ({})", topic.slug, topic.display_name),
            )?;
        }
        ("topic", "list") => output::rows(
            out,
            mode,
            &["slug", "name", "search", "last_synced"],
            store
                .topics()?
                .into_iter()
                .map(|t| {
                    vec![
                        t.slug,
                        t.display_name,
                        t.query,
                        date(t.last_synced_at, mode),
                    ]
                })
                .collect(),
            "No topics tracked yet.",
        )?,
        ("topic", "rm") => {
            store.delete_topic(text(sub, "topic"))?;
            output::status(
                out,
                mode,
                Tag::Ok,
                &format!("Stopped tracking {:?}", text(sub, "topic")),
            )?;
        }
        ("cache", "status") => {
            let stats = store.stats()?;
            output::rows(
                out,
                mode,
                &[
                    "location",
                    "topics",
                    "conversations",
                    "messages",
                    "calendar_events",
                ],
                vec![vec![
                    cli_command_kit::display_path(&path),
                    stats.topics.to_string(),
                    stats.threads.to_string(),
                    stats.messages.to_string(),
                    stats.calendar_events.to_string(),
                ]],
                "",
            )?;
        }
        ("message", "search") => {
            let messages = store.messages(&MessageFilter {
                keyword: text(sub, "words").into(),
                topic: filter(sub, "topic"),
                human_only: enabled(sub, "human-only"),
                since: window(sub, "since").start(now)?,
                ..Default::default()
            })?;
            if json(sub) {
                output::json(out, &messages)?;
            } else {
                output::rows(
                    out,
                    mode,
                    &["date", "from", "subject", "snippet"],
                    messages
                        .into_iter()
                        .map(|m| {
                            vec![
                                if mode == Mode::Agent {
                                    m.date_iso
                                } else {
                                    DateTime::parse_from_rfc3339(&m.date_iso)
                                        .map_or(m.date_iso.clone(), |d| d.format(DATE).to_string())
                                },
                                if m.from_name.is_empty() {
                                    m.from_address
                                } else {
                                    m.from_name
                                },
                                m.subject,
                                m.snippet,
                            ]
                        })
                        .collect(),
                    "No saved email matches that search.",
                )?;
            }
        }
        ("message", "export") => {
            let body = gws_cache::export_topic(
                &store,
                text(sub, "topic"),
                &ExportOptions {
                    human_only: enabled(sub, "human-only"),
                    format: if json(sub) {
                        ExportFormat::Json
                    } else {
                        ExportFormat::Markdown
                    },
                    since: window(sub, "since"),
                },
                now,
            )?;
            writeln!(out, "{body}")?;
        }
        ("message", "sync") => {
            let client = workspace(root)?;
            let (progress, lines) = channel();
            let rules = Classifier::load(&args::rules_path())?;
            let options = MailOptions {
                force_full: enabled(sub, "force-full"),
                since: window(sub, "since"),
                since_explicit: explicit(sub, "since"),
                max_threads: match *sub.get_one::<i64>("max-threads").expect("defaulted limit") {
                    limit if limit > 0 => usize::try_from(limit).unwrap_or(usize::MAX),
                    _ => MailOptions::default().max_threads,
                },
                progress,
            };
            let all = enabled(sub, "all");
            let sync = async {
                Ok::<_, gws_cache::Error>(if all {
                    gws_cache::sync_all_topics(&mut store, &client, &rules, &options, cancel, now)
                        .await?
                } else if let Some(query) = filter(sub, "query") {
                    vec![
                        gws_cache::sync_query(
                            &mut store, &client, &rules, &query, &options, cancel, now,
                        )
                        .await?,
                    ]
                } else {
                    vec![
                        gws_cache::sync_topic(
                            &mut store,
                            &client,
                            &rules,
                            text(sub, "topic"),
                            &options,
                            cancel,
                            now,
                        )
                        .await?,
                    ]
                })
            };
            let results = reporting(sync, lines, err, mode).await?;
            for warning in results.iter().flat_map(|r| &r.warnings) {
                output::status(err, mode, Tag::Warn, warning)?;
            }
            if json(sub) {
                if all {
                    output::json(out, &results)?;
                } else {
                    output::json(out, &results[0])?;
                }
            } else if results.is_empty() {
                writeln!(out, "No topics tracked yet.")?;
            } else {
                for result in &results {
                    report(out, mode, result)?;
                }
            }
            let failures = results.iter().filter(|r| r.error.is_some()).count();
            if failures > 0 {
                return Err(Error::Partial(failures));
            }
        }
        ("event", "sync") => {
            let client = workspace(root)?;
            let (progress, lines) = channel();
            let options = CalendarOptions {
                calendar_id: text(sub, "calendar-id").into(),
                past: window(sub, "past"),
                future: window(sub, "future"),
                force_full: enabled(sub, "force-full"),
                window_explicit: explicit(sub, "past") || explicit(sub, "future"),
                progress,
            };
            let sync = gws_cache::sync_calendar(&mut store, &client, &options, cancel, now);
            let result = reporting(sync, lines, err, mode).await?;
            if json(sub) {
                output::json(out, &result)?;
            } else {
                output::status(
                    out,
                    mode,
                    Tag::Ok,
                    &format!(
                        "{}: {} entries saved ({} cancelled)",
                        result.calendar_id, result.events_ingested, result.events_deleted
                    ),
                )?;
            }
        }
        ("event", "search") => {
            let events = store.events(&EventFilter {
                keyword: text(sub, "words").into(),
                calendar: filter(sub, "calendar-id"),
                topic: filter(sub, "topic"),
                since: window(sub, "since").start(now)?,
            })?;
            if json(sub) {
                output::json(out, &events)?;
            } else {
                output::rows(
                    out,
                    mode,
                    &["date", "time", "summary", "status", "location"],
                    events
                        .into_iter()
                        .map(|e| {
                            vec![
                                e.start_time.map_or_else(
                                    || "unknown".into(),
                                    |t| match mode {
                                        Mode::Human => t.format(DATE).to_string(),
                                        Mode::Agent if e.all_day => {
                                            t.format("%Y-%m-%d").to_string()
                                        }
                                        Mode::Agent => rfc3339(t),
                                    },
                                ),
                                e.start_time
                                    .filter(|_| !e.all_day)
                                    .map_or(String::new(), |t| t.format("%H:%M").to_string()),
                                e.summary,
                                e.status,
                                e.location,
                            ]
                        })
                        .collect(),
                    "No saved calendar entries match that search.",
                )?;
            }
        }
        _ => unreachable!("native command tree restricts dispatch"),
    }
    Ok(())
}
