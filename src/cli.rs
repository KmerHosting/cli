//! Arguments, commands and output of `kmerhosting`, as in the TypeScript CLI's `src/index.ts`.

use std::io::Write;

use clap::Parser;
use reqwest::Method;
use serde_json::{Map, Value, json};

use crate::client::{CliError, Client, Payload, Result, encode, http_client};
use crate::{js, operations, output, search};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const DESTRUCTIVE_ACTIONS: [&str; 3] = ["stop", "shutdown", "delete"];

/// The usage text, printed by `--help` and when no command is given.
pub const HELP: &str = concat!(
    "KmerHosting CLI ",
    env!("CARGO_PKG_VERSION"),
    "

Usage:
  kmerhosting <resource> <command> [arguments] [options]

Every operation of the API (account, support, billing, domains, email, hosting, LXC, partner,
reseller and affiliate program):
  operations [tag]                         List operations: name, method, path and scope
  call <operation> [name=value ...]        Run an operation; values fill path parameters and fields
                                           (--data <json> for a whole body, --output <file> for PDFs)

Resources:
  account get                              Show the authenticated account
  account api-usage                        List API request activity and client IPv4s
  services list|view <id>                  List or inspect services
  domains list|view <id>                   List or inspect domains
  domains search <name...>                 Check availability and price (public, no API key)
  domains dns list <domain-id>             List DNS records
  domains dns create <domain-id>           Create a DNS record
  domains dns update <domain-id> <record> <json>
                                           Update a DNS record
  domains dns delete <domain-id> <record>  Delete a DNS record
  domains auto-renew <id> on|off           Change domain auto-renew
  domains nameservers <id> <ns...>         Replace domain nameservers
  email services                           List email hosting services
  email provision <service-id>            Provision an email service
  email dns-sync <service-id>              Synchronize email DNS
  hosting services                         List shared-hosting services
  hosting stats <service-id>               Show hosting statistics
  hosting panel-access <service-id>        Create a temporary panel link
  lxc list|view <id>                       List or inspect LXC instances
  lxc metrics <id>                         Show LXC metrics for the last 24 hours
  lxc action <id> start|stop|restart|freeze
  lxc snapshots list|create|delete|restore <id> [name]
  lxc password <id> <password>             Change the LXC root password
  lxc reinstall <id> <distribution>        Erase and reinstall an LXC instance
  lxc terminal-ticket <id>                 Create a 60-second terminal ticket
  lxc auto-renew <id> on|off               Change LXC auto-renew
  lxc billing-period <id> 1|3|6|12         Change the LXC billing period
  kvm list|view <id>                       List or inspect KVM instances
  kvm action <id> start|stop|shutdown|restart
  kvm auto-renew <id> on|off               Change KVM auto-renew
  kvm renew <id> [months]                  Renew a KVM instance
  kvm cancel|keep-service <id>             Schedule or revoke KVM cancellation
  kvm password <id> <password>              Reset KVM root password
  kvm snapshots list <id>                  List KVM snapshots
  kvm snapshots create <id> <name>         Create a KVM snapshot
  kvm snapshots update <id> <snapshot>     Update a KVM snapshot
  kvm snapshots delete <id> <snapshot>     Delete a KVM snapshot
  kvm snapshots rollback <id> <snapshot>   Roll back a KVM snapshot

Options:
  --json                                   Print machine-readable JSON
  --base-url <url>                         Override the API URL
  --idempotency-key <key>                 Reuse a mutation idempotency key
  --target panel|filemanager               Hosting panel-access target
  --data <json>                            JSON body of a call
  --output <file>                          Where a call writes a file answer
  --yes                                    Confirm destructive operations
  --version                                Print the CLI version
  --help                                   Print this help

Authentication:
  Set KMERHOSTING_API_KEY in the environment.
"
);

