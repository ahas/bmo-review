//! Routes, the calls they answer, their failures, and the router the service stands them on
//! (`docs/api.md`, 「Conventions」, 「Codes」).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use axum::Router;
use axum::extract::{FromRequestParts, Query, RawPathParams, Request, State};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{MethodFilter, MethodRouter};
use bmo_console_face::{ConsoleFace, OWNER_KEY_HEADER};
use bmo_job_client::{ClientFailure, Item, JobClient, NewItem};
use schemars::generate::SchemaGenerator;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tower::ServiceExt;

use crate::console;
use crate::designed;
use crate::events::Events;
use crate::openapi::Stated;
use crate::owners::{self, ACTING_ACCOUNT, Owners, Reader, Seen};
use crate::settings::Settings;
use crate::store::Store;
use crate::wire::WireError;

pub use inventory;

/// One route the service answers, registered beside its answer with `bmo_review::route!`.
pub trait Route: Send + Sync + 'static {
  const METHOD: Method;
  /// The path, in the router's own syntax: `/reviews/{reviewId}`.
  const PATH: &'static str;
  /// Whether the console reads the route itself, naming no account, on its credential or key: such a call under the
  /// console's prefix stands outside the screen's guard of role and owner key and reaches the route marked
  /// (`Call::console_itself`), which judges it. A path of such a route names no parameter.
  const READ_BY_CONSOLE_ITSELF: bool = false;

  fn answer(&self, call: Call) -> impl Future<Output = Result<Response, Refused>> + Send;

  /// How the OpenAPI document states the route, its schemas written where `generator` keeps them.
  fn stated(&self, generator: &mut SchemaGenerator) -> Stated;
}

type Answering<'a> = Pin<Box<dyn Future<Output = Result<Response, Refused>> + Send + 'a>>;

/// A route as the router holds it, whatever its type.
pub trait Answers: Send + Sync {
  fn method(&self) -> Method;
  fn path(&self) -> &'static str;
  fn read_by_console_itself(&self) -> bool;
  fn answer(&self, call: Call) -> Answering<'_>;
  fn stated(&self, generator: &mut SchemaGenerator) -> Stated;
}

impl<R: Route> Answers for R {
  fn method(&self) -> Method {
    R::METHOD
  }

  fn path(&self) -> &'static str {
    R::PATH
  }

  fn read_by_console_itself(&self) -> bool {
    R::READ_BY_CONSOLE_ITSELF
  }

  fn answer(&self, call: Call) -> Answering<'_> {
    Box::pin(Route::answer(self, call))
  }

  fn stated(&self, generator: &mut SchemaGenerator) -> Stated {
    Route::stated(self, generator)
  }
}

/// One registered route.
pub struct Registered(pub &'static dyn Answers);

inventory::collect!(Registered);

/// Registers a route with the service: `bmo_review::route!(Health);`
#[macro_export]
macro_rules! route {
  ($route:expr) => {
    $crate::http::inventory::submit! { $crate::http::Registered(&$route) }
  };
}

/// Every route linked into this binary.
pub fn routes() -> impl Iterator<Item = &'static dyn Answers> {
  inventory::iter::<Registered>.into_iter().map(|entry| entry.0)
}

/// A route's name as a caller writes it: its method and its path.
pub fn route_name(method: &Method, path: &str) -> String {
  format!("{method} {path}")
}

/// What is wrong with the routes linked in: two answers for one method and path would leave which one
/// answers to the order they were linked, so the service refuses to stand on any; and a route the console reads
/// itself is matched by its path as written, so its path names no parameter.
pub fn route_faults() -> Vec<String> {
  let mut seen = BTreeSet::new();
  let mut faults: Vec<String> = routes()
    .map(|route| route_name(&route.method(), route.path()))
    .filter(|name| !seen.insert(name.clone()))
    .map(|name| format!("{name}: registered twice"))
    .collect();

  faults.extend(
    routes()
      .filter(|route| route.read_by_console_itself() && route.path().contains('{'))
      .map(|route| {
        format!(
          "{}: read by the console itself, its path names a parameter",
          route_name(&route.method(), route.path())
        )
      }),
  );

  faults
}

/// A failure: a status, and a body of two keys, a kebab-case `code` a caller matches on and an English sentence
/// under `error` (`docs/api.md`, 「Codes」).
#[derive(Debug, PartialEq, Eq)]
pub struct Refused {
  pub status: StatusCode,
  pub code: &'static str,
  /// The English sentence, for a log.
  pub error: String,
}

