---
name: gws-cache
description: Use when synchronizing Gmail threads or Google Calendar events into the local gws-cache SQLite cache, managing tracked topics, or searching and exporting the cached records offline.
author: alexgorbatchev
metadata:
  created_on: 2026-10-14 18:22
  last_modified: 2026-12-16 05:38
  status: current
---

Set `AGENT=1`, `true`, or `yes` for compact key:value records and status prefixes.

```sh
AGENT=1 gws-cache topic add work --name Work --query 'label:work'
AGENT=1 gws-cache message sync work --max-threads 25 --format json
AGENT=1 gws-cache message search 'planning' --topic work --since all --human-only --format json
AGENT=1 gws-cache message export work --since all --format markdown
AGENT=1 gws-cache event sync --past 30d --future 8w --format json
AGENT=1 gws-cache event search --since all --format json
AGENT=1 gws-cache cache status
```

## Global interface

`gws-cache` and a subject without a verb (`gws-cache topic`, `gws-cache message`, `gws-cache event`, `gws-cache cache`) print help and exit 0. Global flags go before or after subcommands.

| Flag | Type | Default | Contract |
| :--- | :--- | :--- | :--- |
| `--db` | path | unset | A leading `~/` expands; empty selects the default: `$XDG_CACHE_HOME/gws-cache/cache.db`, else the platform cache directory's `gws-cache/cache.db`, then `~/.cache/gws-cache/cache.db`, then `./cache.db`. |
| `--timeout` | duration | `2m0s` | Per `gws` subprocess, Go duration syntax. Zero or negative disables the deadline; cancellation still works. |
| `--version`, `-v` | bool | `false` | Root only; raw version, without opening the cache. |

Window values (`--since`, `--past`, `--future`) are `all` (or empty), a UTC `YYYY-MM-DD`, or a nonnegative integer with h/d/w/m/y (month 30 days, year 365). Relative windows count from now in UTC; calendar `--future` adds the duration. An explicit window bypasses the saved incremental state for that sync.

## Results, files and errors

Results go to stdout; progress, skipped-thread warnings, and the single final error go to stderr. Agent status lines are `OK:`, `WARN:`, `ERR:` (human `[OK]`, `[WARN]`, `[ERROR]`), and agent records are tab-separated key:value fields with control characters flattened. JSON results keep cached contents and are always one valid document, `[]` when empty. Displayed paths fold home to `~`.

Domain commands create the cache and missing parents (new directories 0700, database 0600 on Unix). The cache holds Gmail snippets, addresses, classifications, and calendar details, never full MIME bodies. A cache from the Go releases (2.0.1 and earlier) is upgraded in place; those releases can still read it and sync mail, but their `event sync` fails on it.

Sync commands run the installed `gws` with its own authentication environment and update the cache; topic, search, export, and status commands make no network requests. Mail sync loads extra classifier regexes from `$XDG_CONFIG_HOME/gws-cache/classifier.json` (else the platform config directory, `~/.config/gws-cache/classifier.json`, or `./classifier.json`): string arrays `sender_patterns` and `snippet_patterns` of Go regular expressions appended to the built-ins. A missing file is fine; malformed JSON or regexes fail mail sync.

Exit 0 success, including a bounded partial sync that reports remaining work; 1 validation, file, rules, subprocess, timeout, or output failure, including any failed topic under `--all`; 130 cancelled (SIGINT or SIGTERM, which also kill the `gws` subprocess group). A failed sync keeps earlier cached threads and topics; check search or status before rerunning. Calendar results and cursors commit atomically; HTTP 410 clears an expired calendar before refetching, and if the refetch fails that calendar stays empty.

## Topics

