//! Whose projects a reader sees (`docs/api.md`, 「The console face」): the account service's relation checks answer
//! it. For a reader naming an account and each project the settings name, one `viewer` is asked on
//! `agency/repository:<name>`, and a project stands in the reader's reach where the store answers allowed; the
//! store's own rules decide who holds the relation, through the users, the organisation units and the ownership
//! written there, so this service holds no permission rule of its own. A call naming no account reads within an empty
//! reach: no credential, the service token among them, reaches a project by itself.

use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::extract::Request;
use axum::http::HeaderMap;
use axum::middleware::Next;
use axum::response::Response;
use bmo_console_face::OWNER_KEY_HEADER;
use bmo_web_client::{
  AccountClient, CallerCheck, ClientFailure, DesignedRelation, DesignedRelations, Relation, RelationChecks,
};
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
/// The platform's own subject, which the console's read of the stream stands for where it names no account.
const STREAM_SUBJECT: &str = "system:root";
/// The object the event stream's relations are asked and written on (`docs/api.md`, 「Events」).
pub const STREAM_OBJECT: &str = "review/stream:events";

/// Marks a call that is the console's own read of a route (`Route::READ_BY_CONSOLE_ITSELF`): it names no account.
#[derive(Clone, Copy, Debug)]
pub struct ConsoleItself;

/// Whether a call names an account with an owner key, the console's mark of a signed-in reader.
pub fn names_account(headers: &HeaderMap) -> bool {
  headers
    .get(OWNER_KEY_HEADER)
    .and_then(|value| value.to_str().ok())
    .is_some_and(|key| !key.is_empty())
}

/// Who a call reads for: the account it acts for, named by the console's owner key or the acting-account header;
/// `None` where it names none or one that is no account's id, which sees no project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reader(pub Option<i64>);

/// The projects a reader sees, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen(BTreeSet<String>);

impl Seen {
  /// Whether the reader sees the project of `name`.
  pub fn holds(&self, name: &str) -> bool {
    self.0.contains(name)
  }

  /// Whether the reader sees no project.
  pub fn is_empty(&self) -> bool {
    self.0.is_empty()
  }

  /// The names a store's query narrows to, as a JSON array.
  pub fn names_json(&self) -> String {
    serde_json::Value::from_iter(self.0.iter().cloned()).to_string()
  }
}

