# KmerHosting CLI

Official command-line interface for the KmerHosting API, in Rust.

This is the Rust port of [KmerHosting/cli](https://github.com/KmerHosting/cli) 0.4.0: the same `kmerhosting` command, with the same commands, options, environment variables, output and exit codes, as a single native binary with no runtime to install. See [PORTING.md](PORTING.md) for the parity table.

## Install

```bash
# Build and install from the official GitHub repository (needs a Rust toolchain, 1.88 or newer):
cargo install --locked --git https://github.com/KmerHosting/cli-rust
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
| `src/search.rs` | `domains search` (public endpoint, no key) |
| `src/output.rs` | human-readable output (tables, `key: value` lines) |
| `src/js.rs` | the JavaScript behaviour the output depends on (`JSON.stringify`, `String()`, `Number()`, UTF-16 widths) |
| `tests/cli.rs` | the tests of the TypeScript CLI (`tests/cli.test.ts`) |
| `tests/typescript_golden.rs` | 152 command lines recorded from the TypeScript CLI, replayed against the binary |

`tests/fixtures/typescript-golden.json` holds, for each command line, what the TypeScript CLI printed on stdout and stderr, its exit status and every request it sent to a local fake API. After a change in KmerHosting/cli, regenerate it from a checkout of that repository (with `bun install` run there) and run the tests:

```bash
node scripts/typescript-golden.mjs ../cli/dist/index.js > tests/fixtures/typescript-golden.json
cargo test
```

CI (`.github/workflows/ci.yml`, ubuntu-24.04) runs formatting, clippy, the tests, a release build with a smoke test of the binary, and `cargo audit`.

## License

KmerHosting CLI is free software under the [Apache License 2.0](LICENSE). KmerHosting trademarks are not granted by the license.