/// The options of every command. Positionals and options may come in any order.
///
/// clap reads the options from the argument list [`normalize`] builds, which applies the TypeScript
/// CLI's rules first: every `--name` or `--name=value` is an option and everything else a positional,
/// `--base-url`, `--idempotency-key` and `--target` take the next argument unless it is empty or starts
/// with `--`, the last occurrence of an option wins, and options the CLI does not know are ignored.
#[derive(Debug, Default, Parser)]
#[command(
    name = "kmerhosting",
    disable_help_flag = true,
    disable_version_flag = true,
    args_override_self = true
)]
pub struct Options {
    /// Print machine-readable JSON.
    #[arg(long)]
    pub json: bool,
    /// Override the API URL.
    #[arg(long, value_name = "url")]
    pub base_url: Option<String>,
    /// Reuse a mutation idempotency key.
    #[arg(long, value_name = "key")]
    pub idempotency_key: Option<String>,
    /// Hosting panel-access target (panel or filemanager).
    #[arg(long)]
    pub target: Option<String>,
    /// JSON body of `call`.
    #[arg(long, value_name = "json")]
    pub data: Option<String>,
    /// Where `call` writes a file answer.
    #[arg(long, value_name = "file")]
    pub output: Option<String>,
    /// Confirm destructive operations.
    #[arg(long)]
    pub yes: bool,
    /// Print the CLI version.
    #[arg(long)]
    pub version: bool,
    /// Print the help.
    #[arg(long)]
    pub help: bool,
    /// `<resource> <command> [arguments]`.
    #[arg(last = true, allow_hyphen_values = true)]
    pub positionals: Vec<String>,
}

const VALUE_OPTIONS: [&str; 5] = ["base-url", "idempotency-key", "target", "data", "output"];
const SWITCHES: [&str; 4] = ["json", "yes", "version", "help"];

/// Splits the raw arguments the way the TypeScript `parseArgs` does and rewrites them for clap:
/// known options as `--name` or `--name=value`, then `--` and the positionals.
pub fn normalize(argv: &[String]) -> Result<Vec<String>> {
    let mut positionals = Vec::new();
    let mut options: Vec<(String, Option<String>)> = Vec::new();
    let mut set = |name: &str, value: Option<String>| {
        options.retain(|(existing, _)| existing != name);
        options.push((name.to_string(), value));
    };
    let mut index = 0;
    while index < argv.len() {
        let argument = &argv[index];
        index += 1;
        let Some(raw) = argument.strip_prefix("--") else {
            positionals.push(argument.clone());
            continue;
        };
        if let Some((name, value)) = raw.split_once('=') {
            set(name, Some(value.to_string()));
        } else if VALUE_OPTIONS.contains(&raw) {
            match argv.get(index) {
                Some(value) if !value.is_empty() && !value.starts_with("--") => {
                    set(raw, Some(value.clone()));
                    index += 1;
                }
                _ => return Err(CliError::Message(format!("Option --{raw} requires a value."))),
            }
        } else {
            set(raw, None);
        }
    }
    let mut normalized = vec!["kmerhosting".to_string()];
    for (name, value) in options {
        if SWITCHES.contains(&name.as_str()) {
            normalized.push(format!("--{name}"));
        } else if let (true, Some(value)) = (VALUE_OPTIONS.contains(&name.as_str()), value) {
            normalized.push(format!("--{name}={value}"));
        }
    }
    normalized.push("--".into());
    normalized.extend(positionals);
    Ok(normalized)
}

/// Parses the raw arguments (without the program name).
pub fn parse(argv: &[String]) -> Result<Options> {
    Options::try_parse_from(normalize(argv)?).map_err(|error| CliError::Message(error.to_string().trim().to_string()))
}

/// The environment variables the CLI reads.
#[derive(Debug, Default, Clone)]
pub struct Env {
    /// `KMERHOSTING_API_KEY`
    pub api_key: Option<String>,
    /// `KMERHOSTING_API_URL`
    pub api_url: Option<String>,
    /// `KMERHOSTING_DOMAIN_SEARCH_URL`
    pub domain_search_url: Option<String>,
}

impl Env {
    pub fn from_process() -> Self {
        let var = |name: &str| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned());
        Env {
            api_key: var("KMERHOSTING_API_KEY"),
            api_url: var("KMERHOSTING_API_URL"),
            domain_search_url: var("KMERHOSTING_DOMAIN_SEARCH_URL"),
        }
    }
}

