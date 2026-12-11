//! What the store holds and git answers is read as it stands or refused with what is wrong, never read as another
//! value: a review whose state does not read, an event whose data is no JSON, and a checkout git cannot be run in.

use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use axum::http::header;
use bmo_review::http::{Standing, router};
use bmo_review::settings::Settings;
use bmo_review::store::Store;
use serde_json::Value;

use crate::owners::{ACCOUNT, account_service, checkout};
use crate::screen::{build, installed_layer, scratch};

const SERVICE: &str = "service-test-token";
const CONSOLE: &str = "console-test-credential";
const MEMBER: i64 = 7;

/// A service over the checkouts `project-a` and `project-b` under `folder`, the reader granted both, with `seed`
/// run on the store before it serves: its address.
async fn serve(folder: &Path, seed: &[&str]) -> String {
  build(&folder.join("dist"), &installed_layer());
  checkout(&folder.join("project-a"));
  checkout(&folder.join("project-b"));

  let reaches = HashMap::from([(MEMBER, vec!["project-a".to_owned(), "project-b".to_owned()])]);
  let account = account_service(reaches).await;
  let settings = format!(
    "[server]\ntoken = '{SERVICE}'\n\n[account]\naddress = '{account}'\ntoken = '{ACCOUNT}'\n\n\
     [console]\ntoken = '{CONSOLE}'\nfolder = '{dist}'\n\n[[projects]]\nname = 'project-a'\ncheckout = '{checkout}'\n\n\
     [[projects]]\nname = 'project-b'\ncheckout = '{other}'\n",
    dist = folder.join("dist").display(),
    checkout = folder.join("project-a").display(),
    other = folder.join("project-b").display(),
  );
  let settings_folder = folder.join("service");

  std::fs::create_dir_all(&settings_folder).expect("the settings folder is made");
  std::fs::write(settings_folder.join("settings.toml"), settings).expect("the settings are written");

  let settings = Settings::read(&settings_folder, Some(HashMap::new())).expect("the settings read");
  let store = Store::open(&settings_folder.join("review.db")).await.expect("the store opens");

  for statement in seed {
    sqlx::query(statement).execute(store.pool()).await.expect("the row is seeded");
  }

  let router =
    router(Standing::new(settings, store).expect("the service stands")).expect("the routes stand");
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, router).await });

  address
}

/// A GET of `path` through the console as the member: its status and its body.
async fn read(address: &str, path: &str) -> (u16, Value) {
  let answered = reqwest::Client::new()
    .get(format!("{address}/screen{path}"))
    .bearer_auth(CONSOLE)
    .header("Owner-Role", "member")
    .header("Owner-Key", MEMBER.to_string())
    .header(header::ACCEPT, "application/json")
    .send()
    .await
    .expect("the service answers");
  let status = answered.status().as_u16();

  (status, answered.json().await.unwrap_or(Value::Null))
}

const REVIEW: &str = "INSERT INTO reviews (id, project_name, revision, title, state, author_name, created_at, \
                      changed_at) VALUES (1, 'project-a', 'abc1234', 'A look', '";

#[tokio::test]
async fn a_review_whose_stored_state_is_none_of_the_states_is_refused_not_read_as_open() {
  let folder = scratch("records-state");
  let address = serve(&folder, &[&format!("{REVIEW}stale', 'agent-a', 1, 1)")]).await;

  let (status, refused) = read(&address, "/reviews/1").await;
  assert_eq!((status, refused["code"].as_str()), (500, Some("failed")), "{refused}");
  let said = refused["error"].as_str().unwrap_or_default();
  assert!(said.contains("reviews.state") && said.contains("stale"), "{said}");
}

#[tokio::test]
async fn an_event_whose_stored_data_is_no_json_is_refused_not_read_as_an_empty_object() {
  let folder = scratch("records-event");
  let address = serve(
    &folder,
    &[
      &format!("{REVIEW}open', 'agent-a', 1, 1)"),
      "INSERT INTO events (id, kind, review_id, at, data) VALUES (1, 'review.created', 1, 1, 'not json')",
    ],
  )
  .await;

  let (status, refused) = read(&address, "/events").await;
  assert_eq!((status, refused["code"].as_str()), (500, Some("failed")), "{refused}");
  let said = refused["error"].as_str().unwrap_or_default();
  assert!(said.contains("events.data") && said.contains("not json"), "{said}");
}

#[tokio::test]
async fn a_checkout_git_cannot_be_run_in_is_listed_with_its_own_error_and_the_others_stand() {
  let folder = scratch("records-git");
  let address = serve(&folder, &[]).await;
  let checkout = folder.join("project-a");
  let (status, listed) = read(&address, "/projects").await;
  assert_eq!(status, 200, "{listed}");
  assert_eq!(listed["items"][0]["state"], "ready");
  assert!(listed["items"][0]["error"].is_null(), "{listed}");

  std::fs::set_permissions(&checkout, std::fs::Permissions::from_mode(0o000))
    .expect("the folder is locked");
  let (status, listed) = read(&address, "/projects").await;
  let (opened, refused) = read(&address, "/projects/project-a/tree").await;
  std::fs::set_permissions(&checkout, std::fs::Permissions::from_mode(0o755))
    .expect("the folder is opened");

  assert_eq!(status, 200, "{listed}");
  assert_eq!(listed["items"][0]["name"], "project-a");
  assert_eq!(listed["items"][0]["state"], "git-failed", "{listed}");
  let said = listed["items"][0]["error"].as_str().unwrap_or_default();
  assert!(said.contains("git rev-parse could not be run"), "{said}");
  assert_eq!(listed["items"][1]["name"], "project-b");
  assert_eq!(listed["items"][1]["state"], "ready", "{listed}");
  assert!(listed["items"][1]["error"].is_null(), "{listed}");
  assert_eq!((opened, refused["code"].as_str()), (500, Some("failed")), "{refused}");
  assert!(
    refused["error"].as_str().unwrap_or_default().contains("git rev-parse could not be run"),
    "{refused}"
  );
}
