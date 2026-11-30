Search and export Gmail and Google Calendar from a local SQLite cache.

# What It Does

- Tracks topics backed by Gmail queries and caches thread snippets.
- Synchronizes calendar events, including updates and cancellations.
- Searches and exports saved records offline in human or agent mode.

# How It Works

- Add a topic, then sync it through your authenticated `gws` installation.
- Repeat bounded mail syncs to collect remaining threads; unchanged histories reuse cached records.
- Search saved mail and events or export a chronological topic timeline.

# How it Really Works

- Every domain command opens the selected SQLite database, creating it when missing. The default is `$XDG_CACHE_HOME/gws-cache/cache.db` or the platform cache directory. This local cache contains email addresses, snippets and calendar details.
- Online commands execute `gws`; offline searches, topic management, exports and status do not request cloud data. Gmail full message bodies and attachments are not downloaded.
- Mail classification reads optional `gws-cache/classifier.json` under the XDG/platform config directory. Its `sender_patterns` and `snippet_patterns` are Go regular expressions added to the built-in ones, except that `\w`, `\d`, `\s` and `\b` match Unicode. Invalid custom rules fail mail sync while offline commands remain usable.
- Mail sync limits uncached fetch attempts to 25 per topic/query by default. Remaining work is explicit; failed downloads remain in the backlog. Topics can share the same cached thread.
- Calendar records and their cursor commit atomically. Explicit windows and `--force-full` replace the calendar's cached events with the requested window; only HTTP 410 expires a cursor. A failed replacement after 410 leaves that calendar empty.
- Opening a cache written by the Go releases (2.0.1 and earlier) upgrades it in place and keeps every record. Those releases can still read the upgraded cache and sync mail into it, but their `event sync` fails on it. Removing topics retains cached records.
- Human output uses tables; `AGENT=1` uses compact key:value records. Text records and statuses neutralize control characters; cached data and JSON retain their contents. JSON stdout remains one document, including empty arrays. Progress, skipped-thread warnings and the final error go to stderr; table output reports an incomplete sync on stdout beside its result. Exit 0 includes bounded partial thread sync, 1 reports failures, and 130 reports local cancellation.
- Nonpositive `--timeout` disables the deadline. Positive deadlines apply to each subprocess, including pipe drainage. Unix cancellation terminates the subprocess group; non-Unix cancellation stops the direct child.

# Installation

Download the archive for your platform from [GitHub Releases](https://github.com/alexgorbatchev/gws-cache-cli/releases) and put the `gws-cache` executable on `PATH`. Releases cover Linux, macOS and Windows on amd64 and arm64. Contributor build instructions are in [AGENTS.md](AGENTS.md). The last Go revision is on the `go-legacy` branch.

# Setup

- [Google Workspace CLI](https://github.com/googleworkspace/cli) — install and authenticate `gws` for Gmail and Calendar sync. Offline operations require no Google credentials.

# Quick Start

```sh
gws-cache topic add work --name Work --query 'label:work'
AGENT=1 gws-cache topic list
gws-cache message sync work --format json
gws-cache message search planning --topic work --since all --format json
gws-cache message export work --since all
gws-cache event sync --past 30d --future 8w
```

Sample Output after adding the topic, as verified by the offline fixture:

```text
slug:work	name:Work	search:label:work	last_synced:never
```

# Options & Flags

| Flag | Short | Default | Description |
| :--- | :--- | :--- | :--- |
| `--db <path>` | — | Platform cache path | SQLite cache file; a quoted `~/` expands. The XDG cache directory takes priority over the platform one. |
| `--timeout <duration>` | — | `2m0s` | Per-request Go duration; nonpositive disables deadline. |
| `--version` | `-v` | `false` | Print raw version and exit. |
| `--help` | `-h` | `false` | Print help without opening the cache. |

`gws-cache topic add`

| Flag | Short | Default | Description |
| :--- | :--- | :--- | :--- |
| `--name` | — | Empty | Display name, falling back to topic slug. |
| `--query` | — | Empty | Gmail query, falling back to display name. |

`gws-cache message sync`

| Flag | Short | Default | Description |
| :--- | :--- | :--- | :--- |
| `--all` | — | `false` | Sync every tracked topic. |
| `--query` | — | Unset | Ad-hoc query; choose this, a topic, or all. |
| `--force-full` | — | `false` | Refetch unchanged matching threads. |
| `--since` | — | `4w` | Lookback window; explicit values replace warm state. |
| `--max-threads` | — | `25` | Uncached fetch-attempt budget per topic/query; zero or less means 25. |
| `--format` | — | `table` | Table or JSON. |

`gws-cache message search`

| Flag | Short | Default | Description |
| :--- | :--- | :--- | :--- |
| `--topic` | — | Unset | Topic filter. |
| `--since` | — | `14d` | Lookback window. |
| `--human-only` | — | `false` | Select human email. |
| `--format` | — | `table` | Table or JSON. |

`gws-cache message export`

| Flag | Short | Default | Description |
| :--- | :--- | :--- | :--- |
| `--human-only` | — | `true` | Select human email; `=false` includes automated mail. |
| `--since` | — | `4w` | Lookback window. |
| `--format` | — | `markdown` | Markdown or JSON. |

`gws-cache event sync`

| Flag | Short | Default | Description |
| :--- | :--- | :--- | :--- |
| `--calendar-id` | — | `primary` | Calendar to cache. |
| `--past` | — | `4w` | Past window. |
| `--future` | — | `4w` | Future window. |
| `--force-full` | — | `false` | Replace cached scope. |
| `--format` | — | `table` | Table or JSON. |

`gws-cache event search`

| Flag | Short | Default | Description |
| :--- | :--- | :--- | :--- |
| `--calendar-id` | — | `primary` | Calendar filter. |
| `--topic` | — | Unset | Matched-topic filter. |
| `--since` | — | `4w` | Lookback window. |
| `--format` | — | `table` | Table or JSON. |

Window syntax is `all`, UTC `YYYY-MM-DD`, or integer h/d/w/m/y (30-day months, 365-day years). Optional booleans accept bare flags or `=true`/`=false`.

# Known Limits

Automated checks use local SQLite files and stand-in `gws` executables on Linux; they never contact Google. `gws-cache skill` prints how to install the [usage skill](skills/gws-cache/SKILL.md). The [library](crates/gws-cache/README.md) documents migration and storage details.

# License

MIT License, copyright 2026 Alex Gorbatchev. See [LICENSE](LICENSE).
