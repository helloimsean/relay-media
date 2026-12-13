# Contributing to Relay Media

Start with the [build instructions](README.md#build-from-source). Keep changes focused. For a bug report, include the operating system, tool versions, steps to reproduce and actual result. Please [report security issues privately](SECURITY.md).

Before opening a pull request, run these checks from the repository root.

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

For changes to media handling, put yt-dlp, FFmpeg and FFprobe on PATH and run `cargo test --locked -- --include-ignored`. The integration tests use temporary media and loopback HTTP. For UI changes, check the default and minimum window sizes and include screenshots with sample data.

Keep external commands off the UI thread. Pass arguments separately without a shell. Preserve cancellation, output collision checks and backward compatibility with saved settings. Commit Cargo.lock when dependency resolution changes.
