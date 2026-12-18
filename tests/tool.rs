//! The hosted tool (`docs/api.md`, 「The hosted tool」), called as the tool host calls it, over the service's own
//! routes on a scratch store, a stand-in receiver and a stand-in account service.
//!
//! Who a call acts for is the session record's holder, asked of the receiver for the account he acts as, and the
//! call goes on naming that account; the service then reads within the account's own reach, answered by the
//! account service's relation checks. These tests hold every entry to answering within the acting account's reach,
//! and every identity failure of the receiver to a refusal before the service is called. The manifest, the schemas
//! kept beside it and the entries the executable answers are held to one another, and the filing is held out of all
//! three.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::get;
use bmo_review::http::{Standing, router};
use bmo_review::settings::Settings;
use bmo_review::store::Store;
use bmo_review::tool::{NAMESPACE, TOOL, answer, entries, full_name, schema_files};
use config::{Config, File, FileFormat};
use serde_json::{Value, json};

use crate::owners::{ACCOUNT, account_service, checkout};
use crate::screen::scratch;

const SERVICE: &str = "service-test-token";
const RECEIVER: &str = "receiver-test-token";
/// The project the scratch service reads.
const PROJECT: &str = "project-a";
/// The account the stand-in receiver resolves the reviewing holder to, and the one the stand-in account service
/// grants the project to.
const GRANTED: i64 = 1;

/// The holders the stand-in receiver knows: the reviewer, granted the project; a limited holder, granted nothing;
/// and a stranger the receiver refuses.
const REVIEWER: &str = "reviewer";
const LIMITED: &str = "limited";
const STRANGER: &str = "stranger";

/// The holders the stand-in receiver was asked for, each with the bearer it was asked with.
type Asked = Arc<Mutex<Vec<(String, String)>>>;

/// The account the stand-in receiver resolves `holder` to, none for a holder it refuses.
fn account_of(holder: &str) -> Option<i64> {
  match holder {
    REVIEWER => Some(GRANTED),
    LIMITED => Some(GRANTED + 1),
    _ => None,
  }
}

/// The receiver's acting-account route, answered with the account the holder acts as and the standing the receiver
/// always answers, a holder it does not know refused as the receiver does.
async fn acting_account(
  State(asked): State<Asked>,
  headers: HeaderMap,
  Query(query): Query<HashMap<String, String>>,
) -> Response {
  let holder = query.get("supervisor").cloned().unwrap_or_default();
  let bearer = headers
    .get(header::AUTHORIZATION)
    .and_then(|value| value.to_str().ok())
    .unwrap_or_default();

  asked.lock().expect("the record is held").push((holder.clone(), bearer.to_owned()));

  match account_of(&holder) {
    Some(account) => {
      let said = json!({ "supervisor": holder, "account": account, "administrator": false });

      Json(said).into_response()
    }
    None => {
      let refused = json!({ "code": "unknown-supervisor", "error": "no supervisor of that name" });

      (StatusCode::NOT_FOUND, Json(refused)).into_response()
    }
  }
}

/// A router served on a port of its own until its runtime ends, answered at its address.
async fn served(router: Router) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = listener.local_addr().expect("the port is known").to_string();

  tokio::spawn(async move { axum::serve(listener, router).await });

  address
}

/// The stand-in receiver, its address and the record of what it was asked.
async fn receiver() -> (String, Asked) {
  let asked = Asked::default();
  let routes = Router::new()
    .route("/acting-account", get(acting_account))
    .with_state(Arc::clone(&asked));

  (format!("http://{}", served(routes).await), asked)
}

/// The service over one project's checkout under `folder`, on a scratch store, asking the account service at
/// `account`: its `host:port` and the project's HEAD.
async fn service(folder: &Path, account: &str) -> (String, String) {
  let head = checkout(&folder.join(PROJECT));
  let settings = format!(
    "[server]\ntoken = '{SERVICE}'\n\n[account]\naddress = '{account}'\ntoken = '{ACCOUNT}'\n\n[[projects]]\n\
     name = '{PROJECT}'\ncheckout = '{}'\n",
    folder.join(PROJECT).display()
  );

  std::fs::write(folder.join("settings.toml"), settings).expect("the settings are written");

  let settings = Settings::read(folder, Some(HashMap::new())).expect("the settings read");
  let store = Store::open(&folder.join("review.db")).await.expect("the store opens");
  let routes =
    router(Standing::new(settings, store).expect("the service stands")).expect("the routes stand");

  (served(routes).await, head)
}

