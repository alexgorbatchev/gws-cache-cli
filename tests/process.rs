#![cfg(unix)]
use serde_json::{Value, json};
use std::{
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Output},
};

fn fixture() -> tempfile::TempDir {
    std::fs::create_dir_all(".tmp").unwrap();
    tempfile::Builder::new()
        .prefix("process-")
        .tempdir_in(".tmp")
        .unwrap()
}
fn executable(dir: &Path, script: &str) {
    let path = dir.join("gws.next");
    std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::rename(path, dir.join("gws")).unwrap();
}
fn command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_gws-cache"));
    let mut paths = vec![dir.to_path_buf()];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    command
        .env("PATH", std::env::join_paths(paths).unwrap())
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("AGENT", "1")
        .args(["--db", dir.join("cache.db").to_str().unwrap()])
        .args(args);
    command
}
fn run(dir: &Path, args: &[&str]) -> Output {
    command(dir, args).output().unwrap()
}
fn okay(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}
fn json_output(dir: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&okay(run(dir, args))).unwrap()
}
fn fixture_script() -> String {
    let detail = json!({"id":"thread","historyId":"100","messages":[{"id":"message","internalDate":"1780300800000","snippet":"Some &amp; details\nnext","payload":{"headers":[{"name":"From","value":"Alice <alice@example.org>"},{"name":"Subject","value":"Work details"}]}},{"id":"auto","internalDate":"1780300800001","snippet":"receipt","payload":{"headers":[{"name":"From","value":"noreply@example.org"}]}}]});
    format!(
        "printf '%s\\n' \"$*\" >> \"$XDG_CONFIG_HOME/../calls\"\ncase \"$*\" in\n*'threads list'*) printf '%s\\n' '{{\"threads\":[{{\"id\":\"thread\",\"historyId\":\"100\"}}]}}' ;;\n*'threads get'*) printf '%s\\n' '{detail}' ;;\n*'calendar events list'*) printf '%s\\n' '{{\"items\":[{{\"id\":\"event\",\"summary\":\"Work day\",\"status\":\"confirmed\",\"location\":\"Office\",\"start\":{{\"date\":\"2026-06-01\"}},\"end\":{{\"date\":\"2026-06-02\"}}}},{{\"id\":\"cancelled\",\"status\":\"cancelled\"}}],\"nextSyncToken\":\"cursor\"}}' ;;\nesac"
    )
}

#[test]
fn gmail_sync_search_export_and_incremental_flags_use_real_subprocesses() {
    let temp = fixture();
    let dir = temp.path().canonicalize().unwrap();
    std::fs::create_dir_all(dir.join("config")).unwrap();
    executable(&dir, &fixture_script());
    okay(run(&dir, &["topic", "add", "work", "--name", "Work"]));
    let result = json_output(
        &dir,
        &[
            "message",
            "sync",
            "work",
            "--since",
            "all",
            "--format",
            "json",
            "--timeout",
            "0",
        ],
    );
    assert_eq!(result["messages_ingested"], 2);
    assert_eq!(
        json_output(
            &dir,
            &[
                "message",
                "search",
                "--since",
                "all",
                "--human-only",
                "--format",
                "json"
            ]
        )
        .as_array()
        .unwrap()
        .len(),
        1
    );
    let table = okay(run(
        &dir,
        &["message", "search", "--since", "all", "--human-only=false"],
    ));
    assert!(
        table.contains("from:Alice") && table.contains("Work details") && table.contains("noreply")
    );
    let mut human = command(&dir, &["message", "search", "--since", "all"]);
    human.env("AGENT", "0");
    assert!(okay(human.output().unwrap()).contains("│ DATE"));
    let markdown = okay(run(&dir, &["message", "export", "work", "--since", "all"]));
    assert!(markdown.contains("Some & details next"));
    assert!(!markdown.contains("receipt"));
    assert_eq!(
        json_output(
            &dir,
            &[
                "message",
                "export",
                "work",
                "--since",
                "all",
                "--format",
                "json",
                "--human-only=false"
            ]
        )
        .as_array()
        .unwrap()
        .len(),
        2
    );
    assert_eq!(
        json_output(&dir, &["message", "sync", "work", "--format", "json"])["threads_fetched"],
        0
    );
    assert_eq!(
        json_output(
            &dir,
            &[
                "message",
                "sync",
                "work",
                "--force-full",
                "--since",
                "all",
                "--format",
                "json"
            ]
        )["threads_fetched"],
        1
    );
    assert_eq!(
        json_output(
            &dir,
            &[
                "message",
                "sync",
                "--query",
                "is:unread",
                "--format",
                "json"
            ]
        )["threads_fetched"],
        0
    );
    assert_eq!(
        json_output(&dir, &["message", "sync", "--all", "--format", "json"])
            .as_array()
            .unwrap()
            .len(),
        1
    );
    okay(run(&dir, &["message", "sync", "--all"]));
    assert!(okay(run(&dir, &["topic", "list"])).contains("last_synced:20"));
    let mut human = command(&dir, &["topic", "list"]);
    human.env("AGENT", "0");
    okay(human.output().unwrap());
    assert!(okay(run(&dir, &["cache", "status"])).contains("messages:2"));
    let calls = std::fs::read_to_string(dir.join("calls")).unwrap();
    assert!(calls.contains("after:") && calls.contains("--format json"));
    okay(run(&dir, &["topic", "rm", "work"]));
    assert_eq!(
        json_output(
            &dir,
            &["message", "search", "--since", "all", "--format", "json"]
        )
        .as_array()
        .unwrap()
        .len(),
        2
    );
}