impl Refused {
  /// A failure under the status and the code the route gives it.
  pub fn new(status: StatusCode, code: &'static str, error: impl Into<String>) -> Self {
    Self {
      status,
      code,
      error: error.into(),
    }
  }

  /// 400 `bad-request`: the body, the query or the path is not the shape the route takes.
  pub fn bad_request(error: impl Into<String>) -> Self {
    Self::new(StatusCode::BAD_REQUEST, "bad-request", error)
  }

  /// 404 `not-found`: nothing stands at the key the request names.
  pub fn not_found(error: impl Into<String>) -> Self {
    Self::new(StatusCode::NOT_FOUND, "not-found", error)
  }

  /// 409 `conflict`: the member's state does not allow the change.
  pub fn conflict(error: impl Into<String>) -> Self {
    Self::new(StatusCode::CONFLICT, "conflict", error)
  }

  /// 422 under a code of the route's own: a rule of the service refuses the request.
  pub fn unprocessable(code: &'static str, error: impl Into<String>) -> Self {
    Self::new(StatusCode::UNPROCESSABLE_ENTITY, code, error)
  }

  /// 502 `upstream-failed`: a service this one called failed.
  pub fn upstream(error: impl Into<String>) -> Self {
    Self::new(StatusCode::BAD_GATEWAY, "upstream-failed", error)
  }

  /// 403 `forbidden`: the caller is let in and not granted this.
  pub fn forbidden(error: impl Into<String>) -> Self {
    Self::new(StatusCode::FORBIDDEN, "forbidden", error)
  }

  /// 500 `failed`: a failure the route did not expect, with the failure's own words.
  pub fn failed(error: impl std::fmt::Display) -> Self {
    Self::new(StatusCode::INTERNAL_SERVER_ERROR, "failed", error.to_string())
  }
}

impl IntoResponse for Refused {
  fn into_response(self) -> Response {
    let body = WireError {
      code: self.code.to_owned(),
      error: self.error,
    };

    (self.status, Json(body)).into_response()
  }
}

/// What the service stands on, which every call carries.
#[derive(Clone)]
pub struct Standing {
  pub settings: Arc<Settings>,
  /// The store, open and migrated.
  pub store: Store,
  /// The event log every reader of `GET /events` hears.
  pub events: Events,
  /// The job service's client, at the address the settings name, and the same under the service's own key.
  pub job: JobClient,
  job_keyed: Option<JobClient>,
  /// The account service, asked which projects a reader reaches by its relation checks.
  pub owners: Arc<Owners>,
  /// The console face, where a console credential is set and the bundle's folder holds a bundle.
  pub face: Option<ConsoleFace>,
}

impl Standing {
  /// What the service stands on, or why a client of another unit cannot be made. A console face that cannot be
  /// built leaves the service with none, and says why on standard error.
  pub fn new(settings: Settings, store: Store) -> Result<Self, String> {
    Self::keyed(settings, store, None)
  }

  /// The same, calling other units under `key`, the service's own, first.
  pub fn keyed(settings: Settings, store: Store, key: Option<&str>) -> Result<Self, String> {
    let job_under = |token: &str| {
      JobClient::new(&settings.job.address, token)
        .map_err(|why| format!("the job service's address does not read: {why}"))
    };
    let job = job_under(&settings.job.token)?;
    let job_keyed = key.map(job_under).transpose()?;
    let owners = Arc::new(Owners::new(&settings.account, &settings.projects)?.keyed(key));
    let face = console_face(&settings, &owners);

    Ok(Self {
      settings: Arc::new(settings),
      events: Events::new(store.clone()),
      store,
      job,
      job_keyed,
      owners,
      face,
    })
  }
}

impl Standing {
  /// An item filed in the job service: under the service's key first, and once more under the token where the key
  /// is refused.
  pub async fn create_item(&self, item: &NewItem) -> Result<Item, ClientFailure> {
    if let Some(keyed) = &self.job_keyed {
      match keyed.create_item(item).await {
        Err(ClientFailure::Answered {
          status: 401 | 403, ..
        }) => {
          eprintln!(
            "bmo-review: the job service refused a call under the service's key; asked under the token"
          );
        }
        answered => return answered,
      }
    }

    self.job.create_item(item).await
  }