/// A data root whose `env/review.toml` names the service at `listen` and the receiver at `receiver`, as the
/// deployment's own file stands them.
fn data_root(folder: &Path, listen: &str, receiver: &str) -> PathBuf {
  let root = folder.join("data");

  std::fs::create_dir_all(root.join("env")).expect("the data root is made");
  std::fs::write(
    root.join("env/review.toml"),
    format!(
      "[server]\nlisten = '{listen}'\ntoken = '{SERVICE}'\n\n[receiver]\naddress = '{receiver}'\ntoken = \
       '{RECEIVER}'\n"
    ),
  )
  .expect("the settings are written");

  root
}

/// One call as the tool host hands it: the entry, the session's holder, and the data root the record names.
async fn call(root: &Path, entry: &str, holder: &str, arguments: Value) -> Value {
  let handed = json!({
    "protocol": 1,
    "kind": "call",
    "entry": full_name(entry),
    "arguments": arguments,
    "session": {
      "holderName": holder, "namespaces": [NAMESPACE], "capabilities": ["room.tools"], "grants": [],
      "variables": { "BMO_DATA_DIR": root.to_string_lossy() }, "createdAt": 1,
    },
  });

  answer(&handed.to_string()).await
}

/// The structured answer of a call that was answered.
fn answered(result: &Value) -> &Value {
  assert_eq!(result["isError"], json!(false), "an answer: {result}");

  &result["structuredContent"]
}

/// The sentence of a call that was refused.
fn refusal(result: &Value) -> String {
  assert_eq!(result["isError"], json!(true), "a refusal: {result}");

  result["content"][0]["text"].as_str().expect("the refusal says why").to_owned()
}

/// The reviews the service holds, read at its own path for the account granted the project.
async fn reviews(listen: &str) -> Vec<Value> {
  let page: Value = reqwest::Client::new()
    .get(format!("http://{listen}/reviews"))
    .bearer_auth(SERVICE)
    .header("Acting-Account", GRANTED.to_string())
    .send()
    .await
    .expect("the service answers")
    .json()
    .await
    .expect("a page");

  page["items"].as_array().expect("a page's items").clone()
}

/// A stand-in account service granting the project to the account the reviewer acts as.
async fn granted_account_service() -> String {
  let mut reaches = HashMap::new();
  reaches.insert(GRANTED, vec![PROJECT.to_owned()]);
  account_service(reaches).await
}