#[test]
fn calendar_explicit_windows_replace_a_warm_cursor_and_preserve_all_day_dates() {
    let temp = fixture();
    let dir = temp.path().canonicalize().unwrap();
    std::fs::create_dir_all(dir.join("config")).unwrap();
    executable(&dir, &fixture_script());
    assert_eq!(
        json_output(
            &dir,
            &[
                "event", "sync", "--past", "all", "--future", "all", "--format", "json"
            ]
        )["events_deleted"],
        1
    );
    okay(run(&dir, &["event", "sync"]));
    let calls = std::fs::read_to_string(dir.join("calls")).unwrap();
    assert!(calls.lines().last().unwrap().contains("syncToken"));
    okay(run(&dir, &["event", "sync", "--past", "30d"]));
    let calls = std::fs::read_to_string(dir.join("calls")).unwrap();
    let last = calls.lines().last().unwrap();
    assert!(last.contains("timeMin") && !last.contains("syncToken"));
    let table = okay(run(&dir, &["event", "search", "--since", "all"]));
    assert!(table.contains("date:2026-06-01\ttime:\tsummary:Work day"));
    assert!(table.contains("date:unknown"));
    assert_eq!(
        json_output(
            &dir,
            &["event", "search", "--since", "all", "--format", "json"]
        )
        .as_array()
        .unwrap()
        .len(),
        2
    );
    let mut human = command(&dir, &["event", "search", "--since", "all"]);
    human.env("AGENT", "0");
    assert!(okay(human.output().unwrap()).contains("Work day"));
    okay(run(
        &dir,
        &["event", "sync", "--force-full", "--calendar-id", "other"],
    ));
}

#[test]
fn partial_thread_failures_and_failed_topics_keep_json_clean_and_return_failure() {
    let temp = fixture();
    let dir = temp.path().canonicalize().unwrap();
    std::fs::create_dir_all(dir.join("config")).unwrap();
    executable(
        &dir,
        "case \"$*\" in\n*'threads list'*) printf '%s\\n' '{\"threads\":[{\"id\":\"a\"},{\"id\":\"b\"}]}' ;;\n*) printf '%s\\n' 'detail unavailable' >&2; exit 1 ;;\nesac",
    );
    let result = run(
        &dir,
        &[
            "message",
            "sync",
            "work",
            "--max-threads",
            "1",
            "--format",
            "json",
        ],
    );
    assert!(result.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&result.stdout).unwrap()["threads_remaining"],
        2
    );
    assert!(String::from_utf8_lossy(&result.stderr).contains("WARN: thread a:"));
    let table = okay(run(
        &dir,
        &["message", "sync", "work", "--max-threads", "1"],
    ));
    assert_eq!(
        table,
        "WARN: work: 0 of 2 new conversations fetched; 2 remaining, run again or raise --max-threads\nOK: work: 0 conversations, 0 messages\n"
    );
    executable(
        &dir,
        "printf '%s\\n' '{\"error\":{\"code\":403,\"message\":\"Denied\"}}'; exit 1",
    );
    for format in ["table", "json"] {
        let result = run(&dir, &["message", "sync", "--all", "--format", format]);
        assert_eq!(result.status.code(), Some(1));
        let errors = String::from_utf8_lossy(&result.stderr);
        assert_eq!(errors.matches("ERR:").count(), 1);
        assert!(!errors.contains("Usage:"));
        if format == "table" {
            assert_eq!(
                String::from_utf8_lossy(&result.stdout),
                "ERR: work: gws failed with exit status 1 (HTTP 403): Denied\n"
            );
        } else {
            assert!(
                serde_json::from_slice::<Value>(&result.stdout).unwrap()[0]["error"]
                    .as_str()
                    .unwrap()
                    .contains("Denied")
            );
        }
    }
}

