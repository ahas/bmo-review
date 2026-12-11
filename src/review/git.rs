//! git, run in a worker's checkout (`docs/code-review.md`, 「How git is called」): an argument list with no
//! shell, pathspecs taken literally, output read up to a cap and the run lasting until git ends.

use std::path::Path;
use std::process::Stdio;

use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};

use crate::http::Refused;

/// The cap a run takes where it names none.
pub const OUTPUT_CAP: usize = 64 * 1024 * 1024;

// The exit code a run stands under when it was ended by a signal or could not be run: a failure, and one a
// search reads as a run that did not finish.
const ENDED: i32 = 255;
// How much is read from the output at a time.
const CHUNK: usize = 64 * 1024;

/// One run's end: its exit code, what it wrote, and whether the cap left the rest unread.
#[derive(Debug)]
pub struct Run {
  pub code: i32,
  pub out: Vec<u8>,
  pub cut: bool,
  /// Why git could not be run or waited for, where it could not; a run git itself ended with a failing code has
  /// none.
  pub failure: Option<String>,
}

impl Run {
  fn failed(why: impl std::fmt::Display) -> Self {
    Self {
      code: ENDED,
      out: Vec::new(),
      cut: false,
      failure: Some(why.to_string()),
    }
  }

  pub fn ok(&self) -> bool {
    self.code == 0
  }

  /// A refusal naming `what` where git could not be run or waited for; a run that ended with a failing code is the
  /// caller's to read.
  pub fn ran(&self, what: &str) -> Result<(), Refused> {
    match &self.failure {
      Some(why) => Err(Refused::failed(format!("git {what} could not be run: {why}"))),
      None => Ok(()),
    }
  }

  /// The output as text, a byte that is no UTF-8 read as the replacement character.
  pub fn text(&self) -> String {
    String::from_utf8_lossy(&self.out).into_owned()
  }
}

/// How reading the output ended.
enum Read {
  /// The output closed: git is done writing.
  Closed,
  /// The cap was reached; `cut` where more stood beyond it.
  Capped { cut: bool },
}

/// One git command in `root`, its output read up to `cap` bytes and the run waited for until git ends. A run
/// that reached its cap is ended there and stands as a success. The run is the caller's future: dropping it, as
/// a request whose caller left is dropped, ends git at once.
pub async fn git(root: &Path, args: &[&str], cap: usize) -> Run {
  let mut command = Command::new("git");

  command
    .args(["--no-pager", "--literal-pathspecs", "-c", "core.quotePath=false"])
    .args(args)
    .current_dir(root)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .env("GIT_OPTIONAL_LOCKS", "0")
    .env("GIT_TERMINAL_PROMPT", "0")
    .env("LC_ALL", "C")
    .kill_on_drop(true);

  let mut child = match command.spawn() {
    Ok(child) => child,
    Err(why) => return Run::failed(format!("git did not start: {why}")),
  };
  let Some(mut stdout) = child.stdout.take() else {
    end(&mut child).await;
    return Run::failed("git gave no output to read");
  };
  let mut out = Vec::new();
  let mut chunk = vec![0; CHUNK];
  let read = loop {
    let count = match stdout.read(&mut chunk).await {
      Err(why) => {
        end(&mut child).await;
        return Run::failed(format!("git's output could not be read: {why}"));
      }
      Ok(0) => break Read::Closed,
      Ok(count) => count,
    };
    let room = cap - out.len();

    if count >= room {
      out.extend_from_slice(&chunk[..room]);
      break Read::Capped { cut: count > room };
    }

    out.extend_from_slice(&chunk[..count]);
  };

  match read {
    Read::Capped { cut } => {
      end(&mut child).await;
      Run {
        code: 0,
        out,
        cut,
        failure: None,
      }
    }
    Read::Closed => {
      let code = match child.wait().await {
        Ok(status) => status.code().unwrap_or(ENDED),
        Err(why) => {
          end(&mut child).await;
          return Run::failed(format!("git could not be waited for: {why}"));
        }
      };

      Run {
        code,
        out,
        cut: false,
        failure: None,
      }
    }
  }
}

async fn end(child: &mut Child) {
  let _ = child.kill().await;
}
