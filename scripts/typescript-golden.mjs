// Records what the TypeScript CLI prints, returns and sends for a list of command lines, so that the
// Rust tests (tests/typescript_golden.rs) can check the port against it.
//
// Usage, from a checkout of KmerHosting/cli with its dependencies installed (bun install):
//
//   node scripts/typescript-golden.mjs ../cli/dist/index.js > tests/fixtures/typescript-golden.json
//
// Run it with Node (the CLI's shebang runtime), so that JavaScript errors read as Node prints them.
// Each case runs the CLI's exported main() against a local HTTP server that answers with the case's
// canned responses and records every request. "{BASE}" stands for that server's address.

import http from "node:http";
import { pathToFileURL } from "node:url";
import { format } from "node:util";

const entry = process.argv[2];
if (!entry) {
  console.error("usage: node scripts/typescript-golden.mjs <path to the TypeScript CLI's dist/index.js>");
  process.exit(2);
}
const { main } = await import(pathToFileURL(entry).href);

const json = (status, body, headers = {}) => ({ status, headers: { "Content-Type": "application/json", ...headers }, body: JSON.stringify(body) });
const raw = (status, body, headers = {}) => ({ status, headers, body });
const ok = (data) => json(200, { data, request_id: "req_ok" });

const ROWS = [
  { id: "svc_1", name: "Site vitrine", status: "active", price: 12.5, tags: ["web", "cm"], meta: { plan: "starter" } },
  { id: "svc_2", name: "Boutique en ligne très très longue description qui dépasse", status: null, price: 6000000, extra: true },
  { id: "svc_😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀", name: "", "10": "index key", "2": 0.1 },
];

