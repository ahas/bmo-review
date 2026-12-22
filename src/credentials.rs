//! Which credential lets a call in: the service token or a unit's key at a route's own path, the console's
//! credential or key under the console's prefix (`docs/api.md`, 「Who calls」).

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use bmo_console_face::OWNER_KEY_HEADER;

use crate::designed;
use crate::http::{Refused, Standing};
use crate::owners::{self, ACTING_ACCOUNT};

impl Standing {
  // Whether a bearer that is none of the settings' tokens is asked of the account service as a unit's key.
  fn takes_key(&self, bearer: &str) -> bool {
    !bearer.is_empty()
      && self.owners.named()
      && bearer != self.settings.server.token
      && bearer != self.settings.console.token
  }
}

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
pub(crate) async fn require_service_token(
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
pub(crate) async fn require_console_credential(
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
