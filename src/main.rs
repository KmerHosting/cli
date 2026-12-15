//! `kmerhosting`: the official command-line interface for the KmerHosting API.
//!
//! Rust port of KmerHosting/cli (`@kmerhosting/cli` 0.4.0): same commands, options, environment
//! variables, output and exit status, plus `operations` and `call` for every operation of the API.
//! See `kmerhosting --help`.

mod cli;
mod client;
mod js;
mod operations;
mod output;
mod search;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    // Arguments that are not valid UTF-8 are read lossily, as Node does.
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let env = cli::Env::from_process();
    let status = cli::main(&argv, &env, &mut std::io::stdout().lock(), &mut std::io::stderr().lock()).await;
    std::process::exit(status);
}
