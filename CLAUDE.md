# Working in bmo-review

## The three standing principles

These hold every bmo repository, and every change here (archive document #301, its principles):

1. **Each service runs on its own, with no context bleeding in from other repositories:** it builds,
   tests and runs from its own repository, data and settings, and never reads another repository's
   code, files, data folders or tables.
2. **Services talk to each other only through documented APIs** (HTTP routes, events, a documented
   command), never by importing another service's code.
3. **References run one way:** lower code uses the base, and the base never knows what is below it (no
   per-provider branch such as `if telegram`, no list of the units below, no dependency on any service);
   where two repositories must know the same policy value, the lowest service in the dependency
   direction owns it and the ones above read it through that service's API; and each repository holds
   only what it uses itself, since the same thing kept in several places is the wrong structure.

## The documents come first

- `docs/` is the canonical statement of what the service does; the code is one realisation of it.
  Before changing code, read the document covering that area: `docs/code-review.md` for what is read,
  fenced, written and filed, `docs/screen.md` for the console screen, `docs/api.md` for the routes, the
  events, the codes, the calls, the client, the harness plugin, the console face and the settings, and
  `docs/inventory.md` for what came from where. `docs/openapi.json` is generated from the code by
  `bmo-review openapi` and changes with any route, body or tool.
- A change that would make a document wrong or incomplete repairs the document first, stating what is
  true now, and the code is written to match.
- A document states what is true now: no change history, no rationale told through an earlier design,
  no pasted source, signature or config fragment, and no file-and-line pins.

## Boundaries

- **Every other unit is reached through its API,** on the road the transport gives it, never through
  its code, its tables or its files. The routes this service serves and every call it makes to
  another unit are listed in `docs/api.md`. A project's checkout is read only through git, at a
  revision, as `docs/code-review.md` fences it.
- **Another service is called only through the client it publishes,** pinned at the version `docs/api.md`
  names; no client of another service is written here. A call a sibling does not serve is not invented.
- **The service knows nothing of what calls it.** Its routes, fields and tools name no agent, worker,
  room, owner or console; who writes is the caller's opaque `authorName`.
- **Dependencies:** crates from the registry pinned in `Cargo.toml`, and among other repositories only
  the base libraries `bmo-app-transport`, `bmo-chat`, `bmo-chat-client`, `bmo-console-face`, `bmo-ui` and
  `bmo-text`, and the published clients of the upstreams this service calls, `bmo-job-client`, `bmo-agency-client` and
  `receiver-client`.
- **The plumbing knows no route.** A route registers itself beside its own answer; adding one changes no
  file but its own.
- **No lookup table standing in for polymorphism.** A value that differs per kind of place or per
  language belongs to that kind or that language.
- **No hand-written parser for a general format.** TOML, YAML, JSON, HTTP headers, git's output formats
  where git offers a machine one, and their kin are read by a maintained library or by git's own
  machine-readable output.

## Language

- Everything in this repository is English: code, comments, strings, tests, documents, commit messages
  and branch names. No Korean in a code file or a test, written plainly or as escapes.
- **The words a person reads are this repository's own language pack,** never a console's: the screen's
  words in the console bundle's `client/i18n/`, one file to a locale (English, Korean, Japanese and Simplified
  Chinese). Code names them by key. Every pack file is recorded in
  `korean-ledger.json` with its count of Hangul lines; a code file the ledger does not name holds none.
- What the service answers is an English sentence for a log and a kebab-case code the screen shows in
  its pack's words (`docs/api.md`, 「Codes」). No model prompt is written here.
- No personal data: no user names, home directories, machine names, internal addresses, mail addresses or
  names of any agent (`PERSONAL-DATA.md`). What the service reaches comes from its settings, never from the
  code or a pack.

## Layout

- `Cargo.toml` is the only manifest at the root, one crate split into its own modules, and no directory
  is named after its parent.
- The console bundle stands in `client/`, a project of its own; the harness plugin's skill in `plugin/`.
- Tests live in `tests/`, one test target, `tests/main.rs`, each file of tests a module of it (bmo-chat's
  `docs/conventions.md`, 「Rust builds」); no test module stands in `src/`. The repository carries the
  import's test, the console face's test and the screen's select check there. The console bundle's browser tests
  stand in `client/tests/browser/`, declared in the client's manifest, over its dev host `client/dev-app/`; the
  other behaviour tests are deferred for now (README.md).

## The stages of a change

1. **Writing:** the only check is `cargo check --all-targets`, and for the bundle its typecheck, `bun run typecheck`
   in `client/`, which reads the screen and its build.
2. **Review:** read the whole diff against the document governing it, then `cargo fmt --all --check`
   and `cargo clippy --all-targets -- -D warnings`.
3. **Verification:** the tests touched, then the whole suite once, output written to a file and the
   file read. The behaviour tests are deferred, so the suite holds the import's test,
   the console face's test, which reads the served manifest through bmo-ui's own reading on the release
   `client/vendor/` holds, run by Bun, the screen's select check, the language pack's test, and the client's
   browser tests: the writing box's frame, and how the screen ends when the readings of its lists end.
