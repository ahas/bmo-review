//! Whose projects a reader sees through the console (`docs/api.md`, 「The console face」, 「Whose projects a reader
//! sees」): the projects the store's relation checks grant the reader's account, every one where it grants every
//! one, and nothing where no account service answers. The role only opens the screen, and the service token reaches
//! nothing by itself: a call at a route's own path reads within the reach of the account it acts for.

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Json};
use axum::routing::{post, put};
use bmo_review::http::{Standing, router};
use bmo_review::owners::Owners;
use bmo_review::settings::{Peer, Settings};
use bmo_review::store::Store;
use serde_json::{Value, json};

use crate::screen::{build, installed_layer, scratch};

const SERVICE: &str = "service-test-token";
const CONSOLE: &str = "console-test-credential";
/// The token the stand-in account service answers to, as a service's `[account] token` names it.
pub(crate) const ACCOUNT: &str = "account-test-token";
/// The reader's account, as the console names it with the owner key.
const MEMBER: i64 = 7;
/// The account the reviews are opened for at the service's own path, granted every project.
const OPENER: i64 = 8;
/// An account the account service grants no project.
const OUTSIDER: i64 = 9;

/// A checkout of one commit at `folder`, its HEAD's hash. Each git run ends before the next starts.
pub(crate) fn checkout(folder: &Path) -> String {
  std::fs::create_dir_all(folder).expect("the checkout's folder is made");
  std::fs::write(folder.join("README.md"), "A line.\n").expect("the file is written");

  let git = |arguments: &[&str]| {
    let ran = Command::new("git")
      .args(["-c", "user.name=agent-a", "-c", "user.email=agent-a", "-c", "commit.gpgsign=false"])
      .args(arguments)
      .current_dir(folder)
      .env("GIT_CONFIG_GLOBAL", "/dev/null")
      .env("GIT_CONFIG_NOSYSTEM", "1")
      .output()
      .expect("git runs");
    assert!(ran.status.success(), "git {arguments:?}: {}", String::from_utf8_lossy(&ran.stderr));

    String::from_utf8_lossy(&ran.stdout).trim().to_owned()
  };

  git(&["init", "--quiet"]);
  git(&["add", "README.md"]);
  git(&["commit", "--quiet", "-m", "First"]);
  git(&["rev-parse", "HEAD"])
}

/// What the stand-in account service holds of the event stream's relations: whether the platform's own subject
/// views it, how many writes of its owner are still to be refused, and the writes it took.
#[derive(Clone, Default)]
struct Stream {
  views: bool,
  refusals: Arc<Mutex<usize>>,
  written: Arc<Mutex<Vec<Value>>>,
}

/// A stand-in account service answering `POST /relations/checks` to its token: each check allowed where `reaches`
/// names the subject's account reaching the object's project. Its address.
pub(crate) async fn account_service(reaches: HashMap<i64, Vec<String>>) -> String {
  account_service_of(reaches, Stream::default()).await
}

/// The stand-in account service that also answers `POST /relations/check` for the event stream's `viewer` as
/// `stream` holds it, and `PUT /relations` for its `owner`.
async fn account_service_of(reaches: HashMap<i64, Vec<String>>, stream: Stream) -> String {
  let viewing = stream.clone();
  let writing = stream;
  let check_one = move |headers: HeaderMap, body: String| async move {
    let bearer = headers.get(header::AUTHORIZATION).and_then(|value| value.to_str().ok());

    if bearer != Some(&format!("Bearer {ACCOUNT}")) {
      return StatusCode::UNAUTHORIZED.into_response();
    }

    let asked: Value = serde_json::from_str(&body).unwrap_or_default();
    let stream_viewer = asked["subject"] == "system:root"
      && asked["relation"] == "viewer"
      && asked["object"] == "review/stream:events";

    Json(json!({ "allowed": stream_viewer && viewing.views })).into_response()
  };
  let write_one = move |body: String| async move {
    let mut refusals = writing.refusals.lock().expect("the count is held");

    writing
      .written
      .lock()
      .expect("the writes are held")
      .push(serde_json::from_str(&body).unwrap_or_default());

    if *refusals > 0 {
      *refusals -= 1;

      return StatusCode::INTERNAL_SERVER_ERROR;
    }

    StatusCode::NO_CONTENT
  };
  let answer = move |headers: HeaderMap, body: String| async move {
    let bearer = headers.get(header::AUTHORIZATION).and_then(|value| value.to_str().ok());

    if bearer != Some(&format!("Bearer {ACCOUNT}")) {
      return StatusCode::UNAUTHORIZED.into_response();
    }

    let asked: Value = serde_json::from_str(&body).unwrap_or_default();
    let allowed: Vec<bool> = asked["checks"]
      .as_array()
      .map(|checks| {
        checks
          .iter()
          .map(|check| {
            let account = check["subject"]
              .as_str()
              .and_then(|subject| subject.strip_prefix("user:"))
              .and_then(|id| id.parse::<i64>().ok())
              .unwrap_or(-1);
            let project = check["object"]
              .as_str()
              .and_then(|object| object.strip_prefix("agency/repository:"))
              .unwrap_or_default();

            reaches
              .get(&account)
              .is_some_and(|projects| projects.iter().any(|named| named == project))
          })
          .collect()
      })
      .unwrap_or_default();

    Json(json!({ "allowed": allowed })).into_response()
  };
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));
  let routes: Router = Router::new()
    .route("/relations/checks", post(answer))
    .route("/relations/check", post(check_one))
    .route("/relations", put(write_one));

  tokio::spawn(async move { axum::serve(listener, routes).await });

  address
}

