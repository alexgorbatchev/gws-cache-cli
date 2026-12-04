mod gws_cache 'crates/gws-cache/justfile'

default:
    @just --list

# Prepare development dependencies
setup:
    rustup component add clippy rustfmt llvm-tools-preview
    command -v cargo-llvm-cov >/dev/null || cargo install --locked cargo-llvm-cov
    cargo fetch --locked

run *args:
    cargo run --package gws-cache-cli --locked --bin gws-cache -- {{ args }}

run-ai *args:
    AGENT=1 cargo run --package gws-cache-cli --locked --bin gws-cache -- {{ args }}

build:
    cargo build --package gws-cache-cli --locked --release --bin gws-cache
    mkdir -p bin
    cp target/release/gws-cache bin/gws-cache

[private]
_test:
    cargo test --package gws-cache-cli --locked --all-targets

[private]
_lint:
    cargo fmt --package gws-cache-cli -- --check
    cargo clippy --package gws-cache-cli --locked --all-targets -- -D warnings

coverage:
    cargo llvm-cov --package gws-cache-cli --exclude-from-report gws-cache --locked --all-targets --fail-under-lines 90

doc:
    RUSTDOCFLAGS='-D warnings' cargo doc --package gws-cache-cli --locked --no-deps

check: _lint _test coverage doc
    just gws_cache check

[private]
_fmt:
    cargo fmt --package gws-cache-cli -- --check

test: _test
    just gws_cache test

lint: _lint
    just gws_cache lint

fmt: _fmt
    just gws_cache fmt-check

# Remove ignored, reinstallable outputs and expired scratch files
clean:
    #!/bin/sh
    set -eu
    git config --no-includes --file .cleanup --list >/dev/null
    targets=$(git config --no-includes --file .cleanup --get-all clean.path) || test "$?" -eq 1
    printf '%s\n' "$targets" | while IFS= read -r target; do
        case "$target" in
            '') continue ;;
            /*|../*|*/../*|*/..|..|.|./*|*/./*) exit 1 ;;
            */) [ -d "$target" ] && [ ! -L "${target%/}" ] || continue ;;
            *) [ -f "$target" ] && [ ! -L "$target" ] || continue ;;
        esac
        git --literal-pathspecs clean -fdX -- "$target"
    done
    if [ -d .tmp ] && [ ! -L .tmp ] && git check-ignore -q -- .tmp/; then
        find .tmp -xdev -mindepth 1 -maxdepth 1 -type f -mtime +0 -ctime +0 \
            -exec git --literal-pathspecs clean -fX -- {} +
    fi
