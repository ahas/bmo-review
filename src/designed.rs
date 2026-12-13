//! What the service's own design allows (`relations.toml`, `docs/api.md`, 「Who calls」): the lines declared to the
//! account service under the service's key, the file that key is read from, and what a unit's key reaches. A call
//! under a key is judged on the relation the account service holds for the unit and, where a person is named, for
//! that person too.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::http::Method;
use bmo_web_client::{ClientFailure, DesignedRelation};
use config::{Config, File, FileFormat};
use serde::Deserialize;

use crate::http::Refused;
use crate::owners::{Owners, STREAM_OBJECT};

/// The lines of `relations.toml`, as the binary carries them.
pub const RELATIONS: &str = include_str!("../relations.toml");
/// The namespace the service's objects and its key stand under.
pub const NAMESPACE: &str = "review";
/// Every route a person is read for.
pub const SCREENS: &str = "review/screen:*";
pub const HEALTH: &str = "review/health:root";
/// The console's own standing, which no other unit's key holds.
pub const CONSOLE: &str = "review/console:root";
pub const VIEWER: &str = "viewer";
pub const EDITOR: &str = "editor";

/// How long a declaration the account service did not take waits before it is made again.
pub const PAUSE: Duration = Duration::from_secs(5);

/// The variable naming the data root, whose `env/identity/` holds the key.
const DATA_DIR: &str = "BMO_DATA_DIR";
/// Where the data root stands under a home folder where nothing names it.
const HOME_DATA_ROOT: &str = ".local/share/bmo/data";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
  subject: String,
  relation: String,
  object: String,
  why: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lines {
  relation: Vec<Line>,
}

/// The lines of the service's own `relations.toml`.
pub fn lines() -> Result<Vec<DesignedRelation>, String> {
  let read: Lines = Config::builder()
    .add_source(File::from_str(RELATIONS, FileFormat::Toml))
    .build()
    .and_then(Config::try_deserialize)
    .map_err(|why| format!("the relations do not read: {why}"))?;

  Ok(
    read
      .relation
      .into_iter()
      .map(|line| DesignedRelation {
        subject: line.subject,
        relation: line.relation,
        object: line.object,
        why: line.why,
      })
      .collect(),
  )
}

/// The data root: the folder `BMO_DATA_DIR` names, else the one under the home folder.
fn data_root() -> Result<PathBuf, String> {
  if let Some(root) = std::env::var_os(DATA_DIR).filter(|root| !root.is_empty()) {
    return Ok(PathBuf::from(root));
  }
  let home = std::env::var_os("HOME")
    .filter(|home| !home.is_empty())
    .ok_or_else(|| format!("neither {DATA_DIR} nor HOME names where the key stands"))?;

  Ok(PathBuf::from(home).join(HOME_DATA_ROOT))
}

/// The key the unit `namespace` calls under, read from `env/identity/<namespace>.token` of `root`.
pub fn key_under(root: &Path, namespace: &str) -> Result<String, String> {
  let path = root.join("env/identity").join(format!("{namespace}.token"));
  let key = std::fs::read_to_string(&path)
    .map_err(|why| format!("the key {} is not read: {why}", path.display()))?;
  let key = key.trim();

  if key.is_empty() {
    return Err(format!("the key {} is empty", path.display()));
  }

  Ok(key.to_owned())
}

/// The service's own key, read from the data root.
pub fn key() -> Result<String, String> {
  key_under(&data_root()?, NAMESPACE)
}

/// The relations declared as soon as the account service answers: one not reached, or failing, is asked again after
/// `pause`, and a refusal, which asking again does not change, is the error. Nothing is done where no account
/// service is named.
pub async fn declare(owners: &Owners, pause: Duration) -> Result<(), String> {
  if !owners.named() {
    return Ok(());
  }
  let lines = lines()?;

  loop {
    match owners.declare(lines.clone()).await? {
      Ok(()) => return Ok(()),
      Err(ClientFailure::Unreachable(_) | ClientFailure::Answered { status: 500.., .. }) => {
        tokio::time::sleep(pause).await;
      }
      Err(why) => return Err(why.to_string()),
    }
  }
}

/// The declaration made beside the serving: a failure is said once in the journal and the service serves all the
/// same.
pub async fn keep_declared(owners: Arc<Owners>, pause: Duration) {
  if let Err(why) = declare(&owners, pause).await {
    eprintln!("bmo-review: the relations were not declared: {why}");
  }
}

/// The person a keyed call of a route is judged for and reads as, `named` as the call names them; none for the event
/// stream read for no person, which the key's own relation on it lets through.
pub async fn admitted(
  owners: &Owners,
  key: &str,
  method: &Method,
  path: &str,
  named: Option<&str>,
) -> Result<Option<i64>, Refused> {
  let relation = if matches!(*method, Method::GET | Method::HEAD) { VIEWER } else { EDITOR };
  let Some(named) = named.map(str::trim).filter(|named| !named.is_empty()) else {
    if relation == VIEWER && path == "/events" {
      require(owners, key, VIEWER, STREAM_OBJECT, None).await?;
      return Ok(None);
    }

    return Err(refused(&format!("{relation} on {SCREENS} with no person named")));
  };
  let person = named
    .parse::<i64>()
    .ok()
    .filter(|person| *person > 0)
    .ok_or_else(|| refused(&format!("{relation} on {SCREENS} for a person who is no account's id")))?;

  require(owners, key, relation, SCREENS, Some(person)).await?;

  Ok(Some(person))
}

/// Refused 403 unless the unit behind `key` holds `relation` on `object`; where a person is named, the unit holds it
/// of its own, acts for them, and they hold it. A service that does not answer is 502, never a yes.
pub async fn require(
  owners: &Owners,
  key: &str,
  relation: &str,
  object: &str,
  person: Option<i64>,
) -> Result<(), Refused> {
  let held = match person {
    None => owners.caller_holds(key, relation, object, None).await?,
    // The person's own check never reads the unit's line, so the unit's is asked beside it.
    Some(person) => {
      let (own, theirs) = tokio::join!(
        owners.caller_holds(key, relation, object, None),
        owners.caller_holds(key, relation, object, Some(person))
      );

      own? & theirs?
    }
  };

  if held { Ok(()) } else { Err(refused(&format!("{relation} on {object}"))) }
}

fn refused(what: &str) -> Refused {
  Refused::forbidden(format!("the call's key does not hold {what}"))
}
