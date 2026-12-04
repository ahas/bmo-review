//! Writes the hosted tool's schemas into its folder, each entry's input as `<entry>.json` and its output as
//! `<entry>.output.json` beside the manifest (`docs/api.md`, 「The hosted tool」): `cargo run --example
//! tool_schemas`. The repository's test holds the files kept there to what this writes.

use std::path::Path;

use bmo_review::tool::{TOOL, entries, schema_files};

fn main() {
  let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools").join(TOOL);

  for entry in entries() {
    let (input, output) = schema_files(&entry);

    for (file, text) in
      [(format!("{}.json", entry.name), input), (format!("{}.output.json", entry.name), output)]
    {
      std::fs::write(folder.join(&file), text)
        .unwrap_or_else(|why| panic!("{file} could not be written: {why}"));
    }
  }
}
