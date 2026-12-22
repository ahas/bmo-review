//! The console face as the service serves it (`docs/api.md`, 「The console face」): the manifest read through
//! bmo-ui's own reading of the contract on the release the client vendors, which credential each of the service's
//! routes takes, no face where no bundle is built, and the reach the testbed's console probe asks by. The face's
//! own rules are bmo-console-face's tests'.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bmo_console_face::read_manifest;
use bmo_review::settings::Settings;
use serde_json::{Value, json};

use crate::support::{CLIENT, CONSOLE, SERVICE, build, get, installed_layer, scratch, stand};

/// The bmo-ui release file the client vendors, as its package manifest names it.
fn vendored_release() -> PathBuf {
  let manifest: Value = serde_json::from_slice(
    &std::fs::read(Path::new(CLIENT).join("package.json")).expect("the manifest reads"),
  )
  .expect("JSON");
  let taken = manifest["devDependencies"]["bmo-ui"].as_str().expect("bmo-ui is a dependency");

  Path::new(CLIENT).join(taken.strip_prefix("file:").expect("bmo-ui is taken as a file"))
}

// A service standing on `scratch` with `folder` as its bundle's folder: its address.
async fn serve(scratch: &Path, folder: &Path) -> String {
  let settings = format!(
    "[server]\ntoken = '{SERVICE}'\n\n[console]\ntoken = '{CONSOLE}'\nfolder = '{}'\n",
    folder.display()
  );

  stand(scratch, &settings, None).await
}

// The status of a GET of `path` under `bearer`, with `Owner-Role: role` and an owner key where a role is given.
async fn status(address: &str, path: &str, bearer: &str, role: Option<&str>) -> u16 {
  let headers: Vec<(&str, &str)> =
    role.iter().flat_map(|role| [("Owner-Role", *role), ("Owner-Key", "7")]).collect();

  get(&format!("{address}{path}"), bearer, &headers).await.0
}

#[tokio::test]
async fn the_served_manifest_is_read_by_the_contract_on_the_vendored_release() {
  let folder = scratch("contract");
  let layer = installed_layer();
  build(&folder.join("dist"), &layer);
  let address = serve(&folder, &folder.join("dist")).await;

  let (status, served) = get(&format!("{address}/console-manifest"), CONSOLE, &[]).await;
  assert_eq!(status, 200, "{served}");
  let read = read_manifest(&served, &vendored_release()).unwrap_or_else(|why| panic!("{why}"));

  assert_eq!(read["layer"], layer.as_str());
  assert_eq!(read["name"], "code");
  assert_eq!(read["screenPath"], "/code");
  assert_eq!(read["serviceName"], "review");
  assert_eq!(read["apiPrefix"], "/screen");
  assert_eq!(read["role"], "member");
  assert_eq!(read["sidebarSection"], "application");
  assert_eq!(read["ownerKey"], true);
  assert_eq!(read["events"], true);
}

#[tokio::test]
async fn each_route_takes_its_own_credential() {
  let folder = scratch("credentials");
  build(&folder.join("dist"), &installed_layer());
  let address = serve(&folder, &folder.join("dist")).await;

  // A route at its own path: the service token alone.
  assert_eq!(status(&address, "/health", SERVICE, None).await, 200);
  assert_eq!(status(&address, "/health", CONSOLE, Some("member")).await, 401);

  // The same route under the console's prefix: the console credential alone, and a role that opens the screen.
  assert_eq!(status(&address, "/screen/health", CONSOLE, Some("member")).await, 200);
  assert_eq!(status(&address, "/screen/health", CONSOLE, Some("administrator")).await, 200);
  assert_eq!(status(&address, "/screen/health", CONSOLE, None).await, 403);
  assert_eq!(status(&address, "/screen/health", SERVICE, Some("member")).await, 401);

  // The face: the console credential alone.
  assert_eq!(status(&address, "/console-manifest", SERVICE, None).await, 401);
}

#[tokio::test]
async fn no_face_stands_where_no_bundle_is_built() {
  let folder = scratch("none");
  let address = serve(&folder, &folder.join("absent")).await;

  assert_eq!(status(&address, "/console-manifest", CONSOLE, None).await, 404);
  assert_eq!(status(&address, "/screen/health", CONSOLE, Some("member")).await, 404);
  assert_eq!(status(&address, "/health", SERVICE, None).await, 200);
}

#[test]
fn the_reach_names_the_address_and_both_credentials() {
  let folder = scratch("reach");
  let environment = HashMap::from([
    ("BMO_REVIEW_SERVER__LISTEN".to_owned(), "127.0.0.1:4711".to_owned()),
    ("BMO_REVIEW_SERVER__TOKEN".to_owned(), SERVICE.to_owned()),
    ("BMO_REVIEW_CONSOLE__TOKEN".to_owned(), CONSOLE.to_owned()),
  ]);
  let settings = Settings::read(&folder, Some(environment)).expect("the settings read");

  assert_eq!(
    bmo_review::console::reach(&settings),
    json!({ "address": "http://127.0.0.1:4711", "consoleToken": CONSOLE, "token": SERVICE })
  );
}
