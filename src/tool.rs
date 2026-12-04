//! `bmo-review tool`: the service's verbs as the entries of one tool of the tool host, `code-review`, protocol 1,
//! a process per call (`docs/api.md`, 「The hosted tool」). Its entries are the harness plugin's tools the plugin's
//! table marks hosted, each the same thin call of one route through the service's own client; this module adds
//! only the reading of the host's call and the one judgement every call passes before the service is called.
//!
//! The judgement: the session record's holder, never an argument, is asked of the receiver, and the call goes on
//! only where the receiver answers that holder as the platform administrator's account carrying a turn of his own
//! words alone. The store is one for the whole deployment and its projects are the platform's own source, so
//! nobody else is acted for, and no holder standing for nobody falls back to the administrator.

use std::collections::BTreeMap;
use std::path::Path;

use receiver_client::ReceiverClient;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::ReviewClient;
use crate::mcp::{self, ReviewTool};
use crate::settings::{Peer, Settings};

/// The namespace every entry of this tool stands under, as its manifest declares it.
pub const NAMESPACE: &str = "bmo";
/// The tool's name, the name its folder and its registration go by.
pub const TOOL: &str = "code-review";
/// The protocol version the host hands a call with.
pub const PROTOCOL: u32 = 1;
/// The record's variable naming the data root.
pub const DATA_ROOT_VARIABLE: &str = "BMO_DATA_DIR";

/// One session's record, as much of it as the tool reads: who holds it, and where the deployment's settings
/// stand. The holder is written by the session's issuer, and no argument names another.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Session {
  #[serde(default)]
  holder_name: String,
  #[serde(default)]
  variables: BTreeMap<String, String>,
}

/// One call as the host hands it.
#[derive(Deserialize)]
struct Handed {
  protocol: u32,
  #[serde(default)]
  kind: String,
  #[serde(default)]
  entry: Option<String>,
  #[serde(default)]
  arguments: Option<Value>,
  session: Session,
}

/// The entries of the hosted tool: the plugin's tools it answers, in the plugin's order.
pub fn entries() -> Vec<ReviewTool> {
  mcp::tools().into_iter().filter(ReviewTool::hosted).collect()
}

/// An entry's full name, as the host and the manifest write it.
pub fn full_name(name: &str) -> String {
  format!("{NAMESPACE}/{name}")
}

/// An entry's input and output schemas, as its folder keeps them beside the manifest.
pub fn schema_files(entry: &ReviewTool) -> (String, String) {
  let written = |schema| {
    let mut text = serde_json::to_string_pretty(&Value::Object(schema)).unwrap_or_default();

    text.push('\n');
    text
  };
  let (input, output) = entry.schemas();

  (written(input), written(output))
}

/// A tool result a caller reads as a refusal.
fn refusal(why: &str) -> Value {
  json!({ "content": [{ "type": "text", "text": why }], "isError": true })
}

/// A call this executable could not read an answer out of, which is not the caller's to fix.
fn failure(why: &str) -> Value {
  refusal(&format!("ERROR: {why}"))
}

/// Whether `holder` may be acted for: refused, in the sentence the caller reads, unless the receiver answers it as
/// the platform administrator's account carrying a turn of his own words alone.
async fn judged(receiver: &Peer, holder: &str) -> Result<(), String> {
  if holder.trim().is_empty() {
    return Err("the session names no one holding it, so the call has no one to act for".to_owned());
  }
  if receiver.address.trim().is_empty() {
    return Err("the settings name no receiver, so whose turn this is cannot be judged".to_owned());
  }

  let asked = |why: String| format!("the receiver could not be asked: {why}");
  let http = bmo_app_transport::apply(reqwest::Client::builder(), &receiver.address)
    .build()
    .map_err(|why| asked(why.to_string()))?;
  let acting = ReceiverClient::new(&receiver.address, receiver.token.clone())
    .map_err(asked)?
    .with_http(http)
    .acting_account(Some(holder))
    .await
    .map_err(|why| asked(why.to_string()))?;

  if !acting.administrator {
    return Err(format!(
      "{holder} acts for an account that is not the platform administrator's: the code review tool reads the \
       platform's source and its reviews for the administrator alone"
    ));
  }

  match acting.personal_turn {
    Some(true) => Ok(()),
    Some(false) => Err(format!(
      "{holder} is answering a turn whose words are not all the administrator's own: the code review tool \
       answers a turn of his own words alone"
    )),
    None => Err(format!(
      "the receiver said nothing of whose words {holder} is answering, so the turn cannot be judged: the code \
       review tool answers a turn of the administrator's own words alone"
    )),
  }
}

/// The tool's answer to one call as the host hands it.
pub async fn answer(input: &str) -> Value {
  let handed: Handed = match serde_json::from_str(input) {
    Ok(handed) => handed,
    Err(why) => return failure(&format!("the call does not read: {why}")),
  };

  if handed.protocol != PROTOCOL || handed.kind != "call" {
    return failure(&format!(
      "this tool answers a protocol {PROTOCOL} call of one of its own entries alone"
    ));
  }

  let full = handed.entry.unwrap_or_default();
  let Some(entry) = entries().into_iter().find(|entry| full_name(entry.name) == full) else {
    return failure(&format!("no entry of this tool is named {full}"));
  };
  let Some(data_root) = handed.session.variables.get(DATA_ROOT_VARIABLE) else {
    return failure(&format!("the session record names no data root in {DATA_ROOT_VARIABLE}"));
  };
  let settings = match Settings::deployed(Path::new(data_root)) {
    Ok(settings) => settings,
    Err(why) => return failure(&why.to_string()),
  };

  if let Err(why) = judged(&settings.receiver, &handed.session.holder_name).await {
    return refusal(&why);
  }

  let client =
    match ReviewClient::new(&format!("http://{}", settings.server.listen), &settings.server.token) {
      Ok(client) => client,
      Err(why) => return failure(&why.to_string()),
    };

  match entry.call(client, handed.arguments.unwrap_or_else(|| json!({}))).await {
    Ok(answered) => json!({
      "content": [{ "type": "text", "text": serde_json::to_string_pretty(&answered).unwrap_or_default() }],
      "isError": false,
      "structuredContent": answered,
    }),
    Err(why) => refusal(&why.content().to_string()),
  }
}
