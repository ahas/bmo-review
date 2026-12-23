//! The service's designed relations (`relations.toml`, `docs/api.md`, 「Who calls」): their shape, and their
//! declaration under the service's key, made again while the account service does not answer.

use std::time::Duration;

use bmo_review::designed::{NAMESPACE, declare, key_under, lines};
use bmo_review::owners::Owners;
use bmo_review::settings::Peer;
use serde_json::json;

use crate::support::{ACCOUNT, scratch};
use crate::units::units;

fn owners(address: &str, key: Option<&str>) -> Owners {
  let peer = Peer {
    address: address.to_owned(),
    token: ACCOUNT.to_owned(),
  };

  Owners::new(&peer, &[]).expect("the owners stand").keyed(key)
}

#[test]
fn every_line_stands_on_the_services_own_namespace_and_says_why() {
  let lines = lines().expect("relations.toml reads");

  assert!(!lines.is_empty());
  for line in &lines {
    // What it asks on another's object the account service judges (bmo-app-sdk's docs/attach.md).
    if !line.object.starts_with("review/") {
      assert_eq!(line.subject, "service:review", "{}", line.object);
      continue;
    }
    assert!(line.object.starts_with(&format!("{NAMESPACE}/")), "{}", line.object);
    assert!(!line.why.trim().is_empty(), "{} {}", line.subject, line.object);
    assert_eq!(
      line.relation == "act_for",
      line.object.ends_with("/user:*"),
      "{} {}",
      line.subject,
      line.object
    );
  }
}

#[tokio::test]
async fn the_whole_list_is_declared_under_the_key_until_it_is_taken() {
  let (address, shared) = units().await;
  shared.lock().expect("the record is held").declarations.extend([503, 500]);

  declare(&owners(&address, Some("key-review")), Duration::ZERO).await.expect("declared");

  let asked = shared.lock().expect("the record is held").asked.clone();
  assert_eq!(asked.len(), 3, "{asked:?}");
  for call in &asked {
    assert_eq!((call.method.as_str(), call.path.as_str()), ("PUT", "/relations/designed"));
    assert_eq!(call.bearer, format!("Bearer {ACCOUNT}"));
    assert_eq!(call.caller_key.as_deref(), Some("key-review"));
  }
  let declared: Vec<_> = lines()
    .expect("relations.toml reads")
    .into_iter()
    .map(|line| json!({ "subject": line.subject, "relation": line.relation, "object": line.object, "why": line.why }))
    .collect();
  assert_eq!(asked[2].body, json!({ "relations": declared }));
}

#[tokio::test]
async fn a_refused_declaration_is_not_made_again_and_none_is_made_without_a_key() {
  let (address, shared) = units().await;
  shared.lock().expect("the record is held").declarations.push_back(400);

  assert!(declare(&owners(&address, Some("key-review")), Duration::ZERO).await.is_err());
  assert!(declare(&owners(&address, None), Duration::ZERO).await.is_err());
  assert_eq!(shared.lock().expect("the record is held").asked.len(), 1);
}

#[test]
fn the_key_is_read_from_the_data_roots_identity_folder() {
  let root = scratch("identity");

  assert!(key_under(&root, NAMESPACE).is_err());
  std::fs::create_dir_all(root.join("env/identity")).expect("the folder is made");
  std::fs::write(root.join("env/identity/review.token"), "key-review\n").expect("the key is written");
  assert_eq!(key_under(&root, NAMESPACE).expect("read"), "key-review");
}
