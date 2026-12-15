<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/logo-inline-white.png">
  <img src=".github/assets/logo-inline-blue.png" alt="KmerHosting" height="56">
</picture>

# KmerHosting CLI

**Your KmerHosting account from the terminal, in one native binary.**

[![CI](https://github.com/KmerHosting/cli-rust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/KmerHosting/cli-rust/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg?logo=rust)](https://www.rust-lang.org)
[![Ubuntu 24.04](https://img.shields.io/badge/CI-Ubuntu%2024.04-e95420.svg?logo=ubuntu&logoColor=white)](.github/workflows/ci.yml)

[Development](docs/DEVELOPMENT.md) · [Porting notes](PORTING.md)

</div>

---

The `kmerhosting` command: account, services, domains and DNS, LXC and KVM servers, with
readable tables or `--json` for scripts. Same commands, output and exit codes as the TypeScript
CLI, with no runtime to install.

## Install

```sh
cargo install --locked --git https://github.com/KmerHosting/cli-rust
export KMERHOSTING_API_KEY='kh_live_...'
```

## Use

```sh
kmerhosting account get
kmerhosting services list
kmerhosting domains search example.com example.cm   # no key needed
kmerhosting lxc metrics INSTANCE_ID
kmerhosting kvm action INSTANCE_ID restart
kmerhosting lxc reinstall INSTANCE_ID ubuntu-24.04 --yes
```

- **Safe retries:** every change gets an idempotency key; pass `--idempotency-key` to reuse one.
- **No surprises:** destructive commands need `--yes`.
- **Scriptable:** `--json`, exit status `0` or `1`, errors on stderr with the request ID.

`KMERHOSTING_API_URL` or `--base-url` points it at another API. `kmerhosting --help` lists every
command.

## License

[Apache License 2.0](LICENSE). KmerHosting trademarks are not granted by the license.
