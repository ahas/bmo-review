//! Whose projects a reader sees (`docs/api.md`, 「The console face」): the account service's relation checks answer
//! it. For a reader naming an account and each project the settings name, one `viewer` is asked on
//! `agency/repository:<name>`, and a project stands in the reader's reach where the store answers allowed; the
//! store's own rules decide what passes with the relation — an owner, an editor, a platform administrator, a unit
//! head — so this service holds no permission rule of its own. A call naming no account, the service token being
//! the deployment's own credential, reads for everyone.

use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

use axum::extract::Request;
use axum::http::HeaderMap;
use axum::middleware::Next;
use axum::response::Response;
use bmo_console_face::OWNER_KEY_HEADER;
use bmo_web_client::{AccountClient, Relation, RelationChecks};
use tokio::sync::Mutex;
use tokio::time::Instant;

use crate::http::Refused;
use crate::settings::{Peer, Project};

/// How long what the account service answered is kept for the next call of the same account: a screen's burst of
/// calls asks once, and a change of a relation reaches a read this long after it at most.
const KEPT_FOR: Duration = Duration::from_secs(2);
/// How long a call to the account service is waited on before it counts as not answered.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
/// The relation a reader must hold on a project's repository to see it; the store's own rules decide what else
/// passes with it.
const READER_RELATION: &str = "viewer";
/// The header a call at a route's own path names the account it acts for.
pub const ACTING_ACCOUNT: &str = "acting-account";
/// The service and kind of the object a project's relations are asked on (`docs/api.md`, 「Whose projects a
/// reader sees」): repository ownership is the agency's fact, written as owner relations there.
const OBJECT: &str = "agency/repository";
/// The most bytes the store's object grammar takes.
const OBJECT_LONGEST: usize = 512;

/// Who a call reads for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reader {
  /// A caller naming no account — the service token, the deployment's own credential: every project.
  Everyone,
  /// A caller acting for one account, named by the console's owner key or the acting-account header; `None` where
  /// the name is no account's id, which sees no project.
  Account(Option<i64>),
}

/// The projects a reader sees.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
  /// Every project the settings name.
  All,
  /// Only those of these names.
  Only(BTreeSet<String>),
}

impl Seen {
  /// Whether the reader sees the project of `name`.
  pub fn holds(&self, name: &str) -> bool {
    match self {
      Self::All => true,
      Self::Only(names) => names.contains(name),
    }
  }

  /// The names a store's query narrows to, as a JSON array, or none where every project is seen.
  pub fn names_json(&self) -> Option<String> {
    match self {
      Self::All => None,
      Self::Only(names) => Some(serde_json::Value::from_iter(names.iter().cloned()).to_string()),
    }
  }
}

/// Marks a call through the console with the reader the console names by its owner key. A call at a route's own
/// path carries no mark; its reader is the acting-account header's, read where the call is made.
pub async fn mark_reader(mut request: Request, next: Next) -> Response {
  let reader = reader_of(request.headers());

  request.extensions_mut().insert(reader);
  next.run(request).await
}

// The reader the console's owner key names: the account it names, none where it names none or one that is no
// account's id.
fn reader_of(headers: &HeaderMap) -> Reader {
  Reader::Account(
    headers
      .get(OWNER_KEY_HEADER)
      .and_then(|value| value.to_str().ok())
      .and_then(|key| key.trim().parse().ok()),
  )
}

// The reader a call at a route's own path names by its acting-account header: the account it names, none where the
// header holds one that is no account's id, and everyone where it names none.
pub fn reader_of_call(headers: &HeaderMap) -> Reader {
  match headers.get(ACTING_ACCOUNT).and_then(|value| value.to_str().ok()) {
    Some(value) => Reader::Account(value.trim().parse().ok()),
    None => Reader::Everyone,
  }
}

// The projects a reader sees, as the account service answered them, and when.
struct Answered {
  at: Instant,
  seen: BTreeSet<String>,
}

/// The account service asked which projects a reader reaches, with what it last answered per account.
pub struct Owners {
  account: Option<AccountClient>,
  /// The projects the settings name, the objects a reader's reach is asked over.
  projects: Vec<String>,
  kept: Mutex<HashMap<i64, Answered>>,
}