  // Whether a bearer that is none of the settings' tokens is asked of the account service as a unit's key.
  fn takes_key(&self, bearer: &str) -> bool {
    !bearer.is_empty()
      && self.owners.named()
      && bearer != self.settings.server.token
      && bearer != self.settings.console.token
  }
}

// The console face of the settings, none where no console credential is set or the folder holds no bundle.
fn console_face(settings: &Settings, owners: &Arc<Owners>) -> Option<ConsoleFace> {
  if settings.console.token.is_empty() {
    eprintln!("bmo-review: the console face is not served: no console credential is set");

    return None;
  }

  console::face(&settings.console.folder, settings, owners)
    .inspect_err(|why| eprintln!("bmo-review: the console face is not served: {why}"))
    .ok()
}

/// One request a route answers.
pub struct Call {
  pub request: Request,
  standing: Arc<Standing>,
}

// The most a JSON body read whole may carry: 1 MiB, far beyond any route's fields.
const BODY_LIMIT: usize = 1024 * 1024;

impl Call {
  pub fn new(request: Request, standing: Arc<Standing>) -> Self {
    Self { request, standing }
  }

  /// What the service stands on.
  pub fn standing(&self) -> &Standing {
    &self.standing
  }

  /// Who the call reads for: the reader the console names on a call through it, and the account a route's own path
  /// names by its acting-account header.
  pub fn reader(&self) -> Reader {
    if let Some(reader) = self.request.extensions().get::<Reader>() {
      return reader.clone();
    }

    owners::reader_of_call(self.request.headers())
  }

  /// Whether the call came through the console's prefix, so that its reader is the account the console's owner key
  /// names, and not one a route's own path names by the acting-account header.
  pub fn through_console(&self) -> bool {
    self.request.extensions().get::<Reader>().is_some()
  }

  /// Whether the call is the console's own read, naming no account: it stands under the console's prefix, outside
  /// the screen's guard, on the console's credential or key (`Route::READ_BY_CONSOLE_ITSELF`).
  pub fn console_itself(&self) -> bool {
    self.request.extensions().get::<owners::ConsoleItself>().is_some()
  }

  /// The projects the call's reader sees (`docs/api.md`, 「The console face」). What it waits on holds nothing of
  /// the call, so a route may wait on it while it holds the call.
  pub fn seen(&self) -> impl Future<Output = Result<Seen, Refused>> + Send + 'static {
    let owners = self.standing.owners.clone();
    let reader = self.reader();

    async move { owners.seen(&reader).await }
  }

  /// The parameters the route's path names, by name, percent-decoded.
  pub async fn path_params(&mut self) -> Result<HashMap<String, String>, Refused> {
    let (mut parts, body) = std::mem::take(&mut self.request).into_parts();
    let read = RawPathParams::from_request_parts(&mut parts, &()).await;

    self.request = Request::from_parts(parts, body);

    let params = read.map_err(|why| Refused::bad_request(why.to_string()))?;

    Ok(params.iter().map(|(name, value)| (name.to_owned(), value.to_owned())).collect())
  }

  /// One parameter of the route's path, which the route's own path names.
  pub async fn path_param(&mut self, name: &str) -> Result<String, Refused> {
    self
      .path_params()
      .await?
      .remove(name)
      .ok_or_else(|| Refused::failed(format!("the route's path names no {name}")))
  }

  /// One parameter of the route's path read as an id, a whole number.
  pub async fn path_id(&mut self, name: &str) -> Result<i64, Refused> {
    let value = self.path_param(name).await?;

    value
      .parse()
      .map_err(|_| Refused::bad_request(format!("{name} {value} is not a whole number")))
  }

  /// One header's value, where it is given and reads as text.
  pub fn header(&self, name: impl header::AsHeaderName) -> Option<String> {
    self
      .request
      .headers()
      .get(name)
      .and_then(|value| value.to_str().ok())
      .map(str::to_owned)
  }

  /// Whether the caller asks for JSON rather than an event stream.
  pub fn accepts_json(&self) -> bool {
    self.header(header::ACCEPT).is_some_and(|accept| accept.contains("application/json"))
  }

  /// The query read as the route's query type; a query of another shape is refused.
  pub fn query<T: DeserializeOwned>(&self) -> Result<T, Refused> {
    Query::<T>::try_from_uri(self.request.uri())
      .map(|Query(query)| query)
      .map_err(|why| Refused::bad_request(format!("the query is not the shape this route takes: {why}")))
  }

  /// The body read as the route's body type; a body that is not JSON of that shape is refused. A route reads it
  /// once.
  pub async fn body<T: DeserializeOwned>(&mut self) -> Result<T, Refused> {
    let body = std::mem::take(self.request.body_mut());
    let bytes = axum::body::to_bytes(body, BODY_LIMIT)
      .await
      .map_err(|why| Refused::bad_request(why.to_string()))?;

    serde_json::from_slice(&bytes)
      .map_err(|why| Refused::bad_request(format!("the body is not the shape this route takes: {why}")))
  }
}

