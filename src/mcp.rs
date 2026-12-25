//! `bmo-review mcp`: the harness plugin's MCP server on standard input and output (`docs/api.md`, 「The harness
//! plugin」). Each tool is a thin call of one route through the service's own client; the server lists them and
//! the OpenAPI document states them under `x-tools`, both from the one table here. The hosted tool
//! (`crate::tool`) answers its entries out of the same table, less the tools it marks the plugin's alone.

use std::future::Future;
use std::pin::Pin;

use bmo_app_mcp::{About, ClientFault, McpTool, Server};
use bmo_app_openapi::generated;
use schemars::generate::{Contract, SchemaGenerator};
use schemars::{JsonSchema, Schema};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::client::{ClientFailure, ReviewClient};
use crate::wire::{
  CommentQuery, CommitQuery, NewComment, NewFiling, NewReview, ProjectQuery, ReviewQuery, ReviewThread,
};

/// The plugin a harness takes the review service in, and the command that starts its MCP server.
pub const PLUGIN: &str = "bmo-review";
pub const MCP: &str = "bmo-review mcp";

/// What a harness does first with it, which the server tells a harness when it starts.
pub const ENTRY: &str = "A harness reads a change with review_diff, writes its findings with review_create and \
  review_comment, and files a follow-up item with review_file_item.";

/// What a tool's call came to short of the route's answer.
pub type ToolFailure = bmo_app_mcp::ToolFailure<ClientFailure>;

impl ClientFault for ClientFailure {
  fn answered(&self) -> Option<(u16, Option<(Value, &str)>)> {
    let Self::Answered { status, answer, .. } = self else {
      return None;
    };
    let error = answer.as_ref().map(|answer| (json!(answer.code), answer.error.as_str()));

    Some((*status, error))
  }
}

type Answering = Pin<Box<dyn Future<Output = Result<Value, ToolFailure>> + Send>>;
type Call = Box<dyn Fn(ReviewClient, Value) -> Answering + Send + Sync>;

/// One tool: its name, what it does, the route it calls, its input and output, and the call itself.
pub struct ReviewTool {
  pub name: &'static str,
  pub description: &'static str,
  /// The routes the tool calls, as their method and path.
  pub route: &'static str,
  input: fn(&mut SchemaGenerator) -> Schema,
  output: fn(&mut SchemaGenerator) -> Schema,
  call: Call,
  /// Whether the hosted tool answers it beside the plugin (`docs/api.md`, 「The hosted tool」).
  hosted: bool,
}

impl ReviewTool {
  /// The tool's input, its nested types referred to where `generator` keeps its definitions.
  pub fn input(&self, generator: &mut SchemaGenerator) -> Schema {
    (self.input)(generator)
  }

  /// The tool's output, referred to where `generator` keeps its definitions.
  pub fn output(&self, generator: &mut SchemaGenerator) -> Schema {
    (self.output)(generator)
  }

  /// Whether the hosted tool answers this tool as one of its entries.
  pub fn hosted(&self) -> bool {
    self.hosted
  }

  /// The tool's input and output, each a schema standing on its own with only the definitions it refers to.
  pub fn schemas(&self) -> (Map<String, Value>, Map<String, Value>) {
    (
      generated(Contract::Deserialize, |generator| self.input(generator)),
      generated(Contract::Deserialize, |generator| self.output(generator)),
    )
  }

  /// The tool kept to the harness plugin, never an entry of the hosted tool.
  fn plugin_alone(mut self) -> Self {
    self.hosted = false;
    self
  }

  /// Calls the tool's route through `client` with the tool's arguments.
  pub async fn call(&self, client: ReviewClient, arguments: Value) -> Result<Value, ToolFailure> {
    (self.call)(client, arguments).await
  }
}

/// A tool whose input is `I` and whose answer is `O`, calling `call` with the arguments read as `I`.
fn tool<I, O, F, Answer>(
  name: &'static str,
  description: &'static str,
  route: &'static str,
  call: F,
) -> ReviewTool
where
  I: DeserializeOwned + JsonSchema,
  O: Serialize + JsonSchema,
  F: Fn(ReviewClient, I) -> Answer + Send + Sync + 'static,
  Answer: Future<Output = Result<O, ClientFailure>> + Send + 'static,
{
  ReviewTool {
    name,
    description,
    route,
    input: I::json_schema,
    output: SchemaGenerator::subschema_for::<O>,
    call: Box::new(move |client, arguments| {
      let pending =
        serde_json::from_value::<I>(arguments)
          .map(|input| call(client, input))
          .map_err(|error| {
            ToolFailure::Arguments(format!("The arguments are not the shape this tool takes: {error}."))
          });

      Box::pin(async move {
        let answer = pending?.await.map_err(ToolFailure::Client)?;

        serde_json::to_value(answer).map_err(|why| ToolFailure::Arguments(why.to_string()))
      })
    }),
    hosted: true,
  }
}

impl McpTool for ReviewTool {
  type Client = ReviewClient;

