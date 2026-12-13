# The review service's boundary

Every route this service answers, its events, its codes, the calls it makes, its harness plugin, its console
face and its settings. What the code review does is `docs/code-review.md`, and the screen is
`docs/screen.md`; this document says how it is asked. The OpenAPI 3.1 document, `docs/openapi.json`, states the
same routes, bodies and tools as JSON Schemas generated from the service's own types; `bmo-review openapi` prints
it. A change to anything here changes this document and that one in the same commit; what moves the version is
「Versions」.

## Conventions

The common wire format and the API design rules are bmo-chat's `docs/conventions.md`; this service keeps them.

- **Every route needs `Authorization: Bearer <token>`,** the service token (`[server] token`) or a unit's own
  key (「Who calls」); a missing one is answered 401 `unauthorized`. An empty token in the settings matches no
  bearer. The token lets a caller in and reaches no project by itself: a call reads within the reach of the account it names in `Acting-Account`
  (「Whose projects a reader sees」).
- **Every route is answered again under `/screen`,** the console's prefix (「The console face」), to the console
  credential (`[console] token`) or the console's key (「Who calls」) and held there to the screen's role and owner
  key, as the console face guards it, except the reads of the events (「Events」). A route answers under the prefix as it
  answers at its own path, but that a reader reads only the projects the account service's relation checks grant their account (「The console face」, 「Whose projects a
  reader sees」). Where no console face stands, nothing is answered under the prefix.
- **Bodies are JSON, both ways, with field names in camelCase.**
- **Times are integers of epoch milliseconds,** each field ending in `At`, and a commit's time is `at`.
- **A failure** is a non-2xx answer whose body is `code`, a kebab-case code a caller matches on, and `error`, an
  English sentence for a log (「Codes」).
- **A page** is `items` and `more`, whether anything stands past the last item. A list takes `limit`, 1 to 1,000
  and 100 where absent, and `after`, the cursor each route states: the next page is asked with the last item's
  cursor.
- **A project** is named by the name the settings give it, `projectName`; **a revision** by
  seven to sixty-four hex characters, resolved to the full hash (`docs/code-review.md`, 「How revisions are
  accepted」), HEAD where left out or empty; **a path** by names joined by `/` relative to the repository, the
  empty path being the whole repository.

## Health

`GET /health` answers `ready`, `reason` (null while ready) and `version`. A service that answers has its store
open and migrated.

## Projects

| Route | Query | Answer |
|---|---|---|
| `GET /projects` | `after`, `limit` | a page of projects, in name order |
| `GET /projects/{projectName}/tree` | `revision`, `path`, `after`, `limit` | a page of tree entries |
| `GET /projects/{projectName}/files/{filePath}` | `revision` | a file |
| `GET /projects/{projectName}/commits` | `to`, `from`, `path`, `after`, `limit` | a page of commits, newest first |
| `GET /projects/{projectName}/commits/{commitId}` | | a commit with its diff |
| `GET /projects/{projectName}/matches` | `q`, `revision`, `after`, `limit` | a page of matches |
| `GET /projects/{projectName}/definitions` | `name`, `path`, `revision`, `after`, `limit` | a page of definitions |

- **A project:** `name`, `checkout` (the absolute path the settings name), `state` (`ready`, `missing`, `not-git`,
  `no-commits` or `git-failed`), `head` (HEAD's full hash, null unless `ready`), `branch` (the branch HEAD names,
  null where it names none or the project is not `ready`), `uncommittedCount` (the tracked files' uncommitted
  changes) and `error` (why git could not be run in the checkout, null unless `git-failed`). The cursor is the last
  project's `name`. Every project the settings name that the caller sees stands, an unreadable one with its state.
