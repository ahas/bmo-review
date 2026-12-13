---
name: bmo-review
description: How the bmo-review tools read a commit's diff, open a review of a revision, write findings as comments on its lines, files or folders, and file a follow-up item into the job service.
---

# bmo-review

The review service reads the checkouts its settings name, as projects, always at a commit, never the work
tree. It keeps reviews: each a titled thread about one revision of one project, with comments on the whole
review, a folder, a file, a line or a range of lines of that revision. It files follow-up items into the job
service.

Call each tool of the `bmo-review mcp` server by its name with its JSON arguments. The server acts for the account
`--acting-account` names and answers within the projects that account's relations grant; started naming none, it
lists no project. Use one `authorName` for every review and comment you write, so a review's state follows who
answered whom.

## Reading a change

1. `review_projects`: the projects, each with `name`, `checkout`, `state` and `head`. Pick the project
   whose `checkout` holds the code at hand; every other tool takes its `projectName`. A project whose
   `state` is not `ready` cannot be read.

   ```
   review_projects {}
   ```

2. `review_commits` with `projectName`: commits newest first, back from `to` (default: HEAD), stopping
   before `from` when given. `from` and `to` together list a branch's commits since it left its base;
   `path` narrows to the commits that touched it. Page with `after` and `limit`.
3. `review_diff` with `projectName` and `commitId`: the commit, the files it touched and its patch against
   its first parent. `cut` true means the patch was cut at the size limit; the commit's `files` still lists
   every file.

## Writing a review

1. `review_reviews` with `projectName` and `revision` first: an open review of the same revision may
   exist; add to it instead of opening another.
2. `review_create` with `projectName`, `revision` (the commit's `id`), a `title` naming what was reviewed,
   and your `authorName`:

   ```
   review_create {"projectName": "<project>", "revision": "<commit id>", "title": "<title>", "authorName": "<your name>"}
   ```

3. `review_comment` with `reviewId`, `text` and `authorName`, once for each finding, on its exact place:
   `path` and `line` for one line, with `endLine` for a range; `path` alone for a whole file or folder;
   neither for the review as a whole. Lines count from 1 in the file at the review's revision, not in the
   work tree.
4. `review_review` with `reviewId` reads the review and its comments, oldest first; page with `after` and
   `limit`. Its `state` is `open` while the last comment is the author's, `answered` once someone else had
   the last word, and `closed` when closed.

## Filing a follow-up

`review_file_item` with `reviewId`, a `title`, a `brief` that reads on its own (what to change, where and
why, citing the review's comments it comes from) and the job service's `queueName`. The answer's `itemId` is
the item's number in the job service; the review keeps it in its `itemIds`.

## Refusals

An answer with `isError: true` is a refusal. Its text is JSON with `status`, `code` and `error`, the
service's English sentence. Match on `code`:

| Code | What to do |
|---|---|
| `not-found` | No project, revision, path or review at what you named. List again with `review_projects`, `review_commits` or `review_reviews`. |
| `unreadable-checkout` | The project's checkout is missing, not a git repository, or has no commits. Pick another project or report it. |
| `unknown-project`, `unknown-revision` | The project is not in the settings, or the revision is no commit of it. Use a `name` from `review_projects` and an `id` from `review_commits`. |
| `no-such-place` | The comment's path is no file or folder of the revision, or its lines lie off the file. Read the diff again and fix `path`, `line` or `endLine`. |
| `conflict` | The review's state does not allow the change. Read it with `review_review` and go on from its state. |
| `filing-refused` | The job service refused the item; its code and sentence are in the error. Fix the queue name or the fields and call again. |
| `upstream-failed` | The job service could not answer. Try once more, then report the sentence. |
| `bad-request` | The arguments are not the tool's shape. Fix what the sentence names and call again. |
| `unauthorized`, `failed` | The server's key or token is wrong, or the service failed. Report the sentence; do not retry. |
| no `code` | The service could not be reached. Report the sentence. |
