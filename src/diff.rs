//! `fir diff`: review the current branch against a base branch with a coding harness.

use std::io::Write as _;
use std::path::Path;
use std::process::Command;

use anyhow::{Context as _, Result, bail};

use crate::acp::{self, Event, Harness};

/// Reviews everything that changed since the current branch left `base`, including
/// uncommitted edits to tracked files.
pub(crate) async fn run(base: &str, harness: Harness) -> Result<()> {
    let root = git(&["rev-parse", "--show-toplevel"])?;
    let merge_base = git(&["merge-base", base, "HEAD"])
        .with_context(|| format!("could not find a common ancestor with `{base}`"))?;
    let diff = git(&["diff", &merge_base])?;

    if diff.is_empty() {
        println!("No changes against {base}.");
        return Ok(());
    }

    eprintln!("Reviewing changes against {base} with {harness:?}…");
    let stop = acp::prompt(
        harness,
        Path::new(&root),
        review_prompt(base, &diff),
        print_event,
    )
    .await
    .with_context(|| format!("could not run the {harness:?} agent"))?;
    println!();
    eprintln!("Done ({stop:?}).");
    Ok(())
}

fn print_event(event: Event) {
    match event {
        Event::Message(text) => {
            print!("{text}");
            // Best effort: a failed flush only delays output.
            let _ = std::io::stdout().flush();
        }
        Event::Thought(_) => {}
        Event::ToolCall(title) => eprintln!("\n› {title}"),
        Event::Denied(title) => eprintln!("\n✗ denied: {title}"),
    }
}

fn review_prompt(base: &str, diff: &str) -> String {
    format!(
        "Review the changes on the current branch relative to `{base}`. The full diff is \
         below. You may read other files in the repository for context, but do not modify \
         anything.\n\n\
         Report bugs, risky changes and anything unclear, most important first, with file \
         and line references. If the change looks good, say so briefly.\n\n\
         ```diff\n{diff}\n```\n"
    )
}

/// Runs a git command and returns its trimmed stdout.
fn git(args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .args(args)
        .output()
        .context("failed to run git")?;
    if !output.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8(output.stdout)
        .context("git produced non-UTF-8 output")?
        .trim()
        .to_owned())
}

#[cfg(test)]
mod tests {
    use super::review_prompt;

    #[test]
    fn prompt_includes_base_and_diff() {
        let prompt = review_prompt("main", "+fn added() {}");
        assert!(prompt.contains("relative to `main`"));
        assert!(prompt.contains("```diff\n+fn added() {}\n```"));
        assert!(prompt.contains("do not modify"));
    }
}