/// Runs the CLI and returns its exit status: 0 on success, 1 after printing `Error: ...` on stderr.
pub async fn main(argv: &[String], env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match run_main(argv, env, out).await {
        Ok(()) => 0,
        Err(CliError::Api {
            message,
            code,
            status,
            request_id,
            retry_after,
        }) => {
            let _ = writeln!(err, "Error: {message} ({code}, HTTP {status})");
            if let Some(wait) = retry_after {
                let _ = match wait.trim().parse::<u64>() {
                    Ok(seconds) => writeln!(err, "Retry in {seconds}s."),
                    Err(_) => writeln!(err, "Retry after {wait}."),
                };
            }
            if let Some(id) = request_id {
                let _ = writeln!(err, "Request ID: {id}");
            }
            1
        }
        Err(CliError::Message(message)) => {
            let _ = writeln!(err, "Error: {message}");
            1
        }
    }
}

async fn run_main(argv: &[String], env: &Env, out: &mut dyn Write) -> Result<()> {
    let options = parse(argv)?;
    if options.version {
        print(out, VERSION);
        return Ok(());
    }
    if options.help || options.positionals.is_empty() {
        print(out, HELP);
        return Ok(());
    }
    run(&options, env, out).await
}

/// `console.log(text)`. A closed stdout is not an error, as in Node.
fn print(out: &mut dyn Write, text: &str) {
    let _ = writeln!(out, "{text}");
}

fn print_payload(out: &mut dyn Write, payload: &Payload, json: bool) -> Result<()> {
    if json {
        // `JSON.stringify(undefined)` is `undefined`, which console.log prints as such.
        print(
            out,
            &payload.as_ref().map(js::stringify_pretty).unwrap_or_else(|| "undefined".into()),
        );
    } else {
        let data = js::read(payload.as_ref(), "data")?;
        for line in output::human_lines(data) {
            print(out, &line);
        }
    }
    Ok(())
}

/// `required(value, label)`: a missing or empty argument stops the command.
fn required<'a>(value: Option<&'a String>, label: &str) -> Result<&'a str> {
    match value {
        Some(v) if !v.is_empty() => Ok(v),
        _ => Err(CliError::Message(format!("Missing {label}."))),
    }
}

fn confirm_destructive(action: &str, id: &str, yes: bool) -> Result<()> {
    if yes {
        return Ok(());
    }
    Err(CliError::Message(format!(
        "Refusing destructive action \"{action}\" for {id}. Re-run with --yes."
    )))
}

fn parse_json(value: &str, label: &str) -> Result<Value> {
    match serde_json::from_str::<Value>(value) {
        Ok(object @ Value::Object(_)) => Ok(object),
        _ => Err(CliError::Message(format!("{label} must be a JSON object."))),
    }
}

/// The state argument of the auto-renew commands.
fn on_off(value: Option<&String>, resource: &str) -> Result<bool> {
    match required(value, "on or off")? {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(CliError::Message(format!("{resource} auto-renew must be on or off."))),
    }
}

/// An object body from `(key, value)` pairs, leaving out the missing ones (`undefined` in JavaScript).
fn body(fields: &[(&str, Option<Value>)]) -> Value {
    let map: Map<String, Value> = fields.iter().filter_map(|(k, v)| v.clone().map(|v| (k.to_string(), v))).collect();
    Value::Object(map)
}