impl FromIterator<String> for Seen {
  fn from_iter<T: IntoIterator<Item = String>>(names: T) -> Self {
    Self(names.into_iter().collect())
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
  account_in(headers, OWNER_KEY_HEADER)
}

/// The reader a call at a route's own path names by its acting-account header: the account it names, none where it
/// names none or one that is no account's id.
pub fn reader_of_call(headers: &HeaderMap) -> Reader {
  account_in(headers, ACTING_ACCOUNT)
}

// The account a header names, none where it is absent or holds no account's id.
fn account_in(headers: &HeaderMap, name: &str) -> Reader {
  Reader(
    headers
      .get(name)
      .and_then(|value| value.to_str().ok())
      .and_then(|value| value.trim().parse().ok()),
  )
}

// The projects a reader sees, as the account service answered them, and when.
struct Answered {
  at: Instant,
  seen: BTreeSet<String>,
}

/// The account service asked which projects a reader reaches and what a unit's key holds, with what it last answered
/// per account. Each call goes under the service's own key beside the token first, and once more under the token alone
/// where the key is refused.
pub struct Owners {
  account: Option<AccountClient>,
  /// The same service called under the service's own key, where it has one.
  keyed: Option<AccountClient>,
  /// Whether a refusal of the service's key has been said.
  said: AtomicBool,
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
      keyed: None,
      said: AtomicBool::new(false),
      projects: projects.iter().map(|project| project.name.clone()).collect(),
      kept: Mutex::new(HashMap::new()),
    })
  }

  /// The same, calling under `key`, the service's own; none asks under the token alone.
  #[must_use]
  pub fn keyed(mut self, key: Option<&str>) -> Self {
    self.keyed = key.zip(self.account.clone()).map(|(key, client)| client.with_caller_key(key));
    self
  }

  /// Whether an account service is named at all.
  pub fn named(&self) -> bool {
    self.account.is_some()
  }

  // One call of the account service, under the service's key first where it has one.
  async fn asked<T, F>(
    &self,
    account: &AccountClient,
    call: impl Fn(AccountClient) -> F,
  ) -> Result<T, ClientFailure>
  where
    F: Future<Output = Result<T, ClientFailure>>,
  {
    if let Some(keyed) = &self.keyed {
      match call(keyed.clone()).await {
        Err(ClientFailure::Answered {
          status: 401 | 403, ..
        }) => {
          if !self.said.swap(true, Ordering::Relaxed) {
            eprintln!(
              "bmo-review: the account service refused a call under the service's key; asked under the token"
            );
          }
        }
        answered => return answered,
      }
    }

    call(account.clone()).await
  }

  /// Whether the unit behind `key` holds `relation` on `object`, and for `person` also acts for them and they hold it,
  /// as `POST /callers/check` answers. No account service holds nothing.
  pub async fn caller_holds(
    &self,
    key: &str,
    relation: &str,
    object: &str,
    person: Option<i64>,
  ) -> Result<bool, Refused> {
    let Some(account) = &self.account else {
      return Ok(false);
    };
    let ask = CallerCheck {
      key: key.to_owned(),
      relation: relation.to_owned(),
      object: object.to_owned(),
      acting_for: person.map(|person| format!("user:{person}")),
    };
    let ask = &ask;

    self
      .asked(account, move |client| async move { client.check_caller(ask).await })
      .await
      .map(|answer| answer.holds)
      .map_err(|failure| {
        Refused::upstream(format!("the account service did not answer a caller check: {failure}"))
      })
  }

  /// The service's whole list of relations put to the account service under its key: an error where it has no key,
  /// else the account service's answer.
  pub async fn declare(
    &self,
    relations: Vec<DesignedRelation>,
  ) -> Result<Result<(), ClientFailure>, String> {
    let keyed = self
      .keyed
      .as_ref()
      .ok_or_else(|| "the service has no key to declare under".to_owned())?;

    Ok(keyed.put_designed(&DesignedRelations { relations }).await)
  }

  /// The projects `reader` sees. An account is asked of the store's relation checks; a reader naming none, or any
  /// reader where no account service is named, sees none, and where it refuses or does not answer the call is
  /// refused `upstream-failed`.
  pub async fn seen(&self, reader: &Reader) -> Result<Seen, Refused> {
    let (Reader(Some(account)), Some(client)) = (reader, &self.account) else {
      return Ok(Seen::default());
    };

    Ok(Seen(self.seen_of(client, *account).await?))
  }

  /// Whether the account service says the platform's own subject views the event stream, which lets the console's
  /// own read hear every event. Where no account service is named, or it refuses or does not answer, it does not.
  pub async fn console_views_stream(&self) -> bool {
    let Some(account) = &self.account else {
      return false;
    };
    let relation = &stream_relation("viewer");

    self
      .asked(account, move |client| async move { client.check_relation(relation).await })
      .await
      .is_ok_and(|answer| answer.allowed)
  }

  /// Writes the platform's own subject as owner of the event stream to the account service, asking again after
  /// `retry` until it is written; returns at once where no account service is named. A relation already written
  /// changes nothing.
  pub async fn own_stream(&self, retry: Duration) {
    let Some(account) = &self.account else {
      return;
    };
    let relation = &stream_relation("owner");

    while let Err(why) = self
      .asked(account, move |client| async move { client.write_relation(relation).await })
      .await
    {
      eprintln!("bmo-review: the event stream's owner could not be written to the account service: {why}");
      tokio::time::sleep(retry).await;
    }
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
    let checks = &asked;
    let answers = self
      .asked(client, move |client| async move { client.check_relations(checks).await })
      .await
      .map_err(|failure| {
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
              expires_at: None,
            },
          )
        })
      })
      .collect()
  }
}

// The relation the platform's own subject holds on the event stream.
fn stream_relation(relation: &str) -> Relation {
  Relation {
    subject: STREAM_SUBJECT.to_owned(),
    relation: relation.to_owned(),
    object: STREAM_OBJECT.to_owned(),
    expires_at: None,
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
    eprintln!("bmo-review: no account service is named, so no reader sees a project");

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
