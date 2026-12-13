//! The stand-in account service of the keyed tests: it answers a caller check from the service's own design
//! (`relations.toml`) as the account service does, and keeps every call with the bearer and the key it was made with.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Json, Response};
use bmo_review::designed::lines;
use serde_json::{Value, json};

/// The account the stand-in grants the project of the keyed tests to.
pub(crate) const PERSON: i64 = 7;
/// The keys the stand-in knows, each with the unit it names.
const KEYS: [(&str, &str); 5] = [
  ("key-web", "service:web"),
  ("key-agency", "service:agency"),
  ("key-testbed", "service:testbed"),
  ("key-acting", "service:acting"),
  ("key-other", "service:other"),
];

#[derive(Clone, Debug)]
pub(crate) struct Asked {
  pub method: String,
  pub path: String,
  pub bearer: String,
  pub caller_key: Option<String>,
  pub body: Value,
}

#[derive(Default)]
pub(crate) struct Units {
  pub asked: Vec<Asked>,
  /// While set, every call is answered 503.
  pub down: bool,
  /// While set, a call carrying the service's own key beside the token is refused 403.
  pub refuses_caller_key: bool,
  /// The statuses the next declarations are answered with; 204 once they are spent.
  pub declarations: VecDeque<u16>,
}

pub(crate) type Shared = Arc<Mutex<Units>>;

fn covers(line: &str, object: &str) -> bool {
  line == object || object.rsplit_once(':').is_some_and(|(kind, _)| line == format!("{kind}:*"))
}

fn grants(held: &str, asked: &str) -> bool {
  let rank = |relation: &str| match relation {
    "owner" => 3,
    "editor" => 2,
    "viewer" => 1,
    _ => 0,
  };

  held == asked || (rank(asked) > 0 && rank(held) >= rank(asked))
}

fn designed_holds(subject: &str, relation: &str, object: &str) -> bool {
  let mut extra = BTreeSet::new();
  // A unit that may act for people and holds no line of its own.
  extra.insert(("service:acting", "act_for", "review/user:*"));

  lines()
    .expect("relations.toml reads")
    .iter()
    .any(|line| line.subject == subject && grants(&line.relation, relation) && covers(&line.object, object))
    || extra
      .iter()
      .any(|(s, held, o)| *s == subject && grants(held, relation) && covers(o, object))
}

// A key alone on the unit's own line, a key `for` a person on the unit acting for them and the person holding it,
// never on the unit's line.
fn caller(asked: &Value) -> Value {
  let word = |name: &str| asked[name].as_str().unwrap_or_default();
  let units = BTreeMap::from(KEYS);
  let Some(unit) = units.get(word("key")) else {
    return json!({ "caller": null, "holds": false });
  };
  let (relation, object) = (word("relation"), word("object"));
  let holds = match asked["for"].as_str() {
    Some(person) => {
      designed_holds(unit, "act_for", &person.replacen("user:", "review/user:", 1))
        && (designed_holds("user:*", relation, object) || designed_holds(person, relation, object))
    }
    None => designed_holds(unit, relation, object),
  };

  json!({ "caller": unit.trim_start_matches("service:"), "holds": holds })
}

async fn answer(
  State(units): State<Shared>,
  method: Method,
  uri: Uri,
  headers: HeaderMap,
  body: Bytes,
) -> Response {
  let word = |name: &str| headers.get(name).and_then(|value| value.to_str().ok()).map(str::to_owned);
  let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
  let mut held = units.lock().expect("the record is held");

  held.asked.push(Asked {
    method: method.to_string(),
    path: uri.path().to_owned(),
    bearer: word(header::AUTHORIZATION.as_str()).unwrap_or_default(),
    caller_key: word("caller-key"),
    body: body.clone(),
  });

  if held.down {
    return StatusCode::SERVICE_UNAVAILABLE.into_response();
  }
  if uri.path() == "/relations/designed" {
    let status = held.declarations.pop_front().unwrap_or(204);

    return (
      StatusCode::from_u16(status).expect("a status"),
      Json(json!({ "code": "no", "error": "no" })),
    )
      .into_response();
  }
  if held.refuses_caller_key && word("caller-key").is_some() {
    return (StatusCode::FORBIDDEN, Json(json!({ "code": "forbidden", "error": "no" }))).into_response();
  }

  match uri.path() {
    "/callers/check" => Json(caller(&body)).into_response(),
    "/relations/check" => Json(json!({ "allowed": designed_holds(
      body["subject"].as_str().unwrap_or_default(),
      body["relation"].as_str().unwrap_or_default(),
      body["object"].as_str().unwrap_or_default(),
    ) }))
    .into_response(),
    "/relations/checks" => {
      let allowed: Vec<bool> = body["checks"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|check| check["subject"] == format!("user:{PERSON}"))
        .collect();

      Json(json!({ "allowed": allowed })).into_response()
    }
    "/relations" => StatusCode::NO_CONTENT.into_response(),
    _ => StatusCode::NOT_FOUND.into_response(),
  }
}

/// The stand-in served on a port of its own, at its address, and the record of what it was asked.
pub(crate) async fn units() -> (String, Shared) {
  let shared = Shared::default();
  let routes: Router = Router::new().fallback(answer).with_state(Arc::clone(&shared));
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port is taken");
  let address = format!("http://{}", listener.local_addr().expect("the port is known"));

  tokio::spawn(async move { axum::serve(listener, routes).await });

  (address, shared)
}