/// An address nothing answers at: a port taken and let go.
async fn silent() -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");

  format!("http://{}", listener.local_addr().expect("the port is known"))
}

/// The three projects' checkouts under `folder`, and the console bundle beside them; the HEAD of each by name.
fn stand_projects(folder: &Path) -> HashMap<&'static str, String> {
  build(&folder.join("dist"), &installed_layer());

  ["project-a", "project-b", "project-c"]
    .into_iter()
    .map(|name| (name, checkout(&folder.join(name))))
    .collect()
}

/// A service over the projects under `folder`, asking the account service at `account` (none where empty); its
/// address.
async fn serve(folder: &Path, store: &str, account: &str) -> String {
  let projects: String = ["project-a", "project-b", "project-c"]
    .iter()
    .map(|name| format!("[[projects]]\nname = '{name}'\ncheckout = '{}'\n", folder.join(name).display()))
    .collect();
  let settings = format!(
    "[server]\ntoken = '{SERVICE}'\n\n[account]\naddress = '{account}'\ntoken = '{ACCOUNT}'\n\n\
     [console]\ntoken = '{CONSOLE}'\nfolder = '{dist}'\n\n{projects}",
    dist = folder.join("dist").display(),
  );
  let settings_folder = folder.join(store);

  std::fs::create_dir_all(&settings_folder).expect("the settings folder is made");
  std::fs::write(settings_folder.join("settings.toml"), settings).expect("the settings are written");

  let settings = Settings::read(&settings_folder, Some(HashMap::new())).expect("the settings read");
  let store = Store::open(&settings_folder.join("review.db")).await.expect("the store opens");
  let router =
    router(Standing::new(settings, store).expect("the service stands")).expect("the routes stand");
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, router).await });

  address
}

/// A GET of `path` through the console, by `role` with `account` as the owner key: its status and its body.
async fn read(address: &str, path: &str, role: &str, account: i64) -> (u16, Value) {
  let answered = reqwest::Client::new()
    .get(format!("{address}/screen{path}"))
    .bearer_auth(CONSOLE)
    .header("Owner-Role", role)
    .header("Owner-Key", account.to_string())
    .header(header::ACCEPT, "application/json")
    .send()
    .await
    .expect("the service answers");
  let status = answered.status().as_u16();

  (status, answered.json().await.unwrap_or(Value::Null))
}

/// The names of a page's items under `key`.
fn names(page: &Value, key: &str) -> Vec<String> {
  page["items"]
    .as_array()
    .expect("a page")
    .iter()
    .map(|item| item[key].as_str().expect("a name").to_owned())
    .collect()
}

/// A GET of `path` at the service's own path with the service token, naming `account` in the acting-account header
/// where one is given: its status and its body.
async fn read_own(address: &str, path: &str, account: Option<i64>) -> (u16, Value) {
  let mut request = reqwest::Client::new()
    .get(format!("{address}{path}"))
    .bearer_auth(SERVICE)
    .header(header::ACCEPT, "application/json");
  if let Some(account) = account {
    request = request.header("Acting-Account", account.to_string());
  }
  let answered = request.send().await.expect("the service answers");
  let status = answered.status().as_u16();

  (status, answered.json().await.unwrap_or(Value::Null))
}

