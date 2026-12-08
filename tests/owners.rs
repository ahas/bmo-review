//! Whose projects a reader sees through the console (`docs/api.md`, 「The console face」, 「Whose projects a reader
//! sees」): the projects the store's relation checks grant the reader's account, every one where it grants every
//! one, and nothing where no account service answers. The role only opens the screen, and the service token reaches
//! nothing by itself: a call at a route's own path reads within the reach of the account it acts for.

use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use axum::Router;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Json};
use axum::routing::post;
use bmo_review::http::{Standing, router};
use bmo_review::settings::Settings;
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

/// A stand-in account service answering `POST /relations/checks` to its token: each check allowed where `reaches`
/// names the subject's account reaching the object's project. Its address.
pub(crate) async fn account_service(reaches: HashMap<i64, Vec<String>>) -> String {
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
  let routes: Router = Router::new().route("/relations/checks", post(answer));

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