#[test]
fn classifier_errors_only_affect_incoming_mail_and_empty_all_is_a_json_array() {
    let temp = fixture();
    let dir = temp.path().canonicalize().unwrap();
    std::fs::create_dir_all(dir.join("config/gws-cache")).unwrap();
    executable(&dir, "printf '%s\\n' '{\"threads\":[]}'");
    assert_eq!(
        json_output(&dir, &["message", "sync", "--all", "--format", "json"]),
        json!([])
    );
    assert!(okay(run(&dir, &["message", "sync", "--all"])).contains("No topics tracked yet."));
    std::fs::write(dir.join("config/gws-cache/classifier.json"), "bad JSON").unwrap();
    let result = run(&dir, &["message", "sync", "--query", "is:unread"]);
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&result.stderr)
            .matches("ERR:")
            .count(),
        1
    );
    okay(run(&dir, &["cache", "status"]));
    okay(run(&dir, &["message", "search"]));
    let result = run(&dir, &["message", "export", "missing"]);
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("topic not found"));
}

#[test]
fn go_flag_forms_progress_and_empty_filters_are_accepted() {
    let temp = fixture();
    let dir = temp.path().canonicalize().unwrap();
    std::fs::create_dir_all(dir.join("config")).unwrap();
    executable(&dir, &fixture_script());
    assert_eq!(
        okay(run(
            &dir,
            &[
                "topic",
                "add",
                "work",
                "--name",
                "Work",
                "--query",
                "-label:other"
            ],
        )),
        "OK: Now tracking \"work\" (Work)\n"
    );
    let synced = run(
        &dir,
        &[
            "message",
            "sync",
            "work",
            "--all=false",
            "--query=",
            "--force-full=1",
            "--max-threads",
            "-1",
            "--since",
            "all",
        ],
    );
    assert_eq!(
        String::from_utf8_lossy(&synced.stderr)
            .lines()
            .collect::<Vec<_>>(),
        [
            "Querying Gmail for \"work\": \"-label:other\"...",
            "Found 1 conversation(s) for topic \"work\"",
            "[1/1] Ingested thread thread (2 msgs)",
        ]
    );
    assert_eq!(okay(synced), "OK: work: 1 conversations, 2 messages\n");
    let mut human = command(&dir, &["event", "sync", "--past", "all", "--future", "all"]);
    let synced = human.env("AGENT", "0").output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&synced.stderr)
            .lines()
            .collect::<Vec<_>>(),
        [
            "[gws-cache] Running windowed sync for calendar \"primary\" (the beginning to the end of time)...",
            "[gws-cache] Fetched 2 calendar event(s)",
            "[gws-cache] [2/2] Ingested calendar event: \"\"",
            "[gws-cache] Calendar sync complete: 2 ingested (1 cancelled/deleted).",
        ]
    );
    assert_eq!(
        okay(synced),
        "[OK] primary: 2 entries saved (1 cancelled)\n"
    );
    for (subject, filters) in [
        ("message", &["--topic="][..]),
        ("event", &["--topic=", "--calendar-id="]),
    ] {
        let mut args = vec![subject, "search", "--since", "all", "--format", "JSON"];
        args.extend(filters);
        assert_eq!(
            json_output(&dir, &args).as_array().unwrap().len(),
            2,
            "{subject}"
        );
    }
    let messages = json_output(
        &dir,
        &["message", "search", "--since", "all", "--format", "json"],
    );
    assert_eq!(messages[0]["topic_id"], 1);
    let events = okay(run(
        &dir,
        &["event", "search", "--format", "json", "--since", "all"],
    ));
    assert!(events.contains("\"topic_id\": 1"), "{events}");
    let mut human = command(&dir, &["message", "search", "--since", "all"]);
    let table = okay(human.env("AGENT", "0").output().unwrap());
    assert!(table.contains("Jun 01, 2026"), "{table}");
    let mut human = command(&dir, &["topic", "list"]);
    assert!(okay(human.env("AGENT", "0").output().unwrap()).contains("LAST SYNCED"));
    let mut human = command(&dir, &["topic", "rm", "missing"]);
    let failed = human.env("AGENT", "0").output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&failed.stderr),
        "[ERROR] \"missing\": topic not found\n"
    );
    assert_eq!(
        okay(run(&dir, &["topic", "rm", "work"])),
        "OK: Stopped tracking \"work\"\n"
    );
}

