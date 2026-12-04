---
created_on: 2026-10-14 18:22
last_modified: 2026-11-30 13:30
status: current
---

# GWS Cache CLI

`gws-cache` manages a local Gmail and Calendar cache through the internal `crates/gws-cache` package in this repository's Cargo workspace. Use Rust, Cargo, just and the installed `gws` for runtime synchronization.

The final Go implementation is on the `go-legacy` branch.

## Commands

- Prepare development dependencies: `just setup`.
- Run: `just run cache status`.
- Agent mode: `just run-ai cache status`.
- Test: `just test`.
- Format and lint: `just lint`.
- Full local gate: `just check`.
- Optimized executable: `just build`, producing `bin/gws-cache`.
- CI (`.github/workflows/ci.yml`) runs `just check` on Linux. Pushing a `v*` tag builds and publishes release archives named `gws-cache_<version>_<os>_<arch>` plus `checksums.txt`.

## Contracts

- Keep CLI parsing native to Clap. Validate arguments and cross-flag windows before opening the cache; load classification rules only for incoming mail.
- Use the internal library's concrete SQLite, classification, sync and export APIs. Preserve overlapping topic membership, composite calendar identity, sparse cancellation and atomic cursor commits.
- Keep timeout per subprocess. Nonpositive Go durations disable the deadline while SIGINT/SIGTERM cancellation remains active. Preserve Unix group termination and child reaping.
- Keep JSON stdout a single valid document, including empty arrays. Emit progress, skipped-thread warnings and the single returned error through stderr. In table output, report a partial sync and a failed topic on stdout beside the result they qualify. Any failed topic in an all-topic sync must make the command fail after reporting outcomes.
- Keep caches readable by the Go releases: retain their columns, store unknown times as Go's zero time, and never reset a cache another version can open.
- Accept what the Go releases accepted on the command line: empty filters mean unset, boolean flags take `=true`/`=false`, and string values may start with a dash.
- Route printed paths through `cli-command-kit`; retain original paths for filesystem and subprocess operations. Preserve actual cached contents in JSON/export data.
- Generate shell completion into memory before writing to fallible output.
- Maintain `skills/gws-cache/SKILL.md` in the same change as commands, arguments, flags, defaults, environment, output and side effects; update metadata and run its live interface check. Keep one canonical usage file; the executable prints its compiled installation pointer.
- For executable behavior changes, add or update meaningful behavioral tests and apply the coverage scope and metrics in the `programming` skill. Keep red/green and source-disable/restore evidence under `.tmp/`.
- Use isolated local subprocesses and SQLite fixtures for verification. Never read user credentials, cache or mail, or perform live Google requests as a test shortcut.
- Scope formatters to this package and preserve ownership of other packages. Keep standing rules here and progress/evidence in separate documents.