/// A review opened at the service's own path for the opener's account, on `project` at `revision`: its id.
async fn open_review(address: &str, project: &str, revision: &str) -> i64 {
  let answered = reqwest::Client::new()
    .post(format!("{address}/reviews"))
    .bearer_auth(SERVICE)
    .header("Acting-Account", OPENER.to_string())
    .json(
      &json!({ "projectName": project, "revision": revision, "title": "A look", "authorName": "agent-a" }),
    )
    .send()
    .await
    .expect("the service answers");
  assert_eq!(answered.status().as_u16(), 201);

  answered.json::<Value>().await.expect("the review")["id"].as_i64().expect("its id")
}

#[tokio::test]
async fn a_reader_reads_only_the_projects_the_store_grants_them() {
  let folder = scratch("owners-member");
  let heads = stand_projects(&folder);
  let mut reaches = HashMap::new();
  reaches.insert(MEMBER, vec!["project-a".to_owned()]);
  reaches.insert(OPENER, vec!["project-a".to_owned(), "project-b".to_owned()]);
  let address = serve(&folder, "service", &account_service(reaches).await).await;
  let theirs = open_review(&address, "project-a", &heads["project-a"]).await;
  let others = open_review(&address, "project-b", &heads["project-b"]).await;

  let (status, projects) = read(&address, "/projects", "member", MEMBER).await;
  assert_eq!(status, 200, "{projects}");
  assert_eq!(names(&projects, "name"), ["project-a"]);
  assert_eq!(read(&address, "/projects/project-a/tree", "member", MEMBER).await.0, 200);

  for path in [
    "/projects/project-b/tree".to_owned(),
    "/projects/project-b/commits".to_owned(),
    "/projects/project-c/tree".to_owned(),
    format!("/reviews/{others}"),
  ] {
    let (status, refused) = read(&address, &path, "member", MEMBER).await;
    assert_eq!((status, refused["code"].as_str()), (404, Some("not-found")), "{path}");
  }

  let (_, reviews) = read(&address, "/reviews", "member", MEMBER).await;
  let ids: Vec<i64> = reviews["items"]
    .as_array()
    .expect("a page")
    .iter()
    .filter_map(|r| r["id"].as_i64())
    .collect();
  assert_eq!(ids, [theirs]);

  let (_, events) = read(&address, "/events", "member", MEMBER).await;
  let projects_heard: Vec<&str> = events["items"]
    .as_array()
    .expect("a page")
    .iter()
    .filter_map(|e| e["data"]["projectName"].as_str())
    .collect();
  assert_eq!(projects_heard, ["project-a"]);

  // The role only opens the screen; it is no reach of its own, so an administrator-role reader of the same
  // account sees only what that account is granted.
  let (status, granted) = read(&address, "/projects", "administrator", MEMBER).await;
  assert_eq!(status, 200, "{granted}");
  assert_eq!(names(&granted, "name"), ["project-a"]);
}

#[tokio::test]
async fn a_reader_sees_every_project_where_the_store_grants_every_one() {
  let folder = scratch("owners-all");
  stand_projects(&folder);
  let mut reaches = HashMap::new();
  reaches.insert(MEMBER, vec!["project-a".to_owned(), "project-b".to_owned(), "project-c".to_owned()]);
  let address = serve(&folder, "service", &account_service(reaches).await).await;

  let (status, projects) = read(&address, "/projects", "member", MEMBER).await;
  assert_eq!(status, 200, "{projects}");
  assert_eq!(names(&projects, "name"), ["project-a", "project-b", "project-c"]);
}

#[tokio::test]
async fn a_reader_sees_nothing_without_an_account_service_that_answers() {
  let folder = scratch("owners-none");
  stand_projects(&folder);
  let unanswered = serve(&folder, "unanswered", &silent().await).await;
  let unnamed = serve(&folder, "unnamed", "").await;

  for path in ["/projects", "/projects/project-a/tree"] {
    let (status, refused) = read(&unanswered, path, "member", MEMBER).await;
    assert_eq!((status, refused["code"].as_str()), (502, Some("upstream-failed")), "{path}");
  }

  let (status, projects) = read(&unnamed, "/projects", "member", MEMBER).await;
  assert_eq!(status, 200, "{projects}");
  assert!(names(&projects, "name").is_empty());
}