/// An answer: a JSON body under a status.
pub fn answer(status: StatusCode, body: &impl Serialize) -> Response {
  (status, Json(body)).into_response()
}

/// The page size a list asks for: 1 to `most`, `default` where absent.
pub fn page_size(limit: Option<u32>, default: usize, most: usize) -> Result<usize, Refused> {
  match limit {
    None => Ok(default.min(most)),
    Some(limit) if limit >= 1 && limit as usize <= most => Ok(limit as usize),
    Some(limit) => Err(Refused::bad_request(format!("limit {limit} is not 1 to {most}"))),
  }
}

/// The page size of a list where none is asked.
pub const PAGE: usize = 100;
/// The most a list's page holds.
pub const MOST_PAGE: usize = 1_000;

fn bearer(request: &Request) -> Option<String> {
  request
    .headers()
    .get(header::AUTHORIZATION)
    .and_then(|value| value.to_str().ok())
    .and_then(|value| value.strip_prefix("Bearer "))
    .map(str::to_owned)
}

fn unauthorized() -> Response {
  Refused::new(StatusCode::UNAUTHORIZED, "unauthorized", "a missing or wrong bearer").into_response()
}

fn header_word<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
  request
    .headers()
    .get(name)
    .and_then(|value| value.to_str().ok())
    .filter(|word| !word.trim().is_empty())
}

/// A route at its own path is let in with the service token as its bearer, or a unit's key the account service holds
/// the call's relation for; an empty token lets no token in.
async fn require_service_token(
  State(standing): State<Arc<Standing>>,
  mut request: Request,
  next: Next,
) -> Response {
  match bearer(&request) {
    Some(token)
      if !standing.settings.server.token.is_empty() && token == standing.settings.server.token =>
    {
      next.run(request).await
    }
    Some(key) if standing.takes_key(&key) => match admit_at_own_path(&standing, &key, &mut request).await {
      Ok(()) => next.run(request).await,
      Err(refused) => refused.into_response(),
    },
    _ => unauthorized(),
  }
}

// A keyed call at a route's own path, judged and marked with whom it reads for.
async fn admit_at_own_path(standing: &Standing, key: &str, request: &mut Request) -> Result<(), Refused> {
  if request.uri().path() == "/health" {
    return designed::require(&standing.owners, key, designed::VIEWER, designed::HEALTH, None).await;
  }
  let named = header_word(request, ACTING_ACCOUNT).or_else(|| header_word(request, OWNER_KEY_HEADER));
  let person =
    designed::admitted(&standing.owners, key, request.method(), request.uri().path(), named).await?;

  match person {
    Some(person) => {
      request
        .headers_mut()
        .insert(HeaderName::from_static(ACTING_ACCOUNT), HeaderValue::from(person));
    }
    None => {
      request.extensions_mut().insert(owners::ConsoleItself);
    }
  }

  Ok(())
}

/// A route under the console's prefix is let in with the console credential as its bearer, or the console's key,
/// judged for the reader its owner key names.
async fn require_console_credential(
  State(standing): State<Arc<Standing>>,
  request: Request,
  next: Next,
) -> Response {
  match bearer(&request) {
    Some(token)
      if !standing.settings.console.token.is_empty() && token == standing.settings.console.token =>
    {
      next.run(request).await
    }
    Some(key) if standing.takes_key(&key) => {
      let method = request.method().clone();
      let path = request.uri().path().to_owned();
      let named = header_word(&request, OWNER_KEY_HEADER).map(str::to_owned);

      match admit_under_screen(&standing, &key, &method, &path, named.as_deref()).await {
        Ok(()) => next.run(request).await,
        Err(refused) => refused.into_response(),
      }
    }
    _ => unauthorized(),
  }
}

