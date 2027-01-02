# Development guide

The details behind the [README](../README.md): architecture, configuration, scripts, CI and deployment.

## Install

```bash
# Build and install from the official GitHub repository (needs a Rust toolchain, 1.88 or newer):
cargo install --locked --git https://github.com/KmerHosting/cli
kmerhosting --help
```

`cargo install` puts the binary in `~/.cargo/bin` (`%USERPROFILE%\.cargo\bin` on Windows). If your shell does not find `kmerhosting`, add that folder to `PATH`, for example on Windows PowerShell for the current terminal:

```powershell
$env:Path = "$HOME\.cargo\bin;$env:Path"
```

Set your API key in the environment:

```bash
export KMERHOSTING_API_KEY='kh_live_...'
```

For a staging or self-hosted API, set `KMERHOSTING_API_URL` or pass `--base-url`.

### The npm packages

`@kmerhosting/cli` is a small launcher; the program is in `@kmerhosting/cli-<system>`, one package per system, listed in `optionalDependencies`. `npm/build.mjs` writes the six packages from the archives of a GitHub release. The `npm` workflow packs, tries and publishes them after each release. To run it by hand: `gh workflow run npm.yml -f tag=vX.Y.Z`.

## Quick start

```bash
kmerhosting account get
kmerhosting account api-usage
kmerhosting services list
kmerhosting domains list --json
kmerhosting domains search example.com example.cm   # public availability and price, no API key needed
kmerhosting lxc list
kmerhosting lxc metrics INSTANCE_ID
kmerhosting kvm action INSTANCE_ID restart
```

Mutations receive an idempotency key automatically. Reuse one when retrying the same operation:

```bash
kmerhosting kvm action INSTANCE_ID restart --idempotency-key deploy-2026-08-30
```

Destructive operations require an explicit `--yes` confirmation. DNS records and snapshot payloads are JSON objects:

```bash
kmerhosting domains dns create DOMAIN_ID '{"type":"A","name":"@","content":"203.0.113.10","ttl":300}'
kmerhosting kvm snapshots create INSTANCE_ID before-upgrade
kmerhosting lxc reinstall INSTANCE_ID ubuntu-24.04 --yes
```

Run `kmerhosting --help` for the complete command list. Use `--json` for scripts and CI. The exit status is `0` on success and `1` after an error, which is printed on stderr as `Error: ...` (with `Request ID: ...` when the API gave one).

LXC and KVM are separate resources. LXC supports inventory, metrics, power, snapshots, password changes, reinstallations, short-lived terminal tickets and subscription settings. KVM supports inventory, power, credentials, renewals, cancellation recovery and the full snapshot lifecycle. The former `vps` command returns an actionable migration error instead of guessing which product you intended.

### Environment

| Variable | Use |
| --- | --- |
| `KMERHOSTING_API_KEY` | Customer API key, required for every command except `--help`, `--version` and `domains search` |
| `KMERHOSTING_API_URL` | API base URL (default `https://api.kmerhosting.com`); `--base-url` takes precedence |
| `KMERHOSTING_DOMAIN_SEARCH_URL` | Base URL of the public domain search (default `https://api.kmerhosting.com`) |

The CLI has no configuration file. It honours the usual `HTTPS_PROXY` / `NO_PROXY` variables.

## Security

The CLI uses the same customer API key as the official SDK. Keep it out of source control, browser code, shell history and logs. Prefer an environment variable or a secret manager. Dangerous scopes are restricted to the IPv4 addresses selected when the key is created, and destructive CLI commands additionally require `--yes`.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo build --release   # target/release/kmerhosting
```

Layout:

| Path | Content |
| --- | --- |
| `src/main.rs` | entry point: arguments, environment, exit status |
| `src/cli.rs` | options (clap), help text, every command |
| `src/client.rs` | the API calls of `@kmerhosting/sdk` 0.3.0 the CLI uses, and its error format |
| `src/operations.rs` | `operations` and `call`: every operation of the API by name |
| `src/operations.json` | the operation table, written by `scripts/sync-operations.py` from the API's OpenAPI document |
| `src/search.rs` | `domains search` (public endpoint, no key) |
| `src/output.rs` | human-readable output (tables, `key: value` lines) |
| `src/js.rs` | the JavaScript behaviour the output depends on (`JSON.stringify`, `String()`, `Number()`, UTF-16 widths) |
| `tests/cli.rs` | the tests of the TypeScript CLI (`tests/cli.test.ts`) |
| `tests/typescript_golden.rs` | 152 command lines recorded from the TypeScript CLI, replayed against the binary (help and version updated for 0.8.0) |

Refresh the operation table when the API adds operations (the SDK and the MCP server use the same table):

```bash
python3 -I scripts/sync-operations.py https://api.kmerhosting.com/openapi.json src/operations.json
```

`tests/fixtures/typescript-golden.json` holds, for each command line, what the TypeScript CLI printed on stdout and stderr, its exit status and every request it sent to a local fake API. It was recorded once from KmerHosting/cli (the TypeScript script that recorded it was removed so the repository holds only Rust; its history is in git). `cargo test` replays it.

CI (`.github/workflows/ci.yml`, ubuntu-24.04) runs formatting, clippy, the tests, a release build with a smoke test of the binary, and `cargo audit`.

Releases (`.github/workflows/release.yml`): publishing a GitHub release `vX.Y.Z` whose tag matches the version in `Cargo.toml` builds `kmerhosting` for Linux (x86_64 and arm64, static musl), macOS (arm64 and x86_64) and Windows (x86_64), and attaches each archive with its `.sha256` and a `SHA256SUMS` file. It can be run by hand for an existing tag (workflow_dispatch), and a pull request that changes the workflow builds every target without publishing.