#[tokio::test]
async fn the_service_token_reaches_nothing_by_itself() {
  let folder = scratch("owners-own-path");
  let heads = stand_projects(&folder);
  let mut reaches = HashMap::new();
  reaches.insert(MEMBER, vec!["project-a".to_owned()]);
  reaches.insert(OPENER, vec!["project-a".to_owned(), "project-b".to_owned()]);
  let address = serve(&folder, "service", &account_service(reaches).await).await;
  let review = open_review(&address, "project-b", &heads["project-b"]).await;

  // Naming no account, or one that is no account's id, reaches no project, review or event.
  for account in [None, Some(-1)] {
    let (status, projects) = read_own(&address, "/projects", account).await;
    assert_eq!(status, 200, "{projects}");
    assert!(names(&projects, "name").is_empty(), "{account:?}: {projects}");

    let (status, refused) = read_own(&address, &format!("/reviews/{review}"), account).await;
    assert_eq!((status, refused["code"].as_str()), (404, Some("not-found")), "{account:?}");

    let (_, reviews) = read_own(&address, "/reviews", account).await;
    assert_eq!(reviews["items"].as_array().map(Vec::len), Some(0), "{account:?}: {reviews}");

    let (_, events) = read_own(&address, "/events", account).await;
    assert_eq!(events["items"].as_array().map(Vec::len), Some(0), "{account:?}: {events}");
  }

  // An account named reads within the reach the store grants it.
  let (_, projects) = read_own(&address, "/projects", Some(MEMBER)).await;
  assert_eq!(names(&projects, "name"), ["project-a"]);
  assert_eq!(read_own(&address, &format!("/reviews/{review}"), Some(MEMBER)).await.0, 404);
  assert_eq!(read_own(&address, &format!("/reviews/{review}"), Some(OPENER)).await.0, 200);
}

/// A GET of `/screen/events` as the console itself reads it: the console credential alone, naming no account, with
/// `role` as the owner role where one is given.
async fn read_events_itself(address: &str, role: Option<&str>) -> (u16, Value) {
  let mut request = reqwest::Client::new()
    .get(format!("{address}/screen/events"))
    .bearer_auth(CONSOLE)
    .header(header::ACCEPT, "application/json");
  if let Some(role) = role {
    request = request.header("Owner-Role", role);
  }
  let answered = request.send().await.expect("the service answers");
  let status = answered.status().as_u16();

  (status, answered.json().await.unwrap_or(Value::Null))
}

/// The project each event of a page is of.
fn projects_heard(events: &Value) -> Vec<&str> {
  events["items"]
    .as_array()
    .expect("a page")
    .iter()
    .filter_map(|event| event["data"]["projectName"].as_str())
    .collect()
}

#[tokio::test]
async fn the_console_hears_every_event_where_the_platform_subject_views_the_stream() {
  let folder = scratch("owners-stream-granted");
  let heads = stand_projects(&folder);
  let mut reaches = HashMap::new();
  reaches.insert(MEMBER, vec!["project-a".to_owned()]);
  reaches.insert(OPENER, vec!["project-a".to_owned(), "project-b".to_owned()]);
  let stream = Stream {
    views: true,
    ..Stream::default()
  };
  let address = serve(&folder, "service", &account_service_of(reaches, stream).await).await;
  open_review(&address, "project-a", &heads["project-a"]).await;
  open_review(&address, "project-b", &heads["project-b"]).await;

  // A role the call names is no part of it: the same answer with and without one.
  for role in [None, Some("administrator"), Some("guest")] {
    let (status, events) = read_events_itself(&address, role).await;
    assert_eq!(status, 200, "{role:?}: {events}");
    assert_eq!(projects_heard(&events), ["project-a", "project-b"], "{role:?}");
  }

  // A reader the console names by an owner key still hears only the projects their account is granted.
  let (_, events) = read(&address, "/events", "member", MEMBER).await;
  assert_eq!(projects_heard(&events), ["project-a"]);

  // The stream itself is heard whole, the kept events first.
  let mut live = reqwest::Client::new()
    .get(format!("{address}/screen/events"))
    .bearer_auth(CONSOLE)
    .send()
    .await
    .expect("the service answers");
  assert_eq!(live.status().as_u16(), 200);

  let mut heard = String::new();
  while heard.matches("event: review.created").count() < 2 {
    let chunk = live.chunk().await.expect("the stream reads").expect("the stream goes on");
    heard.push_str(&String::from_utf8_lossy(&chunk));
  }
  assert!(heard.contains("project-a") && heard.contains("project-b"), "{heard}");
}

