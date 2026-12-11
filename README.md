**English** | [한국어](README.ko.md) | [日本語](README.ja.md) | [简体中文](README.zh-CN.md)

# bmo-review

Code review over git checkouts as one service with its own API: the checkouts its settings name, each
read at a revision (its tree, its files, its commits and each commit's diff, a content search and a definition
search), reviews of a revision with their comments on its lines, files and folders, and items filed from a
review into the job service. Nothing is written to a checkout. A reader of the console sees only the projects the
account service's relation checks grant their account. The job service, the account service and the receiver are
reached only through the clients they publish, as `docs/api.md` lists.

The service publishes its own client (`bmo_review::client`), its OpenAPI document (`docs/openapi.json`, printed
by `bmo-review openapi`), and its harness plugin: the MCP server `bmo-review mcp` and the `bmo-review` skill
under `plugin/skills/`.

## Tests

The testbed's `personal-data` check holds the personal-data rule (`PERSONAL-DATA.md`). The repository carries
the import's test in `tests/import.rs`; and the console face's
test in `tests/screen.rs`, which reads the manifest the service serves through bmo-ui's own reading on the release
the client vendors, run by bmo-chat's `bmo-console-face` (Bun on the machine), and holds which credential each of
the service's routes takes; the console readers' test in `tests/owners.rs`, which holds over a stand-in account
service that a reader reads only the projects the store's relation checks grant their account, every one where it
grants every one, and nothing where no account service answers; and the screen's select check in `tests/choices.rs`, which holds that every value the
screen lets be chosen from a list stands in bmo-ui's one select. The console bundle carries two browser tests.
`client/tests/browser/composer-frame.test.ts` opens the screen in its dev host `client/dev-app/`, which relays to the
service at `BMO_DEV_REVIEW_ADDRESS` with `BMO_DEV_REVIEW_TOKEN` and does not start without them, over a stand-in of
the service and reads off the page, in both schemes, that the box a comment is written in has one frame among the
code at 1280 and in the modal at 360 and at 1280, that the modal asks before throwing written words away and closes
at once with none, and that its foot stays on a screen as short as a phone's with its keyboard up
(`docs/screen.md`, 「Reviewing」). `client/tests/browser/list-reads.test.ts` holds the same screen to how the readings
of its lists end: one line says there is no project where the projects read answers none the reader sees, the reason
and a read-again button stand where a read cannot be answered, and pressing that button reads the list again and
stands what answers where the loading display stood (`docs/screen.md`, 「Loading」, 「The explorer」). The testbed runs both in its browser lane as the client's manifest declares, and the bundle's
typecheck reads their types through `client/tests/tsconfig.json`.
The other behaviour tests are deferred: they are written and run here once the minimal services stand on the new
repositories, and `docs/inventory.md` lists what the old behaviour was held to. Until
they stand, the build check is `cargo check --all-targets` and the bundle's typecheck.

## Layout

| Folder | Holds |
|---|---|
| `src/` | The service, its client, its OpenAPI document and its MCP server, one crate split into its own modules |
| `migrations/` | The store, its tables made by these statements in order |
| `plugin/` | The harness plugin's skill, `bmo-review` |
| `tools/` | The hosted tool `code-review`: its manifest, its entries' schemas and its manual |
| `examples/` | The writer of the hosted tool's schemas, `cargo run --example tool_schemas` |
| `client/` | The console bundle: the code review screen, its own language pack in English, Korean, Japanese and Simplified Chinese, its build under `bundle/`, its dev host under `dev-app/` and its browser tests, a project of its own |
| `deploy/` | The service's user unit and the brain line |
| `docs/` | The canonical statements of what the service does, and its OpenAPI document |
| `tests/` | The import's test, the console face's test and the screen's select check |

At the root stand the Cargo manifest, `LICENSE`, `testbed.toml`, `install.toml`, `rustfmt.toml`, `CLAUDE.md`,
`PERSONAL-DATA.md`, `korean-ledger.json`, `settings.toml` and `settings.local.toml.example`, the example of the
local settings a deployment gives.

## The console bundle

`client/` holds the code review screen as a console bundle under bmo-ui's console plugin contract (bmo-ui
`docs/console-bundles.md`), built on the bmo-ui release bmo-chat's `shared-versions.toml` pins, whose file stands in
`client/vendor/` as the release verb wrote it. `bun run bundle` builds it into `client/dist/` with bmo-ui's bundle
build, and the build of a release builds it on the building machine and copies the folder into the release, so a
machine that deploys a packed artifact runs no Bun. The service serves it through
bmo-chat's `bmo-console-face` (`docs/api.md`, 「The console face」), and its words are its own pack under
`client/i18n/`. The same sources are typechecked as a Nuxt project; its types are generated from the OpenAPI
document by `bun run api`. The bundle's check is `bun install --frozen-lockfile && bun run typecheck` inside
`client/`.

## Documents

| Document | States |
|---|---|
| `docs/code-review.md` | The code review: the projects, the revision read, the fence and exclusions, search, reviews, comments and filing |
| `docs/screen.md` | The console screen's shape |
| `docs/api.md` | The routes, their answers and codes, the events, the calls to other units, the client, the harness plugin, the hosted tool, the console face and the settings |
| `docs/openapi.json` | The same routes, bodies and tools as the OpenAPI 3.1 document generated from the service's types |
| `docs/inventory.md` | What this repository takes from the old repository, with each set's count and source |
| `PERSONAL-DATA.md` | What may never stand in this repository: a person's name, address, path, device or network details, a room member's, a company's, or a line of an actual conversation, and the check that holds it |

## Version

The version is the set's, read off the git tags when a build is made; the crate's manifest version is a
placeholder that never moves. A version moves only at a release the owner declares (`docs/api.md`, 「Versions」).
