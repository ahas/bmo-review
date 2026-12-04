//! The hosted tool (`docs/api.md`, 「The hosted tool」), called as the tool host calls it, over the service's own
//! routes on a scratch store and a stand-in receiver.
//!
//! Who may be acted for is the rule under every entry: the session record's holder, asked of the receiver, and a
//! call answered only for the platform administrator's account in a turn of his own words alone. These tests hold
//! every entry to answering there through the service's routes, and every other answer of the receiver to a
//! refusal before the service is called. The manifest, the schemas kept beside it and the entries the executable
//! answers are held to one another, and the filing is held out of all three.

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

use crate::owners::checkout;
use crate::screen::scratch;

const SERVICE: &str = "service-test-token";
const RECEIVER: &str = "receiver-test-token";
/// The project the scratch service reads.
const PROJECT: &str = "project-a";

/// The holders the stand-in receiver knows, each answered as its name says.
const OWN_TURN: &str = "admin-own-turn";
const GROUP_TURN: &str = "admin-group-turn";
const UNSAID_TURN: &str = "admin-unsaid-turn";
const MEMBER: &str = "member-own-turn";
const UNSAID_STANDING: &str = "standing-unsaid";
const STRANGER: &str = "stranger";

/// The holders the stand-in receiver was asked for, each with the bearer it was asked with.
type Asked = Arc<Mutex<Vec<(String, String)>>>;

/// The receiver's acting-account route as each holder above is answered: its administrator standing and what it
/// says of the turn, a field it leaves out left out, and a holder it does not know refused as the receiver does.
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

  let said = match holder.as_str() {
    OWN_TURN => json!({ "administrator": true, "personalTurn": true }),
    GROUP_TURN => json!({ "administrator": true, "personalTurn": false }),
    UNSAID_TURN => json!({ "administrator": true }),
    MEMBER => json!({ "administrator": false, "personalTurn": true }),
    UNSAID_STANDING => json!({ "personalTurn": true }),
    _ => {
      let refused = json!({ "code": "unknown-supervisor", "error": "no supervisor of that name" });

      return (StatusCode::NOT_FOUND, Json(refused)).into_response();
    }
  };
  let mut said = said;

  said["supervisor"] = json!(holder);
  said["account"] = json!(1);
  Json(said).into_response()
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

/// The service over one project's checkout under `folder`, on a scratch store: its `host:port` and the project's
/// HEAD.
async fn service(folder: &Path) -> (String, String) {
  let head = checkout(&folder.join(PROJECT));
  let settings = format!(
    "[server]\ntoken = '{SERVICE}'\n\n[[projects]]\nname = '{PROJECT}'\ncheckout = '{}'\n",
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

/// The reviews the service holds, read at its own path.
async fn reviews(listen: &str) -> Vec<Value> {
  let page: Value = reqwest::Client::new()
    .get(format!("http://{listen}/reviews"))
    .bearer_auth(SERVICE)
    .send()
    .await
    .expect("the service answers")
    .json()
    .await
    .expect("a page");

  page["items"].as_array().expect("a page's items").clone()
}

#[tokio::test]
async fn the_administrator_in_a_turn_of_his_own_words_reaches_every_entry_through_the_routes() {
  let folder = scratch("tool-own-turn");
  let (listen, head) = service(&folder).await;
  let (receiver, asked) = receiver().await;
  let root = data_root(&folder, &listen, &receiver);

  let projects = call(&root, "review_projects", OWN_TURN, json!({})).await;
  assert_eq!(answered(&projects)["items"][0]["name"], json!(PROJECT));

  let commits = call(&root, "review_commits", OWN_TURN, json!({ "projectName": PROJECT })).await;
  assert_eq!(answered(&commits)["items"][0]["id"], json!(head));

  let diff =
    call(&root, "review_diff", OWN_TURN, json!({ "projectName": PROJECT, "commitId": head })).await;
  assert_eq!(answered(&diff)["id"], json!(head));

  let opened = call(
    &root,
    "review_create",
    OWN_TURN,
    json!({ "projectName": PROJECT, "revision": head, "title": "A look", "authorName": "reviewer" }),
  )
  .await;
  let review_id = answered(&opened)["id"].as_i64().expect("the review's id");

  let comment = json!({ "reviewId": review_id, "path": "README.md", "line": 1, "text": "Fine.", "authorName": "reviewer" });
  let commented = call(&root, "review_comment", OWN_TURN, comment).await;
  assert_eq!(answered(&commented)["text"], json!("Fine."));

  let listed = call(&root, "review_reviews", OWN_TURN, json!({ "projectName": PROJECT })).await;
  assert_eq!(answered(&listed)["items"][0]["id"], json!(review_id));

  let thread = call(&root, "review_review", OWN_TURN, json!({ "reviewId": review_id })).await;
  assert_eq!(answered(&thread)["review"]["id"], json!(review_id));
  assert_eq!(answered(&thread)["comments"]["items"].as_array().map(Vec::len), Some(1));

  let held = asked.lock().expect("the record is held").clone();
  assert_eq!(held.len(), 7, "the receiver is asked once for every call");
  assert!(
    held
      .iter()
      .all(|(holder, bearer)| holder == OWN_TURN && *bearer == format!("Bearer {RECEIVER}")),
    "the receiver is asked for the record's own holder, with the receiver's token: {held:?}"
  );

  let refused = call(&root, "review_comment", OWN_TURN, json!({ "reviewId": review_id })).await;
  assert!(
    refusal(&refused).contains("bad-request"),
    "the service's refusal is the plugin's error shape"
  );
}

#[tokio::test]
async fn every_other_holder_and_turn_is_refused_before_the_service_is_called() {
  let folder = scratch("tool-refused");
  let (listen, head) = service(&folder).await;
  let (receiver, asked) = receiver().await;
  let root = data_root(&folder, &listen, &receiver);
  let opening =
    json!({ "projectName": PROJECT, "revision": head, "title": "A look", "authorName": "reviewer" });
  let cases = [
    (GROUP_TURN, "not all the administrator's own"),
    (UNSAID_TURN, "said nothing of whose words"),
    (MEMBER, "not the platform administrator's"),
    // The receiver's contract always answers the standing: an answer without it does not read.
    (UNSAID_STANDING, "the receiver could not be asked"),
    (STRANGER, "the receiver could not be asked"),
  ];

  for (holder, said) in cases {
    let why = refusal(&call(&root, "review_create", holder, opening.clone()).await);

    assert!(why.contains(said), "{holder}: {why}");
  }

  assert!(reviews(&listen).await.is_empty(), "no refused call reached the service");
  assert_eq!(
    asked.lock().expect("the record is held").len(),
    cases.len(),
    "each was judged by the receiver"
  );

  let no_holder = refusal(&call(&root, "review_projects", "  ", json!({})).await);
  assert!(no_holder.contains("names no one holding it"), "{no_holder}");
  assert_eq!(
    asked.lock().expect("the record is held").len(),
    cases.len(),
    "no holder is asked of no one"
  );

  let unnamed = data_root(&folder.join("unnamed"), &listen, "");
  let no_receiver = refusal(&call(&unnamed, "review_projects", OWN_TURN, json!({})).await);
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
  let result = call(&root, "review_file_item", OWN_TURN, json!({})).await;

  assert!(refusal(&result).contains("no entry of this tool is named bmo/review_file_item"));
  assert!(
    asked.lock().expect("the record is held").is_empty(),
    "nothing is judged for an entry not there"
  );
}
