//! The calls made out under the service's key (`docs/api.md`, 「Calls this service makes」): the key first and,
//! where the peer refuses it, the same request once more as it was made before there was one.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use bmo_review::http::{Standing, router};
use bmo_review::settings::Settings;
use bmo_review::store::Store;
use bmo_review::tool::{NAMESPACE, answer, full_name};
use serde_json::{Value, json};

use crate::owners::checkout;
use crate::screen::scratch;
use crate::units::{PERSON, units};

const SERVICE: &str = "service-test-token";
const JOB: &str = "job-test-token";
const KEY: &str = "key-review";
const PROJECT: &str = "project-a";

/// The bearers the stand-in job service was asked with.
type Bearers = Arc<Mutex<Vec<String>>>;

/// A stand-in job service taking an item under `taken` alone, its address and the bearers it was asked with.
async fn job_service(taken: &'static str) -> (String, Bearers) {
  let bearers = Bearers::default();
  let record = Arc::clone(&bearers);
  let file = move |headers: HeaderMap| async move {
    let bearer = headers
      .get(header::AUTHORIZATION)
      .and_then(|value| value.to_str().ok())
      .unwrap_or_default();

    record.lock().expect("the record is held").push(bearer.to_owned());

    if bearer != format!("Bearer {taken}") {
      return (StatusCode::UNAUTHORIZED, Json(json!({ "code": "unauthorized", "error": "no" })))
        .into_response();
    }

    let item = json!({
      "id": 41, "title": "A look", "brief": "", "state": "open", "queueName": "review", "position": 1,
      "priority": 0, "labels": {}, "approvals": [], "createdAt": 1, "changedAt": 1,
    });

    (StatusCode::CREATED, Json(item)).into_response()
  };
  let routes: Router = Router::new().route("/items", post(file));
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, routes).await });

  (address, bearers)
}

/// A service holding its own key, over one project under `folder`; its address and the project's HEAD.
async fn serve(folder: &Path, account: &str, job: &str) -> (String, String) {
  let head = checkout(&folder.join(PROJECT));
  let settings = format!(
    "[server]\ntoken = '{SERVICE}'\n\n[account]\naddress = '{account}'\ntoken = 'account-test-token'\n\n\
     [job]\naddress = '{job}'\ntoken = '{JOB}'\n\n[[projects]]\nname = '{PROJECT}'\ncheckout = '{}'\n",
    folder.join(PROJECT).display(),
  );

  std::fs::write(folder.join("settings.toml"), settings).expect("the settings are written");

  let settings = Settings::read(folder, Some(HashMap::new())).expect("the settings read");
  let store = Store::open(&folder.join("review.db")).await.expect("the store opens");
  let standing = Standing::keyed(settings, store, Some(KEY)).expect("the service stands");
  let router = router(standing).expect("the routes stand");
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, router).await });

  (address, head)
}

async fn projects(address: &str) -> (u16, usize) {
  let answered = reqwest::Client::new()
    .get(format!("{address}/projects"))
    .bearer_auth(SERVICE)
    .header("Acting-Account", PERSON.to_string())
    .send()
    .await
    .expect("the service answers");
  let status = answered.status().as_u16();
  let page: Value = answered.json().await.unwrap_or(Value::Null);

  (status, page["items"].as_array().map_or(0, Vec::len))
}

/// A review opened and an item filed from it: the filing's status.
async fn filed(address: &str, head: &str) -> u16 {
  let send = |path: String, body: Value| {
    reqwest::Client::new()
      .post(format!("{address}{path}"))
      .bearer_auth(SERVICE)
      .header("Acting-Account", PERSON.to_string())
      .json(&body)
      .send()
  };
  let review: Value = send(
    "/reviews".to_owned(),
    json!({ "projectName": PROJECT, "revision": head, "title": "A look", "authorName": "tester" }),
  )
  .await
  .expect("the service answers")
  .json()
  .await
  .expect("a review");
  let filing = json!({ "title": "A look", "brief": "Read it.", "queueName": "review" });

  send(format!("/reviews/{}/filings", review["id"]), filing)
    .await
    .expect("the service answers")
    .status()
    .as_u16()
}