async fn run(options: &Options, env: &Env, out: &mut dyn Write) -> Result<()> {
    let positionals = &options.positionals;
    let resource = positionals.first().map(String::as_str);
    let command = positionals.get(1).map(String::as_str);
    let rest = &positionals[positionals.len().min(2)..];
    let arg = |i: usize| rest.get(i);

    if resource == Some("operations") {
        if options.json {
            let tag = command.map(str::to_lowercase);
            let listed: Vec<&Value> = operations::all()
                .iter()
                .filter(|op| tag.as_deref().is_none_or(|t| op["tag"].as_str().unwrap_or("").to_lowercase() == t))
                .collect();
            print(out, &js::stringify_pretty(&json!(listed)));
        } else {
            for line in operations::list(command) {
                print(out, &line);
            }
        }
        return Ok(());
    }

    let http = http_client()?;
    if resource == Some("domains") && command == Some("search") {
        let found = search::search(&http, rest, env.domain_search_url.as_deref()).await?;
        if options.json {
            print(out, &js::stringify_pretty(&found));
        } else {
            let results = js::nullish(js::read(Some(&found), "results")?)
                .cloned()
                .unwrap_or(Value::Array(Vec::new()));
            for line in output::human_lines(Some(&search::rows(&results)?)) {
                print(out, &line);
            }
        }
        return Ok(());
    }

    let client = Client::new(env.api_key.clone(), options.base_url.clone().or_else(|| env.api_url.clone()), http)?;
    let yes = options.yes;
    let key = options.idempotency_key.as_deref();
    let mutate = |method: Method, path: String, body: Option<Value>| {
        let client = &client;
        async move { client.mutate(method, &path, body, key).await }
    };

    if resource == Some("call") {
        let name = required(positionals.get(1), "operation name")?;
        let op = operations::find(name)
            .ok_or_else(|| CliError::Message(format!("Unknown operation {name}. List them with `kmerhosting operations`.")))?;
        let call = operations::prepare(op, &positionals[2..], options.data.as_deref())?;
        if let Some(reason) = operations::needs_confirmation(op)
            && !yes
        {
            return Err(CliError::Message(format!("Refusing {name}: {reason}. Re-run with --yes.")));
        }
        if call.file {
            let target = required(options.output.as_ref(), "--output <file> for the file")?;
            let bytes = client.download(&call.path).await?;
            std::fs::write(target, &bytes).map_err(|e| CliError::Message(format!("Cannot write {target}: {e}")))?;
            print(out, &format!("Saved {} bytes to {target}", bytes.len()));
            return Ok(());
        }
        let result = if call.write {
            mutate(call.method, call.path, call.body).await?
        } else if call.method == Method::GET {
            client.get(&call.path).await?
        } else {
            client.read_with(call.method, &call.path, call.body).await?
        };
        return print_payload(out, &result, options.json);
    }

    let result = match (resource.unwrap_or(""), command.unwrap_or("")) {
        ("account", "get") => client.get("/v1/account").await?,
        ("account", "api-usage") => client.get("/v1/account/api-usage").await?,
        ("services", "list") => client.get("/v1/services").await?,
        ("services", "view" | "get") => {
            client
                .get(&format!("/v1/services/{}", encode(required(arg(0), "service id")?)))
                .await?
        }
        ("domains", "list") => client.get("/v1/domains").await?,
        ("domains", "view" | "get") => {
            client
                .get(&format!("/v1/domains/{}", encode(required(arg(0), "domain id")?)))
                .await?
        }
        ("domains", "dns") => {
            let id = encode(required(arg(1), "domain id")?);
            match arg(0).map(String::as_str) {
                Some("list") => client.get(&format!("/v1/domains/{id}/dns")).await?,
                Some("create") => {
                    let record = parse_json(required(arg(2), "DNS record JSON")?, "DNS record")?;
                    mutate(Method::POST, format!("/v1/domains/{id}/dns"), Some(record)).await?
                }
                Some("update") => {
                    let record_id = encode(required(arg(2), "DNS record id")?);
                    let record = parse_json(required(arg(3), "DNS record JSON")?, "DNS record")?;
                    mutate(Method::PUT, format!("/v1/domains/{id}/dns/{record_id}"), Some(record)).await?
                }
                Some("delete") => {
                    let record_id = required(arg(2), "DNS record id")?;
                    confirm_destructive("delete DNS record", record_id, yes)?;
                    mutate(Method::DELETE, format!("/v1/domains/{id}/dns/{}", encode(record_id)), None).await?
                }
                _ => return Err("Unknown domains dns command.".into()),
            }
        }
        ("domains", "auto-renew") => {
            let id = encode(required(arg(0), "domain id")?);
            let enabled = on_off(arg(1), "Domain")?;
            mutate(
                Method::PUT,
                format!("/v1/domains/{id}/auto-renew"),
                Some(json!({ "enabled": enabled })),
            )
            .await?
        }
        ("domains", "nameservers") => {
            let id = encode(required(arg(0), "domain id")?);
            let servers = &rest[rest.len().min(1)..];
            if servers.is_empty() {
                return Err("Provide at least one nameserver.".into());
            }
            mutate(
                Method::PUT,
                format!("/v1/domains/{id}/nameservers"),
                Some(json!({ "nameServers": servers })),
            )
            .await?
        }
        ("email", "services") => client.get("/v1/email/services").await?,
        ("email", "provision") => {
            let id = encode(required(arg(0), "email service id")?);
            mutate(Method::POST, format!("/v1/email/services/{id}/provision"), Some(json!({}))).await?
        }
        ("email", "dns-sync") => {
            let id = encode(required(arg(0), "email service id")?);
            mutate(Method::POST, format!("/v1/email/services/{id}/dns/sync"), Some(json!({}))).await?
        }
        ("hosting", "services") => client.get("/v1/hosting/services").await?,
        ("hosting", "stats") => {
            client
                .get(&format!(
                    "/v1/hosting/services/{}/stats",
                    encode(required(arg(0), "hosting service id")?)
                ))
                .await?
        }
        ("hosting", "panel-access") => {
            let target = options.target.as_deref();
            if let Some(t) = target.filter(|t| !t.is_empty())
                && t != "panel"
                && t != "filemanager"
            {
                return Err("--target must be panel or filemanager.".into());
            }
            let id = encode(required(arg(0), "hosting service id")?);
            // The SDK's default ("panel") only applies when no --target was given at all.
            let target = target.unwrap_or("panel");
            mutate(
                Method::POST,
                format!("/v1/hosting/services/{id}/panel-access"),
                Some(json!({ "target": target })),
            )
            .await?
        }
        ("lxc", "list") => client.get("/v1/lxc/instances").await?,
        ("lxc", "view" | "get") => {
            client
                .get(&format!("/v1/lxc/instances/{}", encode(required(arg(0), "LXC instance id")?)))
                .await?
        }
        ("lxc", "metrics") => {
            client
                .get(&format!(
                    "/v1/lxc/instances/{}/metrics",
                    encode(required(arg(0), "LXC instance id")?)
                ))
                .await?
        }
        ("lxc", "action") => {
            let action = required(arg(1), "LXC action")?;
            if !["start", "stop", "restart", "freeze"].contains(&action) {
                return Err("LXC action must be start, stop, restart, or freeze.".into());
            }
            if DESTRUCTIVE_ACTIONS.contains(&action) {
                confirm_destructive(action, required(arg(0), "LXC instance id")?, yes)?;
            }
            let id = encode(required(arg(0), "LXC instance id")?);
            mutate(
                Method::POST,
                format!("/v1/lxc/instances/{id}/actions"),
                Some(json!({ "action": action })),
            )
            .await?
        }
        ("lxc", "snapshots") => {
            let snapshot_command = required(arg(0), "snapshot command")?;
            let id = encode(required(arg(1), "LXC instance id")?);
            if snapshot_command == "list" {
                client.get(&format!("/v1/lxc/instances/{id}/snapshots")).await?
            } else {
                let name = required(arg(2), "snapshot name")?;
                if snapshot_command == "delete" || snapshot_command == "restore" {
                    confirm_destructive(&format!("snapshot {snapshot_command}"), name, yes)?;
                }
                if !["create", "delete", "restore"].contains(&snapshot_command) {
                    return Err("Snapshot command must be list, create, delete, or restore.".into());
                }
                let payload = json!({ "action": snapshot_command, "name": name });
                mutate(Method::POST, format!("/v1/lxc/instances/{id}/snapshots"), Some(payload)).await?
            }
        }
        ("lxc", "password") => {
            let id = required(arg(0), "LXC instance id")?;
            confirm_destructive("change LXC root password", id, yes)?;
            let password = required(arg(1), "new root password")?;
            mutate(
                Method::POST,
                format!("/v1/lxc/instances/{}/password", encode(id)),
                Some(json!({ "password": password })),
            )
            .await?
        }
        ("lxc", "reinstall") => {
            let id = required(arg(0), "LXC instance id")?;
            confirm_destructive("erase and reinstall LXC instance", id, yes)?;
            let distribution = required(arg(1), "distribution")?;
            let payload = json!({ "distribution": distribution });
            mutate(Method::POST, format!("/v1/lxc/instances/{}/reinstall", encode(id)), Some(payload)).await?
        }
        ("lxc", "terminal-ticket") => {
            let id = required(arg(0), "LXC instance id")?;
            confirm_destructive("issue LXC terminal access", id, yes)?;
            mutate(
                Method::POST,
                format!("/v1/lxc/instances/{}/terminal-ticket", encode(id)),
                Some(json!({})),
            )
            .await?
        }
        ("lxc", "auto-renew") => {
            let id = required(arg(0), "LXC instance id")?;
            let enabled = on_off(arg(1), "LXC")?;
            if !enabled {
                confirm_destructive("disable LXC auto-renew", id, yes)?;
            }
            mutate(
                Method::PUT,
                format!("/v1/lxc/instances/{}/auto-renew", encode(id)),
                Some(json!({ "enabled": enabled })),
            )
            .await?
        }
        ("lxc", "billing-period") => {
            let id = encode(required(arg(0), "LXC instance id")?);
            let months = js::to_number(required(arg(1), "billing period")?);
            if ![1.0, 3.0, 6.0, 12.0].contains(&months) {
                return Err("LXC billing period must be 1, 3, 6, or 12 months.".into());
            }
            let payload = json!({ "billingMonths": months as u8 });
            mutate(Method::PUT, format!("/v1/lxc/instances/{id}/billing-period"), Some(payload)).await?
        }
        ("kvm", "list") => client.get("/v1/kvm/instances").await?,
        ("kvm", "view" | "get") => {
            client
                .get(&format!("/v1/kvm/instances/{}", encode(required(arg(0), "KVM instance id")?)))
                .await?
        }
        ("kvm", "action") => {
            let id = required(arg(0), "KVM instance id")?;
            let action = required(arg(1), "KVM action")?;
            if !["start", "stop", "shutdown", "restart"].contains(&action) {
                return Err("KVM action must be start, stop, shutdown, or restart.".into());
            }
            if DESTRUCTIVE_ACTIONS.contains(&action) {
                confirm_destructive(action, id, yes)?;
            }
            mutate(
                Method::POST,
                format!("/v1/kvm/instances/{}/actions", encode(id)),
                Some(json!({ "action": action })),
            )
            .await?
        }
        ("kvm", "auto-renew") => {
            let id = encode(required(arg(0), "KVM instance id")?);
            let enabled = on_off(arg(1), "KVM")?;
            mutate(
                Method::PUT,
                format!("/v1/kvm/instances/{id}/auto-renew"),
                Some(json!({ "enabled": enabled })),
            )
            .await?
        }
        ("kvm", "renew") => {
            let id = encode(required(arg(0), "KVM instance id")?);
            // No validation, as in the TypeScript CLI: the SDK leaves billingMonths out when it is 0 or NaN.
            let months = arg(1)
                .filter(|m| !m.is_empty())
                .map(|m| js::to_number(m))
                .filter(|m| *m != 0.0 && !m.is_nan());
            let payload = body(&[("billingMonths", months.map(js::number_value))]);
            mutate(Method::POST, format!("/v1/kvm/instances/{id}/renew"), Some(payload)).await?
        }
        ("kvm", "cancel") => {
            let id = required(arg(0), "KVM instance id")?;
            confirm_destructive("cancel KVM service", id, yes)?;
            mutate(Method::POST, format!("/v1/kvm/instances/{}/cancel", encode(id)), Some(json!({}))).await?
        }
        ("kvm", "keep-service") => {
            let id = encode(required(arg(0), "KVM instance id")?);
            mutate(Method::POST, format!("/v1/kvm/instances/{id}/keep-service"), Some(json!({}))).await?
        }
        ("kvm", "password") => {
            let id = required(arg(0), "KVM instance id")?;
            confirm_destructive("reset KVM root password", id, yes)?;
            let password = required(arg(1), "new root password")?;
            mutate(
                Method::POST,
                format!("/v1/kvm/instances/{}/password", encode(id)),
                Some(json!({ "password": password })),
            )
            .await?
        }
        ("kvm", "snapshots") => {
            let id = encode(required(arg(1), "KVM instance id")?);
            let text = |i: usize| arg(i).map(|v| Value::String(v.clone()));
            match arg(0).map(String::as_str) {
                Some("list") => client.get(&format!("/v1/kvm/instances/{id}/snapshots")).await?,
                Some("create") => {
                    let name = required(arg(2), "snapshot name")?;
                    let payload = body(&[("name", Some(Value::String(name.into()))), ("description", text(3))]);
                    mutate(Method::POST, format!("/v1/kvm/instances/{id}/snapshots"), Some(payload)).await?
                }
                Some("update") => {
                    let snapshot = encode(required(arg(2), "snapshot id")?);
                    let payload = body(&[("name", text(3)), ("description", text(4))]);
                    mutate(Method::PATCH, format!("/v1/kvm/instances/{id}/snapshots/{snapshot}"), Some(payload)).await?
                }
                Some("delete") => {
                    let snapshot = required(arg(2), "snapshot id")?;
                    confirm_destructive("delete snapshot", snapshot, yes)?;
                    mutate(
                        Method::DELETE,
                        format!("/v1/kvm/instances/{id}/snapshots/{}", encode(snapshot)),
                        None,
                    )
                    .await?
                }
                Some("rollback") => {
                    let snapshot = required(arg(2), "snapshot id")?;
                    confirm_destructive("rollback snapshot", snapshot, yes)?;
                    let payload = json!({ "snapshotId": snapshot });
                    mutate(Method::POST, format!("/v1/kvm/instances/{id}/snapshots/rollback"), Some(payload)).await?
                }
                _ => return Err("Unknown kvm snapshots command.".into()),
            }
        }
        ("vps", _) => return Err("The `vps` resource was retired. Use `lxc` for LXC inventory or `kvm` for KVM management.".into()),
        _ => return Err("Unknown command. Run `kmerhosting --help` for usage.".into()),
    };

    print_payload(out, &result, options.json)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reads_options_anywhere_and_ignores_unknown_ones() {
        let options = parse(&args(&[
            "domains",
            "--json",
            "list",
            "--foo",
            "--base-url",
            "http://x",
            "--target=panel",
            "-h",
        ]))
        .unwrap();
        assert!(options.json && !options.yes);
        assert_eq!(options.base_url.as_deref(), Some("http://x"));
        assert_eq!(options.target.as_deref(), Some("panel"));
        assert_eq!(options.positionals, args(&["domains", "list", "-h"]));
    }

    #[test]
    fn keeps_the_last_occurrence_and_switches_given_a_value() {
        let options = parse(&args(&[
            "--base-url=a",
            "--base-url",
            "b",
            "--yes=no",
            "--json=",
            "--idempotency-key=",
            "x",
        ]))
        .unwrap();
        assert_eq!(options.base_url.as_deref(), Some("b"));
        assert!(options.yes && options.json);
        assert_eq!(options.idempotency_key.as_deref(), Some(""));
        assert_eq!(options.positionals, args(&["x"]));
    }

    #[test]
    fn requires_a_value_for_value_options() {
        for argv in [
            &["--base-url"][..],
            &["--target", "--json"],
            &["--idempotency-key", ""],
            &["a", "--base-url"],
        ] {
            match parse(&args(argv)) {
                Err(CliError::Message(message)) => assert!(message.starts_with("Option --") && message.ends_with(" requires a value.")),
                other => panic!("{argv:?}: {other:?}"),
            }
        }
        assert_eq!(
            parse(&args(&["--idempotency-key", "-k"])).unwrap().idempotency_key.as_deref(),
            Some("-k")
        );
    }

    #[test]
    fn help_text_names_the_version_and_the_key() {
        assert!(HELP.starts_with(&format!("KmerHosting CLI {VERSION}\n\nUsage:\n")));
        assert!(HELP.contains("  call <operation> [name=value ...]"));
        assert!(HELP.ends_with("  Set KMERHOSTING_API_KEY in the environment.\n"));
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }
}
