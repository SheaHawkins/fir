//! fir: drive coding harnesses from the command line over the Agent Client Protocol.

mod acp;
mod diff;

use clap::{Parser, Subcommand};

use crate::acp::Harness;

#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Review the current branch against a base branch.
    Diff {
        /// The branch to compare against.
        base: String,
        /// The coding harness that performs the review.
        #[arg(long, value_enum, default_value_t = Harness::Claude)]
        agent: Harness,
    },
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Diff { base, agent } => diff::run(&base, agent).await,
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory as _;

    #[test]
    fn cli_is_well_formed() {
        super::Cli::command().debug_assert();
    }
}