#[tokio::test]
async fn the_account_service_is_asked_with_the_key_beside_the_token_and_once_without_where_refused() {
  for refuses in [false, true] {
    let folder = scratch(if refuses { "retry-account-refused" } else { "retry-account" });
    let (account, shared) = units().await;
    shared.lock().expect("the record is held").refuses_caller_key = refuses;
    let (address, _head) = serve(&folder, &account, "http://127.0.0.1:1").await;

    assert_eq!(projects(&address).await, (200, 1));

    let asked = shared.lock().expect("the record is held").asked.clone();
    let keys: Vec<Option<&str>> = asked.iter().map(|call| call.caller_key.as_deref()).collect();
    let expected = if refuses { vec![Some(KEY), None] } else { vec![Some(KEY)] };
    assert_eq!(keys, expected, "{asked:?}");
    assert!(asked.iter().all(|call| call.bearer == "Bearer account-test-token"), "{asked:?}");
  }
}

#[tokio::test]
async fn the_job_service_takes_the_key_or_the_token_and_is_asked_no_third_time() {
  let cases = [
    ("retry-job-key", KEY, 201, vec![KEY]),
    ("retry-job-token", JOB, 201, vec![KEY, JOB]),
    ("retry-job-neither", "another", 502, vec![KEY, JOB]),
  ];

  for (name, taken, expected, asked) in cases {
    let folder = scratch(name);
    let (account, _shared) = units().await;
    let (job, bearers) = job_service(taken).await;
    let (address, head) = serve(&folder, &account, &job).await;
    let status = filed(&address, &head).await;

    if expected == 201 {
      assert_eq!(status, 201, "{name}");
    } else {
      assert!(status >= 400, "{name}: {status}");
    }
    let asked: Vec<String> = asked.iter().map(|bearer| format!("Bearer {bearer}")).collect();
    assert_eq!(*bearers.lock().expect("the record is held"), asked, "{name}");
  }
}

#[tokio::test]
async fn the_tool_calls_under_the_agencys_key_and_once_under_the_tokens_where_it_is_refused() {
  for (key, asked) in [
    ("key-agency", vec!["key-agency"]),
    ("key-unknown", vec!["key-unknown", "receiver-token"]),
  ] {
    let folder = scratch(&format!("retry-tool-{key}"));
    let (account, shared) = units().await;
    let (address, _head) = serve(&folder, &account, "http://127.0.0.1:1").await;
    let (receiver, bearers) = receiver_refusing("key-unknown").await;
    let root = folder.join("data");

    std::fs::create_dir_all(root.join("env/identity")).expect("the data root is made");
    std::fs::write(root.join("env/identity/agency.token"), key).expect("the key is written");
    std::fs::write(
      root.join("env/review.toml"),
      format!(
        "[server]\nlisten = '{}'\ntoken = '{SERVICE}'\n\n[receiver]\naddress = '{receiver}'\ntoken = \
         'receiver-token'\n",
        address.trim_start_matches("http://")
      ),
    )
    .expect("the settings are written");

    let handed = json!({
      "protocol": 1, "kind": "call", "entry": full_name("review_projects"), "arguments": {},
      "session": {
        "holderName": "tester", "namespaces": [NAMESPACE], "capabilities": ["room.tools"], "grants": [],
        "variables": { "BMO_DATA_DIR": root.to_string_lossy() }, "createdAt": 1,
      },
    });
    let result = answer(&handed.to_string()).await;

    assert_eq!(result["isError"], json!(false), "{key}: {result}");
    let asked: Vec<String> = asked.iter().map(|bearer| format!("Bearer {bearer}")).collect();
    assert_eq!(*bearers.lock().expect("the record is held"), asked, "{key}");
    let checked = shared.lock().expect("the record is held").asked.clone();
    assert!(
      checked.iter().any(|call| call.body["key"] == key),
      "{key} reached the service: {checked:?}"
    );
  }
}

/// A stand-in receiver answering every holder as the person, and refusing the bearer `refused`.
async fn receiver_refusing(refused: &'static str) -> (String, Bearers) {
  let bearers = Bearers::default();
  let record = Arc::clone(&bearers);
  let acting = move |headers: HeaderMap| async move {
    let bearer = headers
      .get(header::AUTHORIZATION)
      .and_then(|value| value.to_str().ok())
      .unwrap_or_default();

    record.lock().expect("the record is held").push(bearer.to_owned());

    if bearer == format!("Bearer {refused}") {
      return (StatusCode::UNAUTHORIZED, Json(json!({ "code": "unauthorized", "error": "no" })))
        .into_response();
    }

    Json(json!({ "supervisor": "tester", "account": PERSON, "administrator": false })).into_response()
  };
  let routes: Router = Router::new().route("/acting-account", get(acting));
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, routes).await });

  (address, bearers)
}