#[tokio::test]
async fn a_holder_reaches_every_entry_within_the_reach_the_store_grants_their_account() {
  let folder = scratch("tool-reach");
  let account = granted_account_service().await;
  let (listen, head) = service(&folder, &account).await;
  let (receiver, asked) = receiver().await;
  let root = data_root(&folder, &listen, &receiver);

  let projects = call(&root, "review_projects", REVIEWER, json!({})).await;
  assert_eq!(answered(&projects)["items"][0]["name"], json!(PROJECT));

  let commits = call(&root, "review_commits", REVIEWER, json!({ "projectName": PROJECT })).await;
  assert_eq!(answered(&commits)["items"][0]["id"], json!(head));

  let diff =
    call(&root, "review_diff", REVIEWER, json!({ "projectName": PROJECT, "commitId": head })).await;
  assert_eq!(answered(&diff)["id"], json!(head));

  let opened = call(
    &root,
    "review_create",
    REVIEWER,
    json!({ "projectName": PROJECT, "revision": head, "title": "A look", "authorName": "reviewer" }),
  )
  .await;
  let review_id = answered(&opened)["id"].as_i64().expect("the review's id");

  let comment = json!({ "reviewId": review_id, "path": "README.md", "line": 1, "text": "Fine.", "authorName": "reviewer" });
  let commented = call(&root, "review_comment", REVIEWER, comment).await;
  assert_eq!(answered(&commented)["text"], json!("Fine."));

  let listed = call(&root, "review_reviews", REVIEWER, json!({ "projectName": PROJECT })).await;
  assert_eq!(answered(&listed)["items"][0]["id"], json!(review_id));

  let thread = call(&root, "review_review", REVIEWER, json!({ "reviewId": review_id })).await;
  assert_eq!(answered(&thread)["review"]["id"], json!(review_id));
  assert_eq!(answered(&thread)["comments"]["items"].as_array().map(Vec::len), Some(1));

  let held = asked.lock().expect("the record is held").clone();
  assert_eq!(held.len(), 7, "the receiver is asked once for every call");
  assert!(
    held
      .iter()
      .all(|(holder, bearer)| holder == REVIEWER && *bearer == format!("Bearer {RECEIVER}")),
    "the receiver is asked for the record's own holder, with the receiver's token: {held:?}"
  );

  let refused = call(&root, "review_comment", REVIEWER, json!({ "reviewId": review_id })).await;
  assert!(
    refusal(&refused).contains("bad-request"),
    "the service's refusal is the plugin's error shape"
  );
}

#[tokio::test]
async fn a_holder_the_store_grants_nothing_reads_no_project_and_is_not_refused() {
  let folder = scratch("tool-empty");
  let account = granted_account_service().await;
  let (listen, _head) = service(&folder, &account).await;
  let (receiver, _asked) = receiver().await;
  let root = data_root(&folder, &listen, &receiver);

  let projects = call(&root, "review_projects", LIMITED, json!({})).await;

  assert_eq!(
    answered(&projects)["items"].as_array().map(Vec::len),
    Some(0),
    "a holder the store grants nothing is answered within its own reach, not refused: {projects}"
  );
}

#[tokio::test]
async fn identity_failures_are_refused_before_the_service_is_called() {
  let folder = scratch("tool-refused");
  let account = granted_account_service().await;
  let (listen, head) = service(&folder, &account).await;
  let (receiver, asked) = receiver().await;
  let root = data_root(&folder, &listen, &receiver);
  let opening =
    json!({ "projectName": PROJECT, "revision": head, "title": "A look", "authorName": "reviewer" });

  // A holder the receiver refuses is refused before the service is called.
  let why = refusal(&call(&root, "review_create", STRANGER, opening.clone()).await);

  assert!(why.contains("the receiver could not be asked"), "{why}");
  assert!(reviews(&listen).await.is_empty(), "no refused call reached the service");

  // A session naming no holder is refused, and no holder is asked of no one.
  let asked_before = asked.lock().expect("the record is held").len();
  let no_holder = refusal(&call(&root, "review_projects", "  ", json!({})).await);

  assert!(no_holder.contains("names no one holding it"), "{no_holder}");
  assert_eq!(
    asked.lock().expect("the record is held").len(),
    asked_before,
    "no holder is asked of no one"
  );

  // A data root naming no receiver refuses every call.
  let unnamed = data_root(&folder.join("unnamed"), &listen, "");
  let no_receiver = refusal(&call(&unnamed, "review_projects", REVIEWER, json!({})).await);

  assert!(no_receiver.contains("name no receiver"), "{no_receiver}");
}

