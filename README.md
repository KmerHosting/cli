<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/logo-inline-white.png">
  <img src=".github/assets/logo-inline-blue.png" alt="KmerHosting" height="56">
</picture>

# KmerHosting CLI

**Your KmerHosting account from the terminal, in one native binary.**

[![CI](https://github.com/KmerHosting/cli/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/KmerHosting/cli/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange.svg?logo=rust)](https://www.rust-lang.org)
[![Ubuntu 24.04](https://img.shields.io/badge/CI-Ubuntu%2024.04-e95420.svg?logo=ubuntu&logoColor=white)](.github/workflows/ci.yml)

[API reference](https://api.kmerhosting.com/docs) · [Development](docs/DEVELOPMENT.md) · [Porting notes](PORTING.md)

</div>

---

Manage your KmerHosting services from the terminal: domains, DNS, email, hosting, VPS, billing and
support. Some actions stay in the Dashboard on purpose. Readable tables, or `--json` for scripts.

## Install

With npm, on Linux, macOS and Windows (Node.js 18 or newer):

```sh
npm install -g @kmerhosting/cli
```

Without Node.js, download the archive for your system from the [latest release](https://github.com/KmerHosting/cli/releases/latest)
(Linux x86_64 and arm64, macOS Apple silicon and Intel, Windows x86_64), check it against its
`.sha256`, and put `kmerhosting` on your `PATH`. Or build it with Cargo:

```sh
cargo install --locked --git https://github.com/KmerHosting/cli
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

# Every operation of the API, by name
kmerhosting operations billing
kmerhosting call support.tickets.create recipient=support@kmerhosting.com subject="DNS question" message="Hello"
kmerhosting call billing.recharges.create amountUsd=10 gateway=notchpay   # returns the payment link
kmerhosting call lxc.upgrade.purchase serviceId=INSTANCE_ID targetPlan=t2g --yes
kmerhosting call billing.documents.pdf documentId=INV-1 --output invoice.pdf
kmerhosting call billing.orders.list                # pending orders and their payment link
kmerhosting call billing.recharges.list             # recharges, failed ones included
```

`call` fills path parameters and body fields from `name=value` (typed from the API's own
description), or takes a whole body with `--data '{...}'`.
`kmerhosting operations` prints the names; the full list of operations, with their fields and
scopes, is in the [API reference](https://api.kmerhosting.com/docs).

- **Safe retries:** every change gets an idempotency key; pass `--idempotency-key` to reuse one.
- **No surprises:** destructive commands and anything paid from account credit need `--yes`.
- **Scriptable:** `--json`, exit status `0` or `1`, errors on stderr with the request ID.

### What stays in the Dashboard, and the limits

The API, and so the CLI, leaves some actions to the Dashboard: account security, free plans, refund
requests, payouts, referrals and partner agreements. A free plan is refused with HTTP 403
`free_plan_dashboard_only`, and free hosting or a Free VPS can be read but not changed here.
Some operations are also capped per account (new services, recharges, support tickets, DNS changes
and a few others); past the cap the API answers HTTP 429 `operation_quota_exceeded`. The CLI prints
the API's message and, when the API says how long to wait, `Retry in Ns.`

`KMERHOSTING_API_URL` or `--base-url` points it at another API. `kmerhosting --help` lists every
command.

## License

[Apache License 2.0](LICENSE). KmerHosting trademarks are not granted by the license.
