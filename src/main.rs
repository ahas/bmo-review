//! `bmo-review`: the service, its health, the harness plugin's MCP server and its OpenAPI document, in one binary
//! (`docs/api.md`).

use std::io::{Read, Write};
use std::process::ExitCode;

use bmo_review::client::ReviewClient;
use bmo_review::settings::Settings;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "bmo-review", version = bmo_review::VERSION, about = "Code review over git checkouts")]
struct Command {
  #[command(subcommand)]
  word: Word,
}

#[derive(Subcommand)]
enum Word {
  /// Opens the store and answers the routes.
  Serve,
  /// Whether the service the settings name answers ready; ends 0 where it does.
  Health,
  /// Runs the harness plugin's MCP server on standard input and output, calling the service at its address.
  Mcp {
    /// The service's base address; `http://` and the settings' listen address where absent.
    #[arg(long)]
    address: Option<String>,
    /// The service's bearer token; the settings' token where absent.
    #[arg(long)]
    token: Option<String>,
    /// The account every call acts for, read within the reach its relations grant; none reaches no project.
    #[arg(long)]
    acting_account: Option<i64>,
  },
  /// Answers one call of the hosted tool as the tool host hands it on standard input, reading the deployment's
  /// settings from the data root the call's record names.
  Tool,
  /// Prints the OpenAPI document, as `docs/openapi.json` keeps it.
  Openapi,
  /// Prints how a console reaches the service, as the testbed's console probe asks it: the base address, the
  /// console credential and the service token, as one JSON object.
  ConsoleReach,
}

#[tokio::main]
async fn main() -> ExitCode {
  match run(Command::parse().word).await {
    Ok(()) => ExitCode::SUCCESS,
    Err(why) => {
      if !why.is_empty() {
        eprintln!("bmo-review: {why}");
      }
      ExitCode::FAILURE
    }
  }
}

/// Runs one word; an empty error fails in silence.
async fn run(word: Word) -> Result<(), String> {
  match word {
    Word::Openapi => std::io::stdout()
      .lock()
      .write_all(bmo_review::openapi::openapi_json().as_bytes())
      .map_err(|_| String::new()),
    // The hosted tool reads the deployment's settings from the data root its call's record names.
    Word::Tool => {
      let mut input = String::new();

      std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|why| format!("the call could not be read: {why}"))?;
      println!("{}", bmo_review::tool::answer(&input).await);
      Ok(())
    }
    Word::Serve => bmo_review::serve(settings()?).await,
    Word::Health => bmo_review::health::ask(&settings()?).await,
    Word::Mcp {
      address,
      token,
      acting_account,
    } => {
      let settings = settings()?;
      let address = address.unwrap_or_else(|| format!("http://{}", settings.server.listen));
      let token = token.unwrap_or_else(|| settings.server.token.clone());
      let client = ReviewClient::new(&address, &token).map_err(|why| why.to_string())?;
      let client = match acting_account {
        Some(account) => client.with_acting_account(account),
        None => client,
      };

      bmo_review::mcp::serve(client).await
    }
    Word::ConsoleReach => {
      println!("{}", bmo_review::console::reach(&settings()?));
      Ok(())
    }
  }
}

fn settings() -> Result<Settings, String> {
  Settings::load().map_err(|why| why.to_string())
}