#[test]
fn the_manifest_declares_every_entry_with_its_schemas_and_never_the_filing() {
  let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools").join(TOOL);
  let kept =
    |file: &str| std::fs::read_to_string(folder.join(file)).unwrap_or_else(|why| panic!("{file}: {why}"));
  let manifest: Value = Config::builder()
    .add_source(File::from_str(&kept("tool.toml"), FileFormat::Toml))
    .build()
    .and_then(Config::try_deserialize)
    .expect("the manifest reads");

  assert_eq!(manifest["tool"]["name"], json!(TOOL), "the tool is named for its folder");
  assert_eq!(manifest["tool"]["protocol"], json!(1), "the host's call protocol");

  let declared = manifest["entry"].as_array().expect("the manifest declares its entries");
  let names: Vec<&str> = declared.iter().map(|entry| entry["name"].as_str().expect("a name")).collect();
  let answering: Vec<&'static str> = entries().iter().map(|entry| entry.name).collect();

  assert_eq!(
    names, answering,
    "the manifest declares every entry the executable answers, in its order"
  );
  assert!(!answering.contains(&"review_file_item"), "the filing is the plugin's alone");

  for (declared, entry) in declared.iter().zip(entries()) {
    let name = entry.name;
    let (input, output) = schema_files(&entry);

    assert_eq!(declared["namespace"], json!(NAMESPACE), "{name}: its namespace");
    assert_eq!(
      declared["capabilities"],
      json!(["room.tools"]),
      "{name}: the capability every supervisor holds"
    );
    assert_eq!(declared["description"], json!(entry.description), "{name}: the plugin's own line");
    assert_eq!(
      declared["hints"]["read_only"].as_bool().unwrap_or(false),
      entry.route.starts_with("GET"),
      "{name}: a reading marks read_only, a writing leaves it out"
    );
    assert_eq!(
      kept(declared["input"].as_str().expect("an input")),
      input,
      "cargo run --example tool_schemas writes {name}'s schemas again"
    );
    assert_eq!(kept(declared["output"].as_str().expect("an output")), output, "{name}'s output schema");
    assert!(
      folder.join(declared["manual"].as_str().expect("a manual")).is_file(),
      "{name}: its manual stands"
    );
  }
}

#[tokio::test]
async fn the_filing_is_no_entry_of_the_hosted_tool() {
  let folder = scratch("tool-filing");
  let (receiver, asked) = receiver().await;
  let root = data_root(&folder, "127.0.0.1:1", &receiver);
  let result = call(&root, "review_file_item", REVIEWER, json!({})).await;

  assert!(refusal(&result).contains("no entry of this tool is named bmo/review_file_item"));
  assert!(
    asked.lock().expect("the record is held").is_empty(),
    "nothing is resolved for an entry not there"
  );
}

#[test]
fn every_schema_carries_exactly_the_definitions_it_uses() {
  for tool in bmo_review::mcp::tools() {
    let (input, output) = tool.schemas();

    assert_only_used_definitions(&Value::Object(input), &format!("{} input", tool.name));
    assert_only_used_definitions(&Value::Object(output), &format!("{} output", tool.name));
  }
}

/// Fails unless the schema's `$defs` are exactly the ones its body refers to, directly or through each other.
fn assert_only_used_definitions(schema: &Value, what: &str) {
  let empty = serde_json::Map::new();
  let definitions = schema["$defs"].as_object().unwrap_or(&empty);
  let mut body = schema.clone();
  body.as_object_mut().unwrap().remove("$defs");
  let mut reached: Vec<String> = Vec::new();
  let mut pending = vec![body];
  while let Some(value) = pending.pop() {
    let mut found = Vec::new();
    collect_references(&value, &mut found);
    for reference in found {
      let name = reference
        .strip_prefix("#/$defs/")
        .unwrap_or_else(|| panic!("{what}: {reference} is not a definition of the schema"));
      let definition = definitions
        .get(name)
        .unwrap_or_else(|| panic!("{what}: {name} is referred to but not defined"));
      if !reached.iter().any(|known| known == name) {
        reached.push(name.to_owned());
        pending.push(definition.clone());
      }
    }
  }
  let mut defined: Vec<&String> = definitions.keys().collect();
  defined.sort();
  reached.sort();
  assert_eq!(
    defined,
    reached.iter().collect::<Vec<_>>(),
    "{what}: its definitions are not exactly the ones it uses"
  );
}

fn collect_references(value: &Value, found: &mut Vec<String>) {
  match value {
    Value::Object(object) => {
      if let Some(Value::String(reference)) = object.get("$ref") {
        found.push(reference.clone());
      }
      object.values().for_each(|value| collect_references(value, found));
    }
    Value::Array(values) => values.iter().for_each(|value| collect_references(value, found)),
    _ => {}
  }
}
