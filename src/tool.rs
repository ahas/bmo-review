//! `bmo-review tool`: the service's verbs as the entries of one tool of the tool host, `code-review`, protocol 1,
//! a process per call (`docs/api.md`, 「The hosted tool」). Its entries are the harness plugin's tools the plugin's
//! table marks hosted, each the same thin call of one route through the service's own client; this module adds
//! only the reading of the host's call and the one resolution every call passes before the service is called.
//!
//! The resolution: the session record's holder, never an argument, is asked of the receiver for the account he
//! acts as, and the call goes on naming that account, so the service reads within the account's own reach. The
//! tool holds no permission rule of its own: who a holder reaches is the account service's relation checks'
//! answer, and a holder the receiver cannot answer for is refused before the service is called.

use std::collections::BTreeMap;
use std::path::Path;

use receiver_client::{ClientFailure, ReceiverClient};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::ReviewClient;
use crate::designed;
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

/// The account the session's holder acts as, resolved of the receiver: refused, in the sentence the caller reads,
/// where the session names no holder, no receiver is named, or the receiver cannot be asked.
async fn acting_account(receiver: &Peer, key: Option<&str>, holder: &str) -> Result<i64, String> {
  if holder.trim().is_empty() {
    return Err("the session names no one holding it, so the call has no one to act for".to_owned());
  }
  if receiver.address.trim().is_empty() {
    return Err("the settings name no receiver, so the call has no one to act for".to_owned());
  }

  let asked = |why: String| format!("the receiver could not be asked: {why}");
  let http = bmo_app_transport::apply(reqwest::Client::builder(), &receiver.address)
    .build()
    .map_err(|why| asked(why.to_string()))?;
  let client = |bearer: &str| {
    ReceiverClient::new(&receiver.address, bearer)
      .map(|client| client.with_http(http.clone()))
      .map_err(asked)
  };

  if let Some(key) = key {
    match client(key)?.acting_account(Some(holder)).await {
      Err(ClientFailure::Answered {
        status: 401 | 403, ..
      }) => {}
      answered => return answered.map(|acting| acting.account).map_err(|why| asked(why.to_string())),
    }
  }

  let acting = client(&receiver.token)?
    .acting_account(Some(holder))
    .await
    .map_err(|why| asked(why.to_string()))?;

  Ok(acting.account)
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

  // The tool host runs the tool as agency, whose key the call goes under first.
  let key = designed::key_under(Path::new(data_root), "agency").ok();
  let account = match acting_account(&settings.receiver, key.as_deref(), &handed.session.holder_name).await
  {
    Ok(account) => account,
    Err(why) => return refusal(&why),
  };

  let client =
    match ReviewClient::new(&format!("http://{}", settings.server.listen), &settings.server.token) {
      Ok(client) => client,
      Err(why) => return failure(&why.to_string()),
    };
  let client = client.with_acting_account(account);
  let client = match key {
    Some(key) => client.with_first_bearer(key),
    None => client,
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
