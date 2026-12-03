# fir

Drive the coding agent you already use from the command line. fir talks to agents over
the [Agent Client Protocol](https://agentclientprotocol.com) (ACP), so the same command
works with Claude Code, Codex, Gemini CLI and OpenCode.

```sh
fir diff main
```

This reviews everything that changed on your branch since it left `main`, including
uncommitted edits, and streams the agent's review to your terminal. The agent can read
and search the repository but cannot edit files or run commands.

## Install

From source, with [rustup](https://rustup.rs) installed (the pinned Rust toolchain
installs itself):

```sh
cargo install --git https://github.com/SheaHawkins/fir
```

Prebuilt binaries for Linux, Windows and macOS (x86_64 and arm64) are attached to each
[CI run](https://github.com/SheaHawkins/fir/actions/workflows/ci.yml).

## Agents

Pick one with `--agent` (default: `claude`). Log in to the agent once on its own first;
fir uses your existing login.

| `--agent`  | Needs                                                       |
| ---------- | ----------------------------------------------------------- |
| `claude`   | [Node.js](https://nodejs.org) 22+, and Claude Code login    |
| `codex`    | [Node.js](https://nodejs.org) 20+, and Codex login          |
| `gemini`   | [Gemini CLI](https://geminicli.com) with ACP support (`--acp`) |
| `opencode` | [OpenCode](https://opencode.ai)                             |

Claude Code and Codex don't speak ACP themselves, so fir runs their official adapters
through `npx`. The first run downloads the adapter. fir also needs `git` on your `PATH`.

## Usage

```sh
fir diff main                      # review with Claude Code
fir diff main --agent codex        # review with Codex
fir diff origin/main > review.md   # keep just the review; progress goes to stderr
```

## Development

```sh
cargo test                                  # unit tests
cargo fmt --all --check                     # formatting
cargo clippy --all-targets -- -D warnings   # lints
cargo deny check                            # advisories and licenses (cargo install cargo-deny)
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for style and commit conventions.

## License

[MIT](LICENSE)
