# KmerHosting CLI

Manage your KmerHosting services from the terminal: domains, DNS, email, hosting, VPS, billing and support.

```sh
npm install -g @kmerhosting/cli
kmerhosting --version
```

Or run it once, without installing it:

```sh
npx @kmerhosting/cli domains search example.com
```

Create an API key in the [Dashboard](https://dash.kmerhosting.com), then:

```sh
export KMERHOSTING_API_KEY='kh_live_...'
kmerhosting account get
```

On Windows PowerShell, use `$env:KMERHOSTING_API_KEY = "kh_live_..."`.

Update with `npm install -g @kmerhosting/cli@latest`.

The package holds the native program of the [GitHub release](https://github.com/KmerHosting/cli/releases), for Linux and macOS (x86_64 and arm64) and Windows (x86_64). It needs Node.js 18 or newer to start. To install it without Node.js, see the [documentation](https://kmerhosting.com/docs/developer/cli).