  fn name(&self) -> &'static str {
    self.name
  }

  fn description(&self) -> &'static str {
    self.description
  }

  fn input(&self, generator: &mut SchemaGenerator) -> Schema {
    (self.input)(generator)
  }

  fn output(&self, generator: &mut SchemaGenerator) -> Schema {
    (self.output)(generator)
  }

  async fn call(&self, client: &ReviewClient, arguments: Value) -> Result<Value, Value> {
    (self.call)(client.clone(), arguments).await.map_err(|failure| failure.content())
  }
}

/// A project's commits, newest first.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Commits {
  project_name: String,
  /// The revision the list walks back from; HEAD where absent.
  #[serde(default)]
  to: Option<String>,
  /// An older revision the list stops short of, with its history.
  #[serde(default)]
  from: Option<String>,
  /// Only the commits that touched this path.
  #[serde(default)]
  path: Option<String>,
  /// The full hash of the last commit read; the page starts past it.
  #[serde(default)]
  after: Option<String>,
  /// 1 to 1,000; 100 where absent.
  #[serde(default)]
  limit: Option<u32>,
}

/// One commit of a project.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Diff {
  project_name: String,
  /// The commit, seven to sixty-four hex characters.
  commit_id: String,
}

/// One review, and a page of its comments.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Thread {
  review_id: i64,
  /// The id of the last comment read; the comments continue with newer ones.
  #[serde(default)]
  after: Option<i64>,
  /// 1 to 1,000; 100 where absent.
  #[serde(default)]
  limit: Option<u32>,
}

/// A comment to write on a review.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Commenting {
  review_id: i64,
  /// A file or folder of the review's revision; the whole review where absent or null.
  #[serde(default)]
  path: Option<String>,
  /// The first line it points at, from 1, with a file's path.
  #[serde(default)]
  line: Option<u32>,
  /// The last line of a range, past `line`.
  #[serde(default)]
  end_line: Option<u32>,
  text: String,
  author_name: String,
}

/// An item to file from a review into the job service.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Filing {
  review_id: i64,
  title: String,
  brief: String,
  /// The job service's queue the item goes into.
  queue_name: String,
}

/// The eight tools.
pub fn tools() -> Vec<ReviewTool> {
  vec![
    tool(
      "review_projects",
      "The projects that can be read: each checkout the settings name, with its state and HEAD.",
      "GET /projects",
      |client, query: ProjectQuery| async move { client.projects(&query).await },
    ),
    tool(
      "review_commits",
      "Commits, newest first, from a revision or between two, each with the files it touched.",
      "GET /projects/{projectName}/commits",
      |client, asked: Commits| async move {
        let query = CommitQuery {
          to: asked.to,
          from: asked.from,
          path: asked.path,
          after: asked.after,
          limit: asked.limit,
        };

        client.commits(&asked.project_name, &query).await
      },
    ),
    tool(
      "review_diff",
      "One commit and its diff against its first parent, the excluded files left out.",
      "GET /projects/{projectName}/commits/{commitId}",
      |client, asked: Diff| async move { client.commit(&asked.project_name, &asked.commit_id).await },
    ),
    tool(
      "review_reviews",
      "Reviews by project, revision and state, newest first.",
      "GET /reviews",
      |client, query: ReviewQuery| async move { client.reviews(&query).await },
    ),
    tool(
      "review_create",
      "Open a review of a revision of a project, under a title and the author's name.",
      "POST /reviews",
      |client, review: NewReview| async move { client.create_review(&review).await },
    ),
    tool(
      "review_review",
      "One review and its thread: the review, and a page of its comments, oldest first.",
      "GET /reviews/{reviewId}, GET /reviews/{reviewId}/comments",
      |client, asked: Thread| async move {
        let review = client.review(asked.review_id).await?;
        let query = CommentQuery {
          after: asked.after,
          limit: asked.limit,
        };
        let comments = client.comments(asked.review_id, &query).await?;

        Ok(ReviewThread { review, comments })
      },
    ),
    tool(
      "review_comment",
      "Comment on a review: on the whole, a folder, a file, a line, or a range of lines of its revision.",
      "POST /reviews/{reviewId}/comments",
      |client, asked: Commenting| async move {
        let comment = NewComment {
          path: asked.path,
          line: asked.line,
          end_line: asked.end_line,
          text: asked.text,
          author_name: asked.author_name,
        };

        client.create_comment(asked.review_id, &comment).await
      },
    ),
    tool(
      "review_file_item",
      "File an item from a review into the job service, in the queue named, with a title and a brief.",
      "POST /reviews/{reviewId}/filings",
      |client, asked: Filing| async move {
        let filing = NewFiling {
          title: asked.title,
          brief: asked.brief,
          queue_name: asked.queue_name,
        };

        client.create_filing(asked.review_id, &filing).await
      },
    )
    // A filing sets none of what a supervisor's own filing takes from its turn (docs/api.md, 「The hosted tool」).
    .plugin_alone(),
  ]
}

/// The MCP server, run on standard input and output until its harness closes them.
pub async fn serve(client: ReviewClient) -> Result<(), String> {
  let about = About {
    name: "bmo-review",
    version: crate::VERSION,
    instructions: ENTRY,
    input: || Contract::Deserialize,
    output: || Contract::Deserialize,
    missing: |name| format!("There is no tool {name}."),
  };

  bmo_app_mcp::serve(Server::new(about, client, tools())).await
}
