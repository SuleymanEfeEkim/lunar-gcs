# How to run a SMALL task (read this first)

Your task file is named in the prompt. It is small on purpose: do exactly what it says and nothing more.

FIRST RULE: read ONLY the files (and line ranges) your task file names. Do NOT read AGENTS.md, docs, or other source files unless the task file lists them. Do not explore the repository.

SECOND RULE: do NOT run any terminal command until you have finished editing. Never run git, ls, dir, cat, type, find, grep or any command not listed below. A single unlisted command ends your session and all work is lost. Never read or write anything outside this repository; use relative paths.

The ONLY terminal commands you may run, typed EXACTLY like this, in the foreground, one at a time, and only the ones your task file asks for:
- cargo fmt --all
- cargo clippy --workspace --all-targets -- -D warnings
- cargo test --workspace
- cargo build -p lunar-gcs
- cargo check -p lunar-gcs
- cargo check -p lunar-app

Rust rules: no unwrap()/expect() outside tests; never hold a std Mutex guard across .await.

At the end print a two-line summary with the command results.