#[tokio::test]
async fn a_keyed_read_of_the_stream_needs_a_relation_of_the_key_and_no_role() {
  let folder = scratch("owners-stream-keyed");
  let heads = stand_projects(&folder);
  let mut reaches = HashMap::new();
  reaches.insert(MEMBER, vec!["project-a".to_owned()]);
  reaches.insert(OPENER, vec!["project-a".to_owned(), "project-b".to_owned()]);
  let address = serve(&folder, "service", &account_service(reaches).await).await;
  open_review(&address, "project-a", &heads["project-a"]).await;
  open_review(&address, "project-b", &heads["project-b"]).await;

  // The key's own relation opens the stream, narrowed to the projects it holds, whatever role the call names.
  for role in ["member", "administrator", "guest"] {
    let (status, events) = read(&address, "/events", role, MEMBER).await;
    assert_eq!(status, 200, "{role}: {events}");
    assert_eq!(projects_heard(&events), ["project-a"], "{role}");
  }

  // A key holding no relation is refused, whatever role the call names, on a page and on the stream.
  for role in ["member", "administrator"] {
    let (status, refused) = read(&address, "/events", role, OUTSIDER).await;
    assert_eq!((status, refused["code"].as_str()), (403, Some("forbidden")), "{role}");
  }
  let live = reqwest::Client::new()
    .get(format!("{address}/screen/events"))
    .bearer_auth(CONSOLE)
    .header("Owner-Role", "administrator")
    .header("Owner-Key", OUTSIDER.to_string())
    .send()
    .await
    .expect("the service answers");
  assert_eq!(live.status().as_u16(), 403);
}

#[tokio::test]
async fn the_console_hears_nothing_where_the_account_service_does_not_grant_the_stream() {
  let folder = scratch("owners-stream-refused");
  let heads = stand_projects(&folder);
  let mut reaches = HashMap::new();
  reaches.insert(OPENER, vec!["project-a".to_owned()]);
  let granted = Stream::default();
  let ungranted = serve(&folder, "ungranted", &account_service_of(reaches.clone(), granted).await).await;
  let unanswered = serve(&folder, "unanswered", &silent().await).await;
  let unnamed = serve(&folder, "unnamed", "").await;

  open_review(&ungranted, "project-a", &heads["project-a"]).await;

  // The administrator role grants nothing: only the relation does.
  for (address, role) in [
    (&ungranted, None),
    (&ungranted, Some("administrator")),
    (&unanswered, Some("administrator")),
    (&unnamed, None),
  ] {
    let (status, refused) = read_events_itself(address, role).await;
    assert_eq!((status, refused["code"].as_str()), (403, Some("forbidden")), "{role:?}");
  }

  // Any other route under the prefix is still held to the screen's role and owner key.
  let answered = reqwest::Client::new()
    .get(format!("{ungranted}/screen/projects"))
    .bearer_auth(CONSOLE)
    .header("Owner-Role", "administrator")
    .send()
    .await
    .expect("the service answers");
  assert_eq!(answered.status().as_u16(), 403);

  // A call without the console credential is refused as ever.
  let answered = reqwest::Client::new()
    .get(format!("{ungranted}/screen/events"))
    .send()
    .await
    .expect("the service answers");
  assert_eq!(answered.status().as_u16(), 401);
}

#[tokio::test]
async fn the_service_writes_the_platform_subject_as_owner_of_its_stream_until_it_is_taken() {
  let stream = Stream {
    refusals: Arc::new(Mutex::new(1)),
    ..Stream::default()
  };
  let address = account_service_of(HashMap::new(), stream.clone()).await;
  let owners = Owners::new(
    &Peer {
      address,
      token: ACCOUNT.to_owned(),
    },
    &[],
  )
  .expect("the owners stand");

  owners.own_stream(Duration::ZERO).await;

  let written = stream.written.lock().expect("the writes are held").clone();
  let owned = json!({ "subject": "system:root", "relation": "owner", "object": "review/stream:events" });
  assert_eq!(written, [owned.clone(), owned]);
}