// [name, argv, options]. Options: env (merged over the defaults; null removes a variable), responses.
const CASES = [
  ["help", ["--help"], { env: { KMERHOSTING_API_KEY: null } }],
  ["no arguments prints help", [], { env: { KMERHOSTING_API_KEY: null } }],
  ["version", ["--version"]],
  ["version wins over help", ["--help", "--version"]],
  ["help after a command", ["lxc", "list", "--help"]],
  ["missing api key", ["account", "get"], { env: { KMERHOSTING_API_KEY: null } }],
  ["empty api key", ["account", "get"], { env: { KMERHOSTING_API_KEY: "" } }],
  ["missing api key before unknown command", ["nothing"], { env: { KMERHOSTING_API_KEY: null } }],
  ["single dash is a positional", ["-h"], { env: { KMERHOSTING_API_KEY: null } }],
  ["option value missing", ["account", "get", "--base-url"]],
  ["option value is another option", ["--base-url", "--json", "account", "get"]],
  ["option value empty", ["--idempotency-key", "", "account", "get"]],
  ["account get", ["account", "get"], { responses: [ok({ id: "acc_1", email: "client@example.cm", balance: 0, verified: true, roles: ["owner"], profile: { country: "CM" }, deleted_at: null, "1": "first" })] }],
  ["account get json", ["account", "get", "--json"], { responses: [ok({ id: "acc_1", amount: 1.0, big: 1e21, small: 1e-7, nested: { list: [], obj: {} } })] }],
  ["json flag first and unknown flags", ["--json", "--verbose", "account", "--color=always", "api-usage"], { responses: [ok([])] }],
  ["switch given a value", ["account", "get", "--json=false"], { responses: [ok({ a: 1 })] }],
  ["account api-usage table", ["account", "api-usage"], { responses: [ok(ROWS)] }],
  ["services list empty", ["services", "list"], { responses: [ok([])] }],
  ["services list scalars", ["services", "list"], { responses: [ok(["a", 2, null, true, [1, 2], { k: "v" }])] }],
  ["services list nine columns", ["services", "list"], { responses: [ok([{ a: 1, b: 2, c: 3, d: 4, e: 5, f: 6, g: 7, h: 8, i: 9 }, { averyveryverylongcolumnnamethatgoespast32: "x" }])] }],
  ["services view encodes the id", ["services", "view", "a b/c?é"], { responses: [ok({ id: "a b/c?é" })] }],
  ["services get alias", ["services", "get", "svc_1"], { responses: [ok("plain string data")] }],
  ["services view missing id", ["services", "view"]],
  ["domains list number data", ["domains", "list"], { responses: [ok(42)] }],
  ["domains view null data", ["domains", "view", "dom_1"], { responses: [ok(null)] }],
  ["domains view no data field", ["domains", "view", "dom_1"], { responses: [json(200, { request_id: "req_x" })] }],
  ["dns list", ["domains", "dns", "list", "dom_1"], { responses: [ok([{ id: "rec_1", type: "A", name: "@", content: "203.0.113.10", ttl: 300 }])] }],
  ["dns create", ["domains", "dns", "create", "dom_1", '{"type":"A","name":"@","ttl":300.0,"10":1,"2":2,"priority":1e2}', "--idempotency-key", "fixed-key"], { responses: [json(201, { data: { id: "rec_2" }, request_id: "req_c" })] }],
  ["dns create invalid json", ["domains", "dns", "create", "dom_1", "{nope"]],
  ["dns create array json", ["domains", "dns", "create", "dom_1", "[1,2]"]],
  ["dns create null json", ["domains", "dns", "create", "dom_1", "null"]],
  ["dns create missing json", ["domains", "dns", "create", "dom_1"]],
  ["dns update", ["domains", "dns", "update", "dom_1", "rec 1", '{"content":"203.0.113.11"}'], { responses: [ok({ id: "rec 1" })] }],
  ["dns update missing json", ["domains", "dns", "update", "dom_1", "rec_1"]],
  ["dns delete refused", ["domains", "dns", "delete", "dom_1", "rec_1"]],
  ["dns delete confirmed", ["domains", "dns", "delete", "dom_1", "rec_1", "--yes", "--idempotency-key=del-1"], { responses: [raw(204, "")] }],
  ["dns delete confirmed json", ["domains", "dns", "delete", "dom_1", "rec_1", "--yes", "--json"], { responses: [raw(204, "")] }],
  ["dns unknown command", ["domains", "dns", "move", "dom_1"]],
  ["dns missing domain id", ["domains", "dns", "move"]],
  ["domains auto-renew on", ["domains", "auto-renew", "dom_1", "on"], { responses: [ok({ auto_renew: true })] }],
  ["domains auto-renew bad state", ["domains", "auto-renew", "dom_1", "yes"]],
  ["domains auto-renew missing state", ["domains", "auto-renew", "dom_1"]],
  ["domains nameservers none", ["domains", "nameservers", "dom_1"]],
  ["domains nameservers", ["domains", "nameservers", "dom_1", "ns1.kmerhosting.com", "ns2.kmerhosting.com"], { responses: [ok({ nameServers: ["ns1.kmerhosting.com", "ns2.kmerhosting.com"] })] }],
  ["email services", ["email", "services"], { responses: [ok([{ id: "em_1", domain: "example.cm" }])] }],
  ["email provision", ["email", "provision", "em_1"], { responses: [ok({ provisioned: true })] }],
  ["email dns-sync", ["email", "dns-sync", "em_1"], { responses: [ok({ synced: 3 })] }],
  ["email provision missing id", ["email", "provision"]],
  ["hosting services", ["hosting", "services"], { responses: [ok([])] }],
  ["hosting stats", ["hosting", "stats", "h_1"], { responses: [ok({ disk_mb: 120.5, bandwidth_mb: 0 })] }],
  ["hosting panel-access default target", ["hosting", "panel-access", "h_1"], { responses: [ok({ url: "https://panel.example.test/sso" })] }],
  ["hosting panel-access filemanager", ["hosting", "panel-access", "h_1", "--target", "filemanager"], { responses: [ok({ url: "https://panel.example.test/fm" })] }],
  ["hosting panel-access empty target", ["hosting", "panel-access", "h_1", "--target="], { responses: [ok({ url: "x" })] }],
  ["hosting panel-access bad target", ["hosting", "panel-access", "--target", "ssh"]],
  ["lxc list", ["lxc", "list"], { responses: [ok([{ id: "lxc_1", hostname: "web", status: "running", cpu: 0.25 }])] }],
  ["lxc view", ["lxc", "view", "lxc_1"], { responses: [ok({ id: "lxc_1" })] }],
  ["lxc metrics", ["lxc", "metrics", "lxc_1"], { responses: [ok({ cpu: [0.1, 0.2], memory: [] })] }],
  ["lxc action stop refused", ["lxc", "action", "lxc_1", "stop"]],
  ["lxc action stop missing id", ["lxc", "action", "", "stop"]],
  ["lxc action freeze", ["lxc", "action", "lxc_1", "freeze"], { responses: [ok({ queued: true })] }],
  ["lxc action invalid", ["lxc", "action", "lxc_1", "reboot"]],
  ["lxc action missing action", ["lxc", "action", "lxc_1"]],
  ["lxc snapshots list", ["lxc", "snapshots", "list", "lxc_1"], { responses: [ok([])] }],
  ["lxc snapshots create", ["lxc", "snapshots", "create", "lxc_1", "before-upgrade"], { responses: [ok({ name: "before-upgrade" })] }],
  ["lxc snapshots delete refused", ["lxc", "snapshots", "delete", "lxc_1", "snap"]],
  ["lxc snapshots restore confirmed", ["lxc", "snapshots", "restore", "lxc_1", "snap", "--yes"], { responses: [ok({ restored: true })] }],
  ["lxc snapshots unknown", ["lxc", "snapshots", "rename", "lxc_1", "snap"]],
  ["lxc snapshots missing name", ["lxc", "snapshots", "create", "lxc_1"]],
  ["lxc password refused", ["lxc", "password", "lxc_1", "s3cret"]],
  ["lxc password confirmed", ["lxc", "password", "lxc_1", "s3cret", "--yes"], { responses: [ok({ changed: true })] }],
  ["lxc password missing password", ["lxc", "password", "lxc_1", "--yes"]],
  ["lxc reinstall refused", ["lxc", "reinstall", "lxc_1", "ubuntu-24.04"]],
  ["lxc reinstall confirmed", ["lxc", "reinstall", "lxc_1", "ubuntu-24.04", "--yes"], { responses: [ok({ queued: true })] }],
  ["lxc terminal-ticket confirmed", ["lxc", "terminal-ticket", "lxc_1", "--yes"], { responses: [ok({ ticket: "t_1", expires_in: 60 })] }],
  ["lxc terminal-ticket refused", ["lxc", "terminal-ticket", "lxc_1"]],
  ["lxc auto-renew off refused", ["lxc", "auto-renew", "lxc_1", "off"]],
  ["lxc auto-renew on", ["lxc", "auto-renew", "lxc_1", "on"], { responses: [ok({ auto_renew: true })] }],
  ["lxc auto-renew bad", ["lxc", "auto-renew", "lxc_1", "maybe"]],
  ["lxc billing-period 3", ["lxc", "billing-period", "lxc_1", "3"], { responses: [ok({ billing_months: 3 })] }],
  ["lxc billing-period spaces and hex", ["lxc", "billing-period", "lxc_1", "0xC"], { responses: [ok({ billing_months: 12 })] }],
  ["lxc billing-period 6.0", ["lxc", "billing-period", "lxc_1", " 6.0 "], { responses: [ok({ billing_months: 6 })] }],
  ["lxc billing-period invalid", ["lxc", "billing-period", "lxc_1", "5"]],
  ["lxc billing-period text", ["lxc", "billing-period", "lxc_1", "monthly"]],
  ["kvm list", ["kvm", "list"], { responses: [ok([{ id: "kvm_1", status: "running" }])] }],
  ["kvm get", ["kvm", "get", "kvm_1"], { responses: [ok({ id: "kvm_1" })] }],
  ["kvm action shutdown refused", ["kvm", "action", "kvm_1", "shutdown"]],
  ["kvm action missing id", ["kvm", "action"]],
  ["kvm action restart", ["kvm", "action", "kvm_1", "restart"], { responses: [ok({ queued: true })] }],
  ["kvm action invalid", ["kvm", "action", "kvm_1", "freeze"]],
  ["kvm auto-renew off", ["kvm", "auto-renew", "kvm_1", "off"], { responses: [ok({ auto_renew: false })] }],
  ["kvm renew", ["kvm", "renew", "kvm_1"], { responses: [ok({ renewed: true })] }],
  ["kvm renew 3 months", ["kvm", "renew", "kvm_1", "3"], { responses: [ok({ renewed: true })] }],
  ["kvm renew text months", ["kvm", "renew", "kvm_1", "abc"], { responses: [ok({ renewed: true })] }],
  ["kvm renew zero months", ["kvm", "renew", "kvm_1", "0"], { responses: [ok({ renewed: true })] }],
  ["kvm renew fractional months", ["kvm", "renew", "kvm_1", "1.5"], { responses: [ok({ renewed: true })] }],
  ["kvm renew infinite months", ["kvm", "renew", "kvm_1", "Infinity"], { responses: [ok({ renewed: true })] }],
  ["kvm cancel refused", ["kvm", "cancel", "kvm_1"]],
  ["kvm cancel confirmed", ["kvm", "cancel", "kvm_1", "--yes"], { responses: [ok({ cancel_at: "2027-01-01" })] }],
  ["kvm keep-service", ["kvm", "keep-service", "kvm_1"], { responses: [ok({ kept: true })] }],
  ["kvm password refused", ["kvm", "password", "kvm_1"]],
  ["kvm password confirmed", ["kvm", "password", "kvm_1", "n3w", "--yes"], { responses: [ok({ reset: true })] }],
  ["kvm renew missing id", ["kvm", "renew"]],
  ["kvm snapshots list", ["kvm", "snapshots", "list", "kvm_1"], { responses: [ok([{ id: "s1", name: "before-upgrade", created_at: "2026-08-30T10:00:00Z" }])] }],
  ["kvm snapshots create", ["kvm", "snapshots", "create", "kvm_1", "before-upgrade"], { responses: [ok({ id: "s2" })] }],
  ["kvm snapshots create with description", ["kvm", "snapshots", "create", "kvm_1", "nightly", "Avant la mise à jour"], { responses: [ok({ id: "s3" })] }],
  ["kvm snapshots update partial", ["kvm", "snapshots", "update", "kvm_1", "s1"], { responses: [ok({ id: "s1" })] }],
  ["kvm snapshots update", ["kvm", "snapshots", "update", "kvm_1", "s1", "renamed", "described"], { responses: [ok({ id: "s1" })] }],
  ["kvm snapshots delete refused", ["kvm", "snapshots", "delete", "kvm_1", "s1"]],
  ["kvm snapshots delete confirmed", ["kvm", "snapshots", "delete", "kvm_1", "s1", "--yes"], { responses: [ok({ deleted: true })] }],
  ["kvm snapshots rollback refused", ["kvm", "snapshots", "rollback", "kvm_1", "s1"]],
  ["kvm snapshots rollback confirmed", ["kvm", "snapshots", "rollback", "kvm_1", "s1", "--yes"], { responses: [ok({ rolled_back: true })] }],
  ["kvm snapshots unknown", ["kvm", "snapshots", "copy", "kvm_1"]],
  ["kvm snapshots missing id", ["kvm", "snapshots", "list"]],
  ["vps retired", ["vps", "list"]],
  ["unknown command", ["lxc", "explode"]],
  ["unknown resource", ["billing", "invoices"]],
  ["resource only", ["account"]],
  ["api error envelope", ["account", "get"], { responses: [json(403, { error: { code: "insufficient_scope", message: "This key cannot read the account.", request_id: "req_403" } })] }],
  ["api error request id header", ["services", "list"], { responses: [json(429, { error: { code: "rate_limited", message: "Too many requests." } }, { "X-Request-Id": "req_hdr" })] }],
  ["api error without envelope", ["services", "list"], { responses: [raw(502, "<html>Bad gateway</html>", { "Content-Type": "text/html" })] }],
  ["api error empty body", ["services", "list"], { responses: [raw(500, "")] }],
  ["api error falsy request id", ["services", "list"], { responses: [json(400, { error: { code: 400, message: 12, request_id: "" } }, { "X-Request-Id": "req_ignored" })] }],
  ["api error string error", ["services", "list"], { responses: [json(401, { error: "unauthorized" })] }],
  ["api success empty body", ["services", "list"], { responses: [raw(200, "")] }],
  ["api success empty body json", ["services", "list", "--json"], { responses: [raw(200, "")] }],
  ["api success text body", ["services", "list"], { responses: [raw(200, "hello", { "Content-Type": "text/plain" })] }],
  ["api success text body json", ["services", "list", "--json"], { responses: [raw(200, "hello", { "Content-Type": "text/plain" })] }],
  ["api success null body", ["services", "list"], { responses: [raw(200, "null")] }],
  ["api url env with trailing slashes", ["account", "get"], { env: { KMERHOSTING_API_URL: "{BASE}///" }, responses: [ok({ id: "acc_1" })] }],
  ["base-url option wins over env", ["account", "get", "--base-url", "{BASE}/"], { env: { KMERHOSTING_API_URL: "http://127.0.0.1:9" }, responses: [ok({ id: "acc_1" })] }],
  ["base-url last occurrence wins", ["account", "get", "--base-url=http://127.0.0.1:9", "--base-url={BASE}"], { responses: [ok({ id: "acc_1" })] }],
  ["empty base-url", ["account", "get", "--base-url="]],
  ["invalid base-url", ["account", "get", "--base-url", "not a url"]],
  ["unreachable api", ["account", "get"], { env: { KMERHOSTING_API_URL: "http://127.0.0.1:9" } }],
  ["empty idempotency key sends none", ["email", "provision", "em_1", "--idempotency-key="], { responses: [ok({ provisioned: true })] }],
  ["domains search", ["domains", "search", "example.com", "example.cm"], { env: { KMERHOSTING_API_KEY: null, KMERHOSTING_DOMAIN_SEARCH_URL: "{BASE}/" }, responses: [json(200, { results: [{ domainName: "example.com", registrar: { status: "available" }, price: { registration_price_usd: 12.5, renewal_price_usd: 14 } }, { domainName: "example.cm", registrar: { available: false, customerPriceUsd: 20 } }] })] }],
  ["domains search json", ["domains", "search", "example.com", "--json"], { env: { KMERHOSTING_API_KEY: null }, responses: [json(200, { results: [{ domainName: "example.com" }], cached: false })] }],
  ["domains search trims and encodes", ["domains", "search", " exämple.cm ", "", "a b.com", "x&y=z.cm"], { responses: [json(200, { results: [] })] }],
  ["domains search unreachable", ["domains", "search", "example.com"], { env: { KMERHOSTING_DOMAIN_SEARCH_URL: "http://127.0.0.1:9" } }],
  ["domains search no names", ["domains", "search"]],
  ["domains search blank names", ["domains", "search", " ", "\t"]],
  ["domains search too many names", ["domains", "search", ...Array.from({ length: 21 }, (_, i) => `d${i}.cm`)]],
  ["domains search rate limited", ["domains", "search", "example.com"], { responses: [json(429, { error: "search_rate_limited", message: "Too many searches." }, { "Retry-After": "12" })] }],
  ["domains search 429 without body", ["domains", "search", "example.com"], { responses: [raw(429, "")] }],
  ["domains search server error text", ["domains", "search", "example.com"], { responses: [raw(503, "upstream down", { "Retry-After": "" })] }],
  ["domains search empty body", ["domains", "search", "example.com"], { responses: [raw(200, "")] }],
  ["domains search empty body json", ["domains", "search", "example.com", "--json"], { responses: [raw(200, "")] }],
  ["domains search null body", ["domains", "search", "example.com"], { responses: [raw(200, "null")] }],
  ["domains search null error body", ["domains", "search", "example.com"], { responses: [raw(500, "null")] }],
  ["domains search results not a list", ["domains", "search", "example.com"], { responses: [json(200, { results: { a: 1 } })] }],
  ["domains search null entry", ["domains", "search", "example.com"], { responses: [json(200, { results: [null] })] }],
  ["domains search odd entries", ["domains", "search", "example.com"], { responses: [json(200, { results: [5, { domainName: "x.cm", registrar: "r", price: { registration_price_usd: null } }, { domainName: "y.cm", registrar: { available: 1, status: null, customerPriceUsd: 9.99 }, price: { renewal_price_usd: "11" } }] })] }],
];

