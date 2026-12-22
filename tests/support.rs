//! What the tests stand the service on: a scratch folder, a checkout, a built bundle, a router on a port of its own
//! and a read with headers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use axum::Router;
use bmo_review::http::{Standing, router};
use bmo_review::settings::Settings;
use bmo_review::store::Store;
use serde_json::{Value, json};

pub(crate) const SERVICE: &str = "service-test-token";
pub(crate) const CONSOLE: &str = "console-test-credential";
/// The token the stand-in account service answers to, as a service's `[account] token` names it.
pub(crate) const ACCOUNT: &str = "account-test-token";

/// The client's folder.
pub(crate) const CLIENT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/client");

pub(crate) fn scratch(name: &str) -> PathBuf {
  let folder = std::env::temp_dir().join(format!("bmo-review-test-{}-{name}", std::process::id()));
  let _ = std::fs::remove_dir_all(&folder);
  std::fs::create_dir_all(&folder).expect("the scratch folder is made");

  folder
}

/// A bundle as bmo-ui's bundle build writes one, built on `layer`.
pub(crate) fn build(folder: &Path, layer: &str) {
  std::fs::create_dir_all(folder.join("chunks")).expect("the bundle's folders are made");
  std::fs::write(folder.join("review.js"), "export default { routes: [] };")
    .expect("the module is written");
  std::fs::write(folder.join("review.css"), ".code-review-lines {}").expect("the sheet is written");
  std::fs::write(folder.join("chunks/code-a1.js"), "export const page = 1;").expect("the chunk is written");
  std::fs::write(
    folder.join("words.json"),
    json!({ "en": { "code": { "title": { "screen": "Code" } } } }).to_string(),
  )
  .expect("the words are written");
  std::fs::write(folder.join("layer.json"), json!({ "layer": layer }).to_string())
    .expect("the layer is written");
}

/// The release of bmo-ui the client has installed, as its own layer file names it.
pub(crate) fn installed_layer() -> String {
  let path = Path::new(CLIENT).join("node_modules/bmo-ui/shared/layer.json");
  let file: Value =
    serde_json::from_slice(&std::fs::read(path).expect("the client's packages are installed"))
      .expect("JSON");

  file["layer"].as_str().expect("the layer's version").to_owned()
}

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

/// `router` served on a port of its own until its runtime ends: its address.
pub(crate) async fn listen(router: Router) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, router).await });

  address
}

/// The service standing on `folder` with `settings` as its settings file and `key` as its own: its address.
pub(crate) async fn stand(folder: &Path, settings: &str, key: Option<&str>) -> String {
  std::fs::create_dir_all(folder).expect("the settings folder is made");
  std::fs::write(folder.join("settings.toml"), settings).expect("the settings are written");

  let settings = Settings::read(folder, Some(HashMap::new())).expect("the settings read");
  let store = Store::open(&folder.join("review.db")).await.expect("the store opens");
  let standing = Standing::keyed(settings, store, key).expect("the service stands");

  listen(router(standing).expect("the routes stand")).await
}

/// A GET of `url` under `bearer` with `headers`: its status and its body, null where the body is no JSON.
pub(crate) async fn get(url: &str, bearer: &str, headers: &[(&str, &str)]) -> (u16, Value) {
  let mut request =
    reqwest::Client::new().get(url).bearer_auth(bearer).header("accept", "application/json");
  for (name, value) in headers {
    request = request.header(*name, *value);
  }
  let answered = request.send().await.expect("the service answers");
  let status = answered.status().as_u16();

  (status, answered.json().await.unwrap_or(Value::Null))
}
