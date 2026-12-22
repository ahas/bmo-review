//! A call under a unit's own key (`docs/api.md`, 「Who calls」): the account service's word on the key, the person
//! it acts for and what the service's own design gives it, over the stand-in answering from that design. The
//! service token and the console credential stand as they did.

use std::path::Path;

use serde_json::{Value, json};

use crate::support::{ACCOUNT, CONSOLE, SERVICE, build, checkout, get, installed_layer, scratch, stand};
use crate::units::{PERSON, Shared, units};

const PROJECT: &str = "project-a";

/// A service over one project's checkout under `folder`, asking the stand-in; its address and HEAD.
async fn serve(folder: &Path, account: &str) -> (String, String) {
  build(&folder.join("dist"), &installed_layer());
  let head = checkout(&folder.join(PROJECT));
  let settings = format!(
    "[server]\ntoken = '{SERVICE}'\n\n[account]\naddress = '{account}'\ntoken = '{ACCOUNT}'\n\n\
     [console]\ntoken = '{CONSOLE}'\nfolder = '{}'\n\n[[projects]]\nname = '{PROJECT}'\ncheckout = '{}'\n",
    folder.join("dist").display(),
    folder.join(PROJECT).display(),
  );

  (stand(folder, &settings, None).await, head)
}

async fn served(name: &str) -> (String, String, Shared) {
  let folder = scratch(name);
  let (account, shared) = units().await;
  let (address, head) = serve(&folder, &account).await;

  (address, head, shared)
}

fn items(page: &Value) -> usize {
  page["items"].as_array().map_or(0, Vec::len)
}

#[tokio::test]
async fn a_unit_with_its_line_reads_and_writes_for_the_person_it_names() {
  let (address, head, _shared) = served("keys-person").await;
  let person = PERSON.to_string();

  for (key, header) in [("key-web", "Owner-Key"), ("key-agency", "Acting-Account")] {
    let (status, page) = get(&format!("{address}/projects"), key, &[(header, &person)]).await;
    assert_eq!((status, items(&page)), (200, 1), "{key}: {page}");

    let opened = reqwest::Client::new()
      .post(format!("{address}/reviews"))
      .bearer_auth(key)
      .header("Acting-Account", &person)
      .json(&json!({ "projectName": PROJECT, "revision": head, "title": "A look", "authorName": "tester" }))
      .send()
      .await
      .expect("the service answers");
    assert_eq!(opened.status().as_u16(), 201, "{key}");
  }

  // What the person reaches is still judged on each repository.
  let (status, page) = get(&format!("{address}/projects"), "key-web", &[("Acting-Account", "9")]).await;
  assert_eq!((status, items(&page)), (200, 0), "{page}");
}

#[tokio::test]
async fn a_key_with_no_line_naming_no_one_or_unknown_is_refused() {
  let (address, _head, _shared) = served("keys-refused").await;
  let person = PERSON.to_string();
  let named = [("Acting-Account", person.as_str())];

  // A unit that may act for people and holds no line of its own is refused as one that holds nothing.
  for key in ["key-acting", "key-other", "key-testbed", "key-unknown"] {
    let (status, refusal) = get(&format!("{address}/projects"), key, &named).await;
    assert_eq!((status, refusal["code"].as_str()), (403, Some("forbidden")), "{key}: {refusal}");
  }
  for key in ["key-web", "key-agency"] {
    assert_eq!(get(&format!("{address}/projects"), key, &[]).await.0, 403, "{key} names no one");
    assert_eq!(
      get(&format!("{address}/reviews"), key, &[("Acting-Account", "everyone")]).await.0,
      403,
      "{key}"
    );
  }
  assert_eq!(get(&format!("{address}/projects"), "", &named).await.0, 401);
}

#[tokio::test]
async fn health_and_the_stream_read_for_no_one_open_to_the_units_holding_their_lines() {
  let (address, _head, _shared) = served("keys-lines").await;

  for (key, expected) in [("key-testbed", 200), ("key-web", 403), (SERVICE, 200)] {
    assert_eq!(get(&format!("{address}/health"), key, &[]).await.0, expected, "{key}");
  }
  for (key, expected) in [("key-web", 200), ("key-agency", 403)] {
    let (status, page) = get(&format!("{address}/events"), key, &[]).await;
    assert_eq!(status, expected, "{key}: {page}");
  }
}

#[tokio::test]
async fn under_the_screens_prefix_only_the_consoles_key_is_let_in() {
  let (address, _head, _shared) = served("keys-screen").await;
  let person = PERSON.to_string();
  let signed_in = [("Owner-Role", "member"), ("Owner-Key", person.as_str())];

  let (status, page) = get(&format!("{address}/screen/projects"), "key-web", &signed_in).await;
  assert_eq!((status, items(&page)), (200, 1), "{page}");
  assert_eq!(get(&format!("{address}/screen/projects"), "key-agency", &signed_in).await.0, 403);
  assert_eq!(
    get(&format!("{address}/screen/projects"), "key-web", &[("Owner-Role", "member")])
      .await
      .0,
    403
  );
  assert_eq!(
    get(&format!("{address}/screen/events"), "key-web", &[("Owner-Role", "member")]).await.0,
    200
  );
  assert_eq!(get(&format!("{address}/screen/projects"), CONSOLE, &signed_in).await.0, 200);
  assert_eq!(get(&format!("{address}/screen/projects"), SERVICE, &signed_in).await.0, 401);
}

#[tokio::test]
async fn a_key_is_refused_where_the_account_service_answers_no_check() {
  let (address, _head, shared) = served("keys-down").await;
  shared.lock().expect("the record is held").down = true;

  let (status, refusal) = get(&format!("{address}/health"), "key-testbed", &[]).await;
  assert_eq!((status, refusal["code"].as_str()), (502, Some("upstream-failed")));
  assert_eq!(get(&format!("{address}/health"), SERVICE, &[]).await.0, 200);
}
