//! The console face the service serves (`docs/api.md`, 「The console face」), through bmo-chat's
//! `bmo-console-face`: the review's declaration of the manifest fields it decides, over the bundle build's folder,
//! guarded by the console's credential or its key.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use bmo_console_face::{
  BundleFolder, CONSOLE_FILES_PREFIX, CONSOLE_MANIFEST_ROUTE, Call, Console, ConsoleCredential,
  ConsoleFace, ConsoleFaceError,
};
use serde_json::{Value, json};

use crate::designed;
use crate::openapi::Stated;
use crate::owners::Owners;
use crate::settings::Settings;

/// The manifest fields the review decides, as bmo-ui's console plugin contract names them.
pub const DECLARATION: &str = include_str!("console.json");

// What the bundle's build writes into its folder.
const MODULE_FILE: &str = "review.js";
const STYLESHEET_FILE: &str = "review.css";
const WORDS_FILE: &str = "words.json";

/// The console calling under a key of its own: the unit whose key holds `editor` on the console's standing.
struct KeyedConsole {
  owners: Arc<Owners>,
  /// The service's own token, which is no unit's key and is never asked about.
  service_token: String,
}

#[async_trait]
impl Console for KeyedConsole {
  async fn admits(&self, key: &str, _call: &Call<'_>) -> bool {
    key != self.service_token
      && designed::require(&self.owners, key, designed::EDITOR, designed::CONSOLE, None)
        .await
        .is_ok()
  }
}

/// The face over the bundle built into `folder`, guarded by the console credential and, where an account service is
/// named to answer for it, the console's key; or why it cannot be served.
pub fn face(
  folder: &Path,
  settings: &Settings,
  owners: &Arc<Owners>,
) -> Result<ConsoleFace, ConsoleFaceError> {
  let bundle = BundleFolder::new(folder, MODULE_FILE, WORDS_FILE).with_stylesheet(STYLESHEET_FILE);
  let mut credential = ConsoleCredential::new(&settings.console.token);
  if owners.named() {
    credential = credential.with_console(Arc::new(KeyedConsole {
      owners: Arc::clone(owners),
      service_token: settings.server.token.clone(),
    }));
  }

  ConsoleFace::new(DECLARATION, &bundle, credential)
}

/// How a console reaches the service, from the settings (`docs/api.md`, 「The console face」): the base address a
/// console calls, the console credential and the service token.
pub fn reach(settings: &Settings) -> Value {
  json!({
    "address": format!("http://{}", settings.server.listen),
    "consoleToken": settings.console.token,
    "token": settings.server.token,
  })
}

/// The face's routes as the OpenAPI document states them, each `GET` beside its path; the face answers them as
/// the contract states, so what they take and answer is the contract's.
pub fn stated() -> Vec<(String, Stated)> {
  let file = json!({ "name": "file", "in": "path", "required": true, "description": "The file's name, as the manifest gives it.", "schema": { "type": "string" } });

  vec![
    (
      CONSOLE_MANIFEST_ROUTE.to_owned(),
      Stated {
        id: "readConsoleManifest",
        tag: "console",
        summary: "The console face's manifest, by bmo-ui's console plugin contract, to the console's credential or key.",
        parameters: Vec::new(),
        body: None,
        answer: (200, json!({ "application/json": { "schema": { "type": "object" } } })),
        codes: Vec::new(),
      },
    ),
    (
      format!("{CONSOLE_FILES_PREFIX}{{file}}"),
      Stated {
        id: "readConsoleFile",
        tag: "console",
        summary: "A file of the console bundle at the path the manifest names: the words to the console's credential \
          or key, the module, the stylesheet and every other file to it with the manifest's role.",
        parameters: vec![file],
        body: None,
        answer: (200, json!({ "*/*": { "schema": { "type": "string" } } })),
        codes: vec!["forbidden", "not-found"],
      },
    ),
  ]
}