#[test]
fn a_quoted_home_path_is_expanded_and_an_empty_one_selects_the_default() {
    let temp = fixture();
    let dir = temp.path().canonicalize().unwrap();
    for (db, location) in [
        ("~/custom/cache.db", "custom/cache.db"),
        ("", "xdg/gws-cache/cache.db"),
    ] {
        let mut status = Command::new(env!("CARGO_BIN_EXE_gws-cache"));
        status
            .env("HOME", &dir)
            .env("XDG_CACHE_HOME", dir.join("xdg"))
            .env("AGENT", "1")
            .args(["cache", "status", "--db", db]);
        assert!(okay(status.output().unwrap()).starts_with(&format!("location:~/{location}\t")));
        assert!(dir.join(location).exists());
    }
}

#[test]
fn a_missing_workspace_cli_is_named() {
    let temp = fixture();
    let dir = temp.path().canonicalize().unwrap();
    let mut sync = command(&dir, &["message", "sync", "--query", "x"]);
    let failed = sync.env("PATH", &dir).output().unwrap();
    assert_eq!(failed.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&failed.stderr).contains("ERR: running gws: "));
}

#[test]
fn deadlines_signals_metadata_and_offline_validation_have_native_exit_behavior() {
    let temp = fixture();
    let dir = temp.path().canonicalize().unwrap();
    std::fs::create_dir_all(dir.join("config")).unwrap();
    executable(&dir, "sleep 60");
    let result = run(
        &dir,
        &["message", "sync", "--query", "x", "--timeout", "20ms"],
    );
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("timed out"));
    for signal in ["-INT", "-TERM"] {
        let child = command(&dir, &["message", "sync", "--query", "x", "--timeout", "0"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert!(
            Command::new("kill")
                .args([signal, &child.id().to_string()])
                .status()
                .unwrap()
                .success()
        );
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.code(), Some(130), "{signal}");
        assert_eq!(
            String::from_utf8_lossy(&result.stderr)
                .matches("ERR:")
                .count(),
            1
        );
    }
    assert_eq!(okay(run(&dir, &["-v"])), "2.1.0\n");
    assert!(okay(run(&dir, &["skill"])).contains("npx skills add"));
    for shell in ["bash", "zsh", "fish", "powershell", "elvish"] {
        assert!(!okay(run(&dir, &["completion", shell])).is_empty());
    }
    let no_cache = fixture();
    let mut help = command(no_cache.path(), &["--help"]);
    help.env("COLUMNS", "40").env("AGENT", "0");
    let help = okay(help.output().unwrap());
    assert!(
        help.lines().all(|line| line.chars().count() <= 40),
        "{help}"
    );
    let result = run(
        no_cache.path(),
        &[
            "event",
            "sync",
            "--past",
            "2026-12-01",
            "--future",
            "2026-01-01",
        ],
    );
    assert_eq!(result.status.code(), Some(1));
    assert!(!no_cache.path().join("cache.db").exists());
    let result = run(
        no_cache.path(),
        &["cache", "status", "--db", no_cache.path().to_str().unwrap()],
    );
    assert_eq!(result.status.code(), Some(1));
}

#[test]
fn skill_install_help_and_existing_completion_work() {
    let binary = env!("CARGO_BIN_EXE_gws-cache");
    let install = std::process::Command::new(binary)
        .env("AGENT", "0")
        .args(["skill", "install", "--help"])
        .output()
        .unwrap();
    assert!(
        install.status.success(),
        "{}",
        String::from_utf8_lossy(&install.stderr)
    );
    assert!(String::from_utf8(install.stdout).unwrap().contains("<dir>"));

    let parent = std::path::Path::new(binary).parent().unwrap();
    let collision = std::process::Command::new(binary)
        .env("AGENT", "0")
        .args(["skill", "install"])
        .arg(parent)
        .output()
        .unwrap();
    assert!(!collision.status.success());
    let diagnostics = [collision.stdout, collision.stderr].concat();
    assert!(
        String::from_utf8(diagnostics)
            .unwrap()
            .contains("skill destination already exists")
    );

    let completion = std::process::Command::new(binary)
        .env("AGENT", "0")
        .args(["completion", "bash"])
        .output()
        .unwrap();
    assert!(
        completion.status.success(),
        "{}",
        String::from_utf8_lossy(&completion.stderr)
    );
    assert!(
        String::from_utf8(completion.stdout)
            .unwrap()
            .contains("complete ")
    );
}