- `gws-cache topic add <name>` tracks a new topic; `<name>` is its unique slug. `--name` (string, default empty) is the display name, the slug when empty. `--query` (string, default empty) is the Gmail query, the display name when empty; values may start with `-`. An existing slug fails. Prints `OK: Now tracking "<name>" (<display name>)`.
- `gws-cache topic list` prints `slug`, `name`, `search`, `last_synced` (`never` if unsynced; RFC3339 in agent mode), or `No topics tracked yet.`
- `gws-cache topic rm <name>` (alias `remove`) deletes the topic and its memberships; cached mail and events remain. Prints `OK: Stopped tracking "<name>"`.

## `gws-cache message sync [topic]`

Takes exactly one target: `[topic]`, `--all`, or `--query`. An unknown topic is registered with its slug as name and query.

| Flag | Type | Default | Contract |
| :--- | :--- | :--- | :--- |
| `--all` | bool | `false` | Sync every topic in slug order; a failed topic does not stop the rest. |
| `--query` | string | unset | Ad-hoc Gmail search without creating a topic. |
| `--force-full` | bool | `false` | Refetch threads whose history is already cached. |
| `--since` | value | `4w` | Cold or full lookback. An explicit value replaces the saved watermark; warm syncs overlap 24 hours. |
| `--max-threads` | int64 | `25` | Uncached fetch attempts per target; zero or less means 25. Failed fetches count and stay in the backlog. |
| `--format` | string | `table` | `table` or `json`. |

JSON is one object per target (an array for `--all`, possibly empty) with target, threads_listed, threads_fetched, threads_remaining, messages_ingested, max_history_id, and optional warnings and error. Table mode prints `<target>: <n> conversations, <n> messages`. Rerun a bounded sync until `threads_remaining` is 0.

## Searching and exporting

- `gws-cache message search [words]` matches literal text in sender, subject, and snippet, newest first; quote multiword searches. `--topic` (string, default empty) filters membership; `--since` (value, default `14d`); `--human-only` (bool, default `false`) excludes automated mail; `--format` (string, default `table`) is table or json. JSON returns full message records with `topic_id` (topic that last fetched it, absent if none) and `topic_ids` (all its topics).
- `gws-cache message export <topic>` prints a chronological timeline. `--human-only` (bool, default `true`; pass `--human-only=false` for all mail); `--since` (value, default `4w`); `--format` (string, default `markdown`) is markdown or json. JSON is an array of id, thread_id, date_iso, date_display, from, subject, snippet, is_automated. A missing topic fails.
- `gws-cache event sync` fetches one calendar with expanded recurring events and cancellations. `--calendar-id` (string, default `primary`); `--past` and `--future` (value, default `4w` each; an end at or before the start fails); `--force-full` (bool, default `false`) replaces the calendar's cached scope, as do explicit `--past`/`--future`; otherwise the saved cursor fetches changes. `--format` (string, default `table`) is table or json; JSON has calendar_id, events_fetched, events_ingested, events_deleted.
- `gws-cache event search [words]` matches literal summary, description, location, and organizer text, oldest first. `--calendar-id` (string, default `primary`); `--topic` (string, default empty) filters by the topic matched at sync; `--since` (value, default `4w`; use `all` to include cancellations with unknown times); `--format` (string, default `table`). All-day events have an empty time; unknown dates show `unknown`. JSON returns full event records with nullable timestamps and `all_day`.
- `gws-cache cache status` prints location, topics, conversations, messages, calendar_events for the whole cache.

## Generated commands

These touch neither the cache nor the network. `gws-cache help [COMMAND]...` prints root or command help; `--help` / `-h` is a bool, default `false`, on every command. `gws-cache completion <shell>` prints a completion script. `gws-cache skill` prints the install command and skill URL; `gws-cache skill install <dir>` fetches the skill with Git, creates missing parents, rejects an existing `<dir>/gws-cache`, and prints `installed: <path>`.

## Contributing fixes

When you verify a bug in this tool or a mismatch between this skill and the tool, fix it in
<https://github.com/alexgorbatchev/gws-cache-cli> with a regression test that fails without the fix, and open a
pull request. Use a minimal sanitized reproduction; keep raw logs, transcripts, credentials, private
endpoints and caller data out of the pull request.