async fn admit_under_screen(
  standing: &Standing,
  key: &str,
  method: &Method,
  path: &str,
  named: Option<&str>,
) -> Result<(), Refused> {
  designed::require(&standing.owners, key, designed::EDITOR, designed::CONSOLE, None).await?;

  designed::admitted(&standing.owners, key, method, path, named).await.map(|_| ())
}

/// The routes the console reads itself, and the method and path of each.
struct ConsoleItself {
  routes: Router,
  opens: BTreeSet<(Method, &'static str)>,
}

/// A call under the console's prefix to a route the console reads itself (`Route::READ_BY_CONSOLE_ITSELF`) is
/// answered by the route alone, outside the screen's guard of role and owner key: marked as the console's own read
/// where it names no account, and as the reader the console's mark names where it does, so the route judges it by
/// that account's relations and never by a role; any other call goes on to that guard.
async fn read_by_console_itself(
  State(own): State<Arc<ConsoleItself>>,
  mut request: Request,
  next: Next,
) -> Response {
  let routed = own
    .opens
    .iter()
    .any(|(method, path)| method == request.method() && *path == request.uri().path());

  if !routed {
    return next.run(request).await;
  }

  if !owners::names_account(request.headers()) {
    request.extensions_mut().insert(owners::ConsoleItself);
  }

  match own.routes.clone().oneshot(request).await {
    Ok(response) => response,
    Err(never) => match never {},
  }
}

async fn no_route(request: Request) -> Response {
  Refused::new(
    StatusCode::NOT_FOUND,
    "no-route",
    format!("no route answers {}", route_name(request.method(), request.uri().path())),
  )
  .into_response()
}

/// The router answering every registered route behind the service token or a key, and, where a console face stands,
/// its routes and every registered route again under the console's prefix, behind the console's credential or key
/// and the
/// face's guard of the screen's role, each call there marked with the reader the console names; or what is wrong
/// with the routes linked in.
pub fn router(standing: Standing) -> Result<Router, Vec<String>> {
  let faults = route_faults();

  if !faults.is_empty() {
    return Err(faults);
  }

  let mut by_path: BTreeMap<&'static str, MethodRouter<Arc<Standing>>> = BTreeMap::new();
  let mut console_itself: BTreeMap<&'static str, MethodRouter<Arc<Standing>>> = BTreeMap::new();
  let mut opens = BTreeSet::new();
  let mut faults = Vec::new();

  for route in routes() {
    let Ok(filter) = MethodFilter::try_from(route.method()) else {
      faults.push(format!("{}: the method cannot be routed", route_name(&route.method(), route.path())));
      continue;
    };
    let handler = move |State(standing): State<Arc<Standing>>, request: Request| async move {
      route
        .answer(Call::new(request, standing))
        .await
        .unwrap_or_else(IntoResponse::into_response)
    };
    let methods = by_path.remove(route.path()).unwrap_or_default();

    by_path.insert(route.path(), methods.on(filter, handler));

    if route.read_by_console_itself() {
      let methods = console_itself.remove(route.path()).unwrap_or_default();

      console_itself.insert(route.path(), methods.on(filter, handler));
      opens.insert((route.method(), route.path()));
    }
  }

  if !faults.is_empty() {
    return Err(faults);
  }

  let standing = Arc::new(standing);
  let fold = |by_path: BTreeMap<&'static str, MethodRouter<Arc<Standing>>>| {
    by_path
      .into_iter()
      .fold(Router::new(), |router, (path, methods)| router.route(path, methods.fallback(no_route)))
  };
  let own = Arc::new(ConsoleItself {
    routes: fold(console_itself).with_state(standing.clone()),
    opens,
  });
  let routes = fold(by_path);
  let mut router = routes
    .clone()
    .layer(middleware::from_fn_with_state(standing.clone(), require_service_token));

  if let Some(face) = &standing.face {
    let prefix = face.manifest()["apiPrefix"].as_str().unwrap_or_default();
    let screens = face
      .guard_screens(routes)
      .fallback(no_route)
      .layer(middleware::from_fn_with_state(own, read_by_console_itself))
      .layer(middleware::from_fn(owners::mark_reader))
      .layer(middleware::from_fn_with_state(standing.clone(), require_console_credential));

    router = router.nest(prefix, screens).merge(face.router());
  }

  Ok(router.fallback(no_route).with_state(standing))
}