impl Owners {
  /// The account service the settings name, none where they name no address or no token, which is said on
  /// standard error; or why the address does not read.
  pub fn new(settings: &Peer, projects: &[Project]) -> Result<Self, String> {
    Ok(Self {
      account: account(settings)?,
      projects: projects.iter().map(|project| project.name.clone()).collect(),
      kept: Mutex::new(HashMap::new()),
    })
  }

  /// The projects `reader` sees. An account is asked of the store's relation checks; where no account service is
  /// named they see none, and where it refuses or does not answer the call is refused `upstream-failed`.
  pub async fn seen(&self, reader: &Reader) -> Result<Seen, Refused> {
    let account = match reader {
      Reader::Everyone => return Ok(Seen::All),
      Reader::Account(None) => return Ok(Seen::Only(BTreeSet::new())),
      Reader::Account(Some(account)) => *account,
    };
    let Some(client) = &self.account else {
      return Ok(Seen::Only(BTreeSet::new()));
    };

    Ok(Seen::Only(self.seen_of(client, account).await?))
  }

  // The projects the reader's account reaches, as the store answered them at most `KEPT_FOR` ago. The cache is
  // held only to read and fill it, so calls for one account arriving together do not block calls for another.
  async fn seen_of(&self, client: &AccountClient, account: i64) -> Result<BTreeSet<String>, Refused> {
    let fresh = {
      let kept = self.kept.lock().await;

      kept
        .get(&account)
        .filter(|answered| answered.at.elapsed() < KEPT_FOR)
        .map(|answered| answered.seen.clone())
    };
    if let Some(seen) = fresh {
      return Ok(seen);
    }

    let pairs = self.checks(account);
    let asked = RelationChecks {
      checks: pairs.iter().map(|(_, relation)| relation.clone()).collect(),
    };
    let answers = client.check_relations(&asked).await.map_err(|failure| {
      Refused::upstream(format!(
        "the account service could not be asked which projects the reader reaches: {failure}"
      ))
    })?;
    let seen: BTreeSet<String> = pairs
      .into_iter()
      .zip(answers.allowed)
      .filter_map(|((name, _), allowed)| allowed.then_some(name))
      .collect();

    self.kept.lock().await.insert(
      account,
      Answered {
        at: Instant::now(),
        seen: seen.clone(),
      },
    );

    Ok(seen)
  }

  // The relation checks for one account over the projects the settings name: one `viewer` on each project's
  // repository object, a project whose name the store's object grammar cannot take left out, for it holds no
  // relation. The subject is the account the reader acts as; the relation and the object are the store's.
  fn checks(&self, account: i64) -> Vec<(String, Relation)> {
    self
      .projects
      .iter()
      .filter_map(|name| {
        relation_object(name).map(|object| {
          (
            name.clone(),
            Relation {
              subject: format!("user:{account}"),
              relation: READER_RELATION.to_owned(),
              object,
            },
          )
        })
      })
      .collect()
  }
}

// The object a project's relations are asked on, none where the project's name the store's object grammar cannot
// take (web's `docs/accounts.md`: `<service>/<kind>:<id>`, the id non-empty, the whole at most 512 bytes and
// holding no control character). A project the grammar cannot take holds no relation, so it is not asked and
// stands not seen.
fn relation_object(name: &str) -> Option<String> {
  let object = format!("{OBJECT}:{name}");

  if name.is_empty() || object.len() > OBJECT_LONGEST || object.chars().any(char::is_control) {
    return None;
  }

  Some(object)
}

// The account service's client, where the settings name an address and a token that read.
fn account(settings: &Peer) -> Result<Option<AccountClient>, String> {
  if settings.address.trim().is_empty() || settings.token.trim().is_empty() {
    eprintln!("bmo-review: no account service is named, so a reader naming an account sees no project");

    return Ok(None);
  }
  // The road is the base transport's (bmo-app-sdk's `docs/transport.md`): the account service's socket where one
  // answers beside the port of its address on this machine, the address itself everywhere else.
  let http =
    bmo_app_transport::apply(reqwest::Client::builder().timeout(ANSWER_WITHIN), settings.address.trim())
      .build()
      .map_err(|why| format!("the account service's HTTP client cannot be made: {why}"))?;
  let client = AccountClient::new(settings.address.trim(), settings.token.trim())
    .map_err(|why| format!("the account service's address does not read: {why}"))?;

  Ok(Some(client.with_http(http)))
}
