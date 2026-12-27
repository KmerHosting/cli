# Porting notes: KmerHosting/cli (TypeScript) to Rust

Source: KmerHosting/cli at `86e3a2b` (`@kmerhosting/cli` 0.4.0, `src/index.ts`) and the part of its dependency `@kmerhosting/sdk` 0.3.0 it uses (`dist/client.js`, read from the npm tarball whose integrity matches the CLI's `bun.lock`). Target: this crate, binary `kmerhosting` (the `bin` name in the source's `package.json`).

The CLI has no server side, no Supabase use and no deploy files.

## How parity is checked

A one-off script (removed since, see git history) ran the TypeScript CLI's `main()` under Node (the shebang runtime) for 152 command lines against a local fake API with canned answers, and records stdout, stderr, the exit status and every request (method, path and query, `Accept`, `Authorization`, `Content-Type`, `Idempotency-Key`, body). `tests/typescript_golden.rs` replays every case against the Rust binary and requires identical bytes and requests. The cases cover every command, every usage error, the `--yes` refusals, options in any position, unknown options, API errors with and without an error envelope, empty, text and `null` bodies, network failures, invalid base URLs, table layout (column cap, 32-character cells, Unicode, array-index keys) and number formatting.

## Parity table

| Source | Rust | Status |
| --- | --- | --- |
| `bin: kmerhosting` | `[[bin]] name = "kmerhosting"` | ported |
| `help()` text, `VERSION` 0.4.0 | `cli::HELP`, `cli::VERSION` | ported byte for byte (including the two misaligned lines of the source) |
| `parseArgs` (options anywhere, `--name=value`, value options, last one wins, unknown options ignored, `Option --x requires a value.`) | `cli::normalize` + clap `Options` | ported, see "clap" below |
| `--json`, `--yes`, `--base-url`, `--idempotency-key`, `--target`, `--version`, `--help` | same | ported |
| `KMERHOSTING_API_KEY`, `KMERHOSTING_API_URL`, `KMERHOSTING_DOMAIN_SEARCH_URL` | same | ported, same precedence (`--base-url` over `KMERHOSTING_API_URL` over the default) |
| configuration file | none | the source has none either |
| account, services, domains (incl. dns, auto-renew, nameservers), email, hosting, lxc, kvm commands, `services`/`domains`/`lxc`/`kvm` `get` aliases | `cli::run` | ported, same argument checks in the same order and the same messages |
| destructive confirmations (`--yes`) | `confirm_destructive` | ported, same actions and texts; nothing is sent before the check |
| retired `vps` resource | same message | ported |
| `domains search` (public, no key, 1 to 20 names, `Retry-After`) | `search.rs` | ported |
| SDK requests: paths, `encodeURIComponent`, headers, JSON bodies, `Idempotency-Key` (UUID v4 or the given key, none when empty) | `client.rs` | ported |
| SDK errors (`KmerHostingError`: message, code, status, request id from the envelope or `X-Request-Id`) | `CliError::Api` | ported, same `Error: ... (code, HTTP n)` and `Request ID: ...` lines |
| `printHuman` / `formatValue` / `JSON.stringify(result, null, 2)` | `output.rs`, `js::stringify_pretty` | ported, including JavaScript number formatting, key order and UTF-16 widths |
| exit codes 0 / 1 | same | ported |
| `tests/cli.test.ts` (5 tests) | `tests/cli.rs` (5 tests, same names and assertions, run against the binary) | ported |
| none | `tests/typescript_golden.rs`, unit tests | added |
| none | `Retry in Ns.` line after an API error that sends `Retry-After` (rate limits, per-account caps) | added |
| CI (`bun test`, `tsc`, `dist/index.js` up to date) | `.github/workflows/ci.yml` | replaced by fmt, clippy, tests, release build, binary smoke and `cargo audit` on ubuntu-24.04 |
| install with `bun add --global github:KmerHosting/cli` | `cargo install --locked --git https://github.com/KmerHosting/cli` | changed (no prebuilt binaries are published; see decisions below) |
| `dist/` committed build | none | not applicable |

## clap

The brief asked for clap, and the options are declared with clap's derive API (`cli::Options`). The TypeScript CLI's argument rules, however, are not clap's: any `--name` anywhere is an option and is ignored when unknown, a single `-x` is a positional, a value option refuses a next argument that is empty or starts with `--`, and errors read `Error: Option --base-url requires a value.` with status 1. Plain clap parsing would reject unknown options, treat `-x` as a short flag and print its own errors with status 2, which would break existing scripts. So `cli::normalize` first splits the arguments exactly as the TypeScript `parseArgs` does, then hands clap a canonical list (`--name` or `--name=value`, `--`, positionals). The usage text stays the TypeScript one (clap's generated help is disabled), because scripts and users read it.

## Differences on purpose

- A `User-Agent: kmerhosting-cli/0.4.0` header is sent (Node's fetch sends `node`).
- `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY` are honoured (Node's fetch ignores them unless `NODE_USE_ENV_PROXY` is set).
- Timeouts mirror Node's fetch defaults (300 s to connect and between reads) instead of none.
- The SDK checks "Install the latest KmerHosting SDK before using KVM ..." can never trigger with SDK 0.3.0 and are not ported.

## Edge cases that differ from the TypeScript CLI

- JavaScript errors in odd situations (an empty or `null` success body read in human mode, a `null` domain search answer) are reproduced with Node's wording, for example `Error: Cannot read properties of undefined (reading 'data')`. Under Bun the TypeScript CLI words them differently (`undefined is not an object ...`).
- Network failures print `Error: fetch failed`, as Node's fetch does, whatever the cause; the cause itself is not shown (Node does not show it either).
- A JSON body or `--json` argument with a lone UTF-16 surrogate escape (`"\ud800"`) or nested more than 128 levels deep is not JSON for the Rust parser: a DNS record argument is then refused as not a JSON object, and an API body is treated as text.
- Arguments that are not valid UTF-8 are read lossily (as Node does).

## Notes for the owner

- The README of the TypeScript CLI installs from GitHub with Bun. The Rust README installs with `cargo install --git`. Publishing prebuilt binaries (GitHub Releases) or the crate on crates.io would make installation easier; neither was set up, since neither exists for the source.
- If the GitHub repository is private, `cargo install --git` needs the user's GitHub credentials (as `bun add --global github:...` did).
- `domains search` calls `https://api.kmerhosting.com/api/domain-search` by default, as the TypeScript CLI does. The KmerHosting/api gateway documents that path in its OpenAPI file but its handler does not serve it, so check which service answers it in production (the CLI's behaviour is unchanged either way).