const DEFAULT_ENV = { KMERHOSTING_API_KEY: "kh_live_test", KMERHOSTING_API_URL: "{BASE}", KMERHOSTING_DOMAIN_SEARCH_URL: "{BASE}" };
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

let queue = [];
let requests = [];
const server = http.createServer((req, res) => {
  let body = "";
  req.setEncoding("utf8");
  req.on("data", (chunk) => (body += chunk));
  req.on("end", () => {
    const key = req.headers["idempotency-key"];
    requests.push({
      method: req.method,
      url: req.url,
      accept: req.headers.accept ?? null,
      authorization: req.headers.authorization ?? null,
      content_type: req.headers["content-type"] ?? null,
      idempotency_key: key === undefined ? null : UUID.test(key) ? "<uuid>" : key,
      body: body === "" ? null : body,
    });
    const response = queue.shift() ?? json(200, { data: { unexpected: true }, request_id: "req_unexpected" });
    res.writeHead(response.status, response.headers);
    res.end(response.body);
  });
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const base = `http://127.0.0.1:${server.address().port}`;
const fill = (value) => value.replaceAll("{BASE}", base);
const unfill = (value) => value.replaceAll(base, "{BASE}");

const cases = [];
for (const [name, argv, options = {}] of CASES) {
  const env = { ...DEFAULT_ENV, ...(options.env ?? {}) };
  for (const [variable, value] of Object.entries(env)) {
    if (value === null) delete process.env[variable];
    else process.env[variable] = fill(value);
  }
  queue = [...(options.responses ?? [])];
  requests = [];
  let stdout = "";
  let stderr = "";
  const log = console.log;
  const error = console.error;
  console.log = (...values) => (stdout += format(...values) + "\n");
  console.error = (...values) => (stderr += format(...values) + "\n");
  let exit;
  try {
    exit = await main(argv.map(fill));
  } finally {
    console.log = log;
    console.error = error;
  }
  cases.push({
    name,
    argv,
    env,
    responses: options.responses ?? [],
    expected: { exit, stdout: unfill(stdout), stderr: unfill(stderr), requests: requests.map((r) => ({ ...r, url: unfill(r.url) })) },
  });
}
server.close();

process.stdout.write(JSON.stringify({ generated_by: "scripts/typescript-golden.mjs", source: "KmerHosting/cli 0.4.0 (dist/index.js) with @kmerhosting/sdk 0.3.0", node: process.version, cases }, null, 2) + "\n");