- **A tree entry:** `path`, `kind` (`file`, `folder`, `link` or `submodule`), `byteCount` (a file's bytes, null
  otherwise) and `pinnedRevision` (a submodule's revision, null otherwise). The entries are every one under
  `path`, at any depth, in path order, the excluded ones left out; the cursor is the last entry's `path`, and
  `limit` here reaches up to the tree ceiling. A `path` that is no folder of the revision is answered
  `not-found`.
- **A file:** `path`, `revision` (the full hash), `byteCount`, `text` (null for a binary file), `lineCount` and
  `cut` (true where the body ceiling cut it). `filePath` stands as the rest of the route's path, its slashes as
  they are.
- **A commit:** `id` (the full hash), `shortId`, `subject`, `authorName`, `at`, `files` (the paths it touched
  against its first parent, the excluded ones left out), `diff` and `cut`. In a list `diff` is null and `cut`
  false; read alone, `diff` is the patch over its files and `cut` true where the diff ceiling cut it. The list
  walks back from `to`, HEAD where absent, and stops short of `from` and its history where it is given; with
  `path`, only the commits that touched it stand. The cursor is the last commit's `id`. `commitId` is a revision
  as above.
- **A match:** `path`, `line` and `text`, the line cut to the match line ceiling. `q` is the words, taken
  literally and ignoring case; empty words, words past the search ceiling, or words holding a NUL or a line break
  are answered `bad-request`.
- **A definition:** `name`, `path`, `line`, `text` and `kind` (`function`, `method`, `class`, `interface`, `type`,
  `enum`, `const`, `struct`, `trait`, `module`, `macro` or `re-export`), ordered and capped as `docs/code-review.md`
  「Search」 states. `path` is the reader's file, which orders the answer and names the language whose keywords
  are no name; a `name` the search does not take is answered `not-a-name`. A name nothing declares answers an
  empty page.
- **The cursor of matches and definitions** is the count of items already read, since a search keeps nothing to
  key on; `more` is true where items stand past the page or a ceiling or the time cut the search.
- **A project the settings do not name,** or one the caller does not see, is answered `not-found`, and so is a
  revision that resolves to no commit of it; a checkout that cannot be read is answered `unreadable-checkout`, its
  state in the sentence.

## Reviews

| Route | Body or query | Answer |
|---|---|---|
| `GET /reviews` | query `projectName`, `revision`, `state`, `after`, `limit` | a page of reviews, newest first |
| `POST /reviews` | `projectName`, `revision`, `title`, `authorName` | 201, the review |
| `GET /reviews/{reviewId}` | | the review |
| `PATCH /reviews/{reviewId}` | `state` | the review |
| `GET /reviews/{reviewId}/comments` | query `after`, `limit` | a page of comments, oldest first |
| `POST /reviews/{reviewId}/comments` | `path?`, `line?`, `endLine?`, `text`, `authorName` | 201, the comment |
| `POST /reviews/{reviewId}/filings` | `title`, `brief`, `queueName` | 201, the filing |

- **A review:** `id`, `projectName`, `revision` (the full hash), `title`, `state` (`open`, `answered` or
  `closed`), `authorName`, `commentCount`, `itemIds` (the job service's items filed from it, oldest first),
  `createdAt` and `changedAt`. The list's cursor is the last review's `id`, and each filter given narrows it.
- **Opening a review** resolves the revision in the project's checkout; a project the settings do not name, or
  one the caller does not see, is refused `unknown-project`, a revision that resolves to no commit
  `unknown-revision`, and a checkout that cannot be read `unreadable-checkout`. The title and the author's name are refused `bad-request` where empty or past
  their ceilings.
- **Changing a review** is a change of its state, `open` or `closed`; a move its states do not allow, `answered`
  among them, is refused `conflict` (`docs/code-review.md`, 「Its states」).
- **A comment:** `id`, `reviewId`, `path` (null for the whole review), `line` and `endLine` (null where it points
  at no lines; `endLine` null for one line), `excerpt` (the lines it points at, copied from the review's
  revision, null where it points at none), `text`, `authorName` and `createdAt`. The list's cursor is the last
  comment's `id`.
- **Commenting** judges the place against the review's revision: `line` without `path`, `endLine` without `line`,
  or an `endLine` not past `line` is `bad-request`; a path that is no file or folder of the revision that may be
  shown, lines on a folder, lines past the file's last, or lines on a file with no body is `no-such-place`. The
  text and the author's name are refused `bad-request` where empty or past their ceilings. A comment moves the
  review's state as its states say, and is kept on a closed review.
- **A filing:** `id`, `reviewId`, `itemId` (the number the job service answered) and `createdAt`. Filing
  creates the item in the job service (「Calls this service makes」); the job service's refusal is answered
  `filing-refused`, its code and sentence in this service's sentence, and a job service that cannot be reached
  or fails `upstream-failed`.
- **An unknown review,** or a review of a project the caller does not see, is answered `not-found`; a list leaves
  out the reviews of the projects the caller does not see.

## Events

`GET /events` is the service's one stream, as server-sent events, or a page of them to a reader asking
`Accept: application/json`.

- **An event** is `id` (the event number, which only grows), `kind`, `at` and `data`, the member as a GET answers
  it. Its SSE `id` is its number and its SSE `event` its kind.
- **Narrowing:** `kinds`, a comma-separated list of kinds, and `reviewId`, the events of one review (a review's
  own and those of its comments and filings).
- **Resuming:** `after` or the `Last-Event-ID` header, the number of the last event read. The service keeps the
  last 1,000 events in its store; a resume from before them is answered 410 `gone`, and the reader reads the
  collections again.
- **A page** takes `after` and `limit`. The stream says a comment line every fifteen seconds.
- **What a reader hears** is the events of the reviews of the projects they see: a page, and the part of a stream
  read from the store, by the projects they see as it is read; each event a stream hears live, by the projects
  they see as it is heard.
- **A reader the console names by an owner key** is judged by that account's own relations alone, as the
  `viewer` relations it holds on the repositories of the projects (「Whose projects a reader sees」), and by no role:
  the call stands outside the screen's guard of role like the console's own read, and an `Owner-Role` it names is
  ignored. It hears the events of the projects it holds, and is answered 403 `forbidden` where it holds none; a
  call at the route's own path names its account in `Acting-Account` and hears none of them where it names none.
- **The console's own read** is `/screen/events` with the console's credential or key and no owner key, as the
  console follows the stream for notices and counts; it stands outside the screen's guard of role and owner key,
  and an `Owner-Role` it names is ignored. It hears every event where the account service answers that
  `system:root` holds `viewer` on `review/stream:events`, and is answered 403 `forbidden` where it answers no, or
  does not answer, or no account service is named. The service writes `system:root` as `owner` of
  `review/stream:events` to the account service as it starts, asking again until the account service takes it.
- **A stream ends when the service is told to stop,** so a stop waits on no reader; the reader resumes with the
  number of the last event it read.

| Kind | When | `data` |
|---|---|---|
| `review.created` | a review was opened | the review |
| `review.changed` | a review's state moved, or a comment or a filing was added to it | the review |
| `comment.created` | a comment was written | the comment |
| `filing.created` | an item was filed from a review | the filing |

## Codes

| Status | Code | When |
|---|---|---|
| 400 | `bad-request` | the body, the query or the path is not the shape the route takes; the sentence names what is wrong |
| 401 | `unauthorized` | no bearer, or one that is neither the route's own token nor taken as a unit's key |
| 403 | `forbidden` | a unit's key does not hold what the call needs (「Who calls」); under `/screen`, the console's call names no role that opens the screen; or, on the events, the reader holds no project, or the console's own read is not granted by the account service |
| 404 | `no-route` | no route answers the method and path |
| 404 | `not-found` | nothing stands at the project, the revision, the path or the review the request names, or the caller does not see its project |
| 409 | `conflict` | the review's states do not allow the change |
| 410 | `gone` | the events since the number asked for are no longer kept |
| 422 | `unreadable-checkout` | the project's checkout is missing, not in a git repository or without commits |
| 422 | `unknown-project` | a review names a project the settings do not name |
| 422 | `unknown-revision` | a review names a revision that resolves to no commit of the project |
| 422 | `no-such-place` | a comment's place is no file or folder of the revision that may be shown, or its lines lie off the file |
| 422 | `not-a-name` | the definition search does not take the word |
| 422 | `filing-refused` | the job service refused the item |
| 500 | `failed` | the service failed; the sentence is the failure |
| 502 | `upstream-failed` | the job service could not be reached or failed, or, for a call naming an account or under a unit's key, the account service |

## Who calls

- **The service token** is let in at the routes' own paths and **the console credential** under `/screen`, neither
  judged by a relation of its own.
- **Any other bearer is a unit's key,** where an account service is named, judged by its `POST /callers/check`
  before the route: `viewer` to read and `editor` otherwise on `review/screen:*`; `GET /health` asks `viewer` on
  `review/health:root`; `GET /events` naming no account asks `viewer` on `review/stream:events` and is then the
  console's own read; under `/screen` the key also needs `editor` on `review/console:root`, the console's own.
- **A call naming a person is asked twice and both must hold:** the unit's own line on the object, and the same
  `for` that account. The person is the one `Acting-Account` names, or `Owner-Key` where it names none, and under
  `/screen` the one `Owner-Key` names. A key naming no person is refused everywhere else.
- A key that holds nothing of the call, or that the account service does not know, is 403 `forbidden`; where the
  account service does not answer, 502 `upstream-failed`.
- **The service's designed relations** stand in `relations.toml`; the service declares the whole list under its
  key (`env/identity/review.token` under the data root) each time it starts (`PUT /relations/designed`), asking
  again while the account service does not answer.

## Calls this service makes

Each unit is reached only through the client it publishes, at the base address the settings name, and its
contract is that unit's own document. A call goes under this service's own key first and, where the unit refuses
it (401 or 403), once more with the token the settings name; the account service is sent the token as the bearer
and the key in `Caller-Key`, and asked again without it where refused. The hosted tool calls under the agency's
key (`env/identity/agency.token`) first.

- **bmo-job,** through `bmo-job-client`, taken from its checkout beside this one: `POST /items` for a filing, with the caller's `title`,
  its `brief` as the item's `goal`, its `queueName`, and as `labels` the review's `reviewId`, `projectName` and `revision`; this service
  reads the item's `id`.
- **The account service,** through `bmo-web-client`, taken from its checkout beside this one: `POST /relations/checks`,
  as the deployment's own caller, for a call naming an account; this service asks `viewer` on
  `agency/repository:<name>` for each project the settings name and reads which of them the store grants the account
  (「Whose projects a reader sees」). What it answered is kept two seconds at most per account, and a call it has
  not answered in five seconds counts as not answered. It also asks `POST /relations/check` for the console's own
  read of the events, and writes `PUT /relations` once as it starts (「Events」). It asks `POST /callers/check`
  for a call under a unit's key and declares its relations with `PUT /relations/designed` (「Who calls」).
- **The receiver,** through `receiver-client`, taken from its checkout beside this one: `GET /acting-account`
  with the session's holder as `supervisor`, from the hosted tool alone, before each call (「The hosted tool」);
  the tool reads the `account` the holder acts as.
- **git,** run in a project's checkout as `docs/code-review.md` 「How git is called」 states, reading only.
- **Its own store,** the SQLite file the settings name, migrated from `migrations/` at start.

## The client

`bmo_review::client` is the service's own client: one method for each route, sending and reading the bodies of
`bmo_review::wire`, which the routes answer in and the OpenAPI document is generated from, and a failure read
back as its status, code and sentence. It carries the contract and no caller's policy.

## The harness plugin

The plugin is `bmo-review`: the MCP server `bmo-review mcp` starts on standard input and output, and the skill
`plugin/skills/bmo-review/SKILL.md`. The server reaches the service at the address and with the token the
settings name (`http://` and `server.listen`, `server.token`), or those `--address` and `--token` give, and
names the account `--acting-account` gives in every call's `Acting-Account` header, so it reads within that
account's reach; started naming none, it reaches no project. Each tool is a thin call of one route through the
client; a tool's failure is the error shape with the status, or the sentence alone where nothing answered.

The deployment registers no external server with the tool host: the host hands an external server no session's
holder, so its calls would name no account. A session reaches the service through the hosted tool, which names
the holder's account in every call (「The hosted tool」); the deployment takes back a registration an earlier
release put.

| Tool | Route | Input | Output |
|---|---|---|---|
| `review_projects` | `GET /projects` | `after?`, `limit?` | a page of projects |
| `review_commits` | `GET /projects/{projectName}/commits` | `projectName`, `to?`, `from?`, `path?`, `after?`, `limit?` | a page of commits |
| `review_diff` | `GET /projects/{projectName}/commits/{commitId}` | `projectName`, `commitId` | the commit with its diff |
| `review_reviews` | `GET /reviews` | `projectName?`, `revision?`, `state?`, `after?`, `limit?` | a page of reviews |
| `review_create` | `POST /reviews` | `projectName`, `revision`, `title`, `authorName` | the review |
| `review_review` | `GET /reviews/{reviewId}`, `GET /reviews/{reviewId}/comments` | `reviewId`, `after?`, `limit?` | `review` and `comments`, a page of its comments |
| `review_comment` | `POST /reviews/{reviewId}/comments` | `reviewId`, `path?`, `line?`, `endLine?`, `text`, `authorName` | the comment |
| `review_file_item` | `POST /reviews/{reviewId}/filings` | `reviewId`, `title`, `brief`, `queueName` | the filing |

The skill tells a harness how to use the tools: it reads a change with `review_diff`, writes its findings with
`review_create` and `review_comment`, and files a follow-up item with `review_file_item`.

## The hosted tool

The service's verbs also stand as a tool of the tool host, `code-review`, in `tools/code-review/`: its manifest,
an input and an output schema for each entry, and its manual. The executable is the service's own binary, run
as `bmo-review tool`, one process for each call under the host's call protocol 1: it reads the call from standard
input and writes the tool result to standard output. The entries stand under the namespace `bmo` and ask the
capability `room.tools`, so every supervisor's session lists them; the account a call acts for is resolved for each
call, as below, and never by the listing.

**Its entries** are the harness plugin's tools by the same names, inputs and outputs, each the same thin call
of one route through the client: `review_projects`, `review_commits`, `review_diff`, `review_reviews` and
`review_review` read and change nothing; `review_create` and `review_comment` write into this service's store
alone. A refusal is the error shape the plugin answers, as the tool result's text marked as an error.

**`review_file_item` is not an entry of the hosted tool.** A filing makes an item in the job service under this
service's own caller, carrying the review's three labels and nothing else: no room, no person who asked, no
filer's account, no work order and no repository it is checked against. A supervisor files an item through its
own filing, which sets each of those from its turn; the filing stays a tool of the harness plugin alone.

**Who may call it: any session, acting within the reach its holder's account is granted.** Before any entry calls
the service, the tool asks the receiver's `GET /acting-account` for the session record's `holderName`, the name the
session's issuer wrote and no argument can change, and reads the `account` the holder acts as:

- the call goes on naming that account in the `Acting-Account` header, so the service reads within the account's
  own reach, answered by the account service's relation checks (「Whose projects a reader sees」); a holder the
  store grants nothing is answered within an empty reach, not refused;
- a session naming no holder, a receiver that is not named, and a receiver that cannot be asked (a holder it
  refuses, an unreachable receiver) are each refused with the sentence saying which, and the service is not
  called;
- no entry takes an argument naming a person, an account or an owner, and the tool holds no permission rule of its
  own: who a holder reaches is the store's answer, not the tool's.

A call reads the deployment's settings from the data root the record's variable `BMO_DATA_DIR` names: the
built-in defaults, then that root's `env/review.toml`, the file each release links as `settings.local.toml`; the
environment is not read. It reaches the service at `http://` and `server.listen` and the receiver at
`receiver.address`, both under the tool host's key first, then with `server.token` and `receiver.token`.

The deployment places the tool once the release is laid, copying the binary, the manifest, the manual and the
schemas into `tools/code-review/.placed/`, and registers that folder with the tool host under the service
`bmo-review`, allowing `room.tools`, once the service is up; a removal takes it back. The manual is handed to a
session with its first call of an entry.

## The console face

The code review screen is a console bundle under bmo-ui's console plugin contract (bmo-ui
`docs/console-bundles.md`), which states the manifest, the bundle's files, the layer a bundle is built on and the
guard of every route a console reaches. The service serves its console face through bmo-chat's `bmo-console-face`
crate (bmo-chat `docs/console-face.md`), which assembles the manifest from the service's declaration, answers the
bundle's files and guards them and the screen's routes as the contract states. This section names only what the
review chooses within it.

- **The bundle.** Named `code`, its title the word `code.title.screen` and a review icon, its one screen under
  `/code`, relayed as the service `review` with its calls under the prefix `/screen`, its entry standing in the
  console sidebar's `application` section, among the applications a reader works in, since each reader sees the
  projects their account is granted.
- **Its readers.** Every reader holding an owner key, the account the console names with `Owner-Key`; the screen's
  role only opens the screen, it is no reach of its own. A review or a comment is signed with the name its writer
  gives, never the account.
- **Whose projects a reader sees.** The service asks the account service's relation checks for the account
  `Owner-Key` names: one `viewer` on `agency/repository:<name>` for each project the settings name, and a project
  stands in the reader's reach where the store answers allowed. The store's own rules decide who holds the relation,
  through the users, the organisation units and the ownership written there, so the service holds no permission
  rule of its own and asks nothing of any role. Every route under the prefix holds a reader to it (「Projects」,
  「Reviews」, 「Events」). Where the settings name no account service, or name one whose token is empty, a reader
  naming an account sees no project; where it refuses or does not answer, the call is answered `upstream-failed`,
  which the screen says in its pack's words. A call at a route's own path names the account it acts for in the
  `Acting-Account` header and reads within that account's reach; a call naming no account, or one that is no
  account's id, reaches no project.
- **What it reads.** The event stream (「Events」), under the prefix like every call the screen makes. No
  notice a console raises, no WebSocket, no share page, no sidebar count, no other service called and no route
  relayed outside the prefix.
- **Its files.** The folder `bun run bundle` builds in `client/` with bmo-ui's bundle build (`[console] folder`),
  read once at start: the module `review.js`, the stylesheet `review.css`, the chunks they load and the words
  `words.json`, each locale file of `client/i18n/` under the locale's code, beside the layer that build wrote.
  A folder the face cannot be built from, or an empty console credential, leaves the service with no console
  face: the console's routes answer 404 and nothing is answered under the prefix.
- **How a deployment reaches it.** `bmo-review console-reach` prints, from the settings, one JSON object:
  `address`, the service's base address as a console calls it (`http://` and `[server] listen`),
  `consoleToken`, the console credential, and `token`, the service token. The testbed's console probe runs it
  (bmo-testbed `docs/declaration.md`, `[deploy.console]`).
- **The screen's routes.** Every route under `/screen`, held to the manifest's role for a call carrying the
  console credential, and then to this document's own terms. The screen says a failure by its code in its own
  pack's words, as `code.error.<code>`.

## Settings

The settings are read at start in layers, each overriding the one before: the defaults, which are the
repository's own `settings.toml` built into the binary; then `settings.toml` and `settings.local.toml` where they
stand in the settings folder, the one `BMO_REVIEW_SETTINGS` names, else the folder above the one holding the
binary (a deployment's root); then `BMO_REVIEW_<TABLE>__<KEY>` in the environment.

| Table | Key | What it is |
|---|---|---|
| `server` | `listen` | where the service answers, as `host:port` |
| `server` | `token` | the service token, the bearer a caller of the routes at their own paths presents where it has no key of its own |
| `store` | `path` | the SQLite file the reviews, comments, filings and events stand in |
| `projects` | a list of `name`, `checkout` | the projects: each checkout that can be read, under the name it is asked by |
| `job` | `address`, `token` | bmo-job's base address and the token it takes |
| `account` | `address`, `token` | the account service's base address and the token it takes, asked which projects a reader reaches; an empty address or token asks no account service and no reader sees a project |
| `receiver` | `address`, `token` | the receiver's base address and the token it takes, asked by the hosted tool alone for the account a call acts for; an empty address leaves every call of the tool refused |
| `console` | `token` | the console credential; empty, the console reaches nothing |
| `console` | `folder` | the folder the console bundle's build writes, read from where the process starts where it is relative |
| `limits` | `file_bytes`, `binary_probe` | the body ceiling, and how far into a file a NUL marks it binary |
| `limits` | `tree_entries`, `diff_bytes` | the most entries a tree page holds, and the diff ceiling |
| `limits` | `search_query`, `search_per_file`, `search_total` | the content search's ceilings |
| `limits` | `definition_scan_per_file`, `definition_per_file`, `definition_total` | the definition search's ceilings |
| `limits` | `match_line` | how much of a matched line comes back |
| `limits` | `excerpt` | how much of the lines a comment points at it keeps |
| `limits` | `title`, `comment`, `author_name` | the ceilings of a review's title, a comment's text and an author's name |

## Versions

The version is the set's, read off the git tags when a build is made, as bmo-chat's `docs/conventions.md`
「Versions」 states: the testbed hands it to the build as `BMO_VERSION`, and the health, the MCP server and
`bmo-review --version` answer it. The crate's manifest version and the OpenAPI document's `info.version` are a
placeholder that never moves. A version moves only at a release the owner declares, which tags the commit and
makes none; a commit, a deploy or a change to this document's routes, fields, codes, events, tools or settings
moves none. A deployment is told apart by its
commit. A sibling unit is taken from its checkout by path, never pinned to a version.
