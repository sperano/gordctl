# gordctl

`gordctl`, a terminal client of Gordon's web API on its token
listener (see sperano/gordon's DEPLOYMENT.md, "API tokens (native
clients)"): the inbox, the board, the chats and the task
pages are read over GraphQL (`/api/graphql`); a task page follows the
task's event stream (`/api/tasks/{id}/events`, server-sent events read
with `reqwest` and `eventsource-stream`) for its new entries, its live
run and the asks' replies as they stream; the reply box sends to the
ask lane (or any mode the task takes) from the terminal.

## Installing it

Each [release](https://github.com/sperano/gordctl/releases) carries a
`gordctl-<version>-<target>.tar.gz` archive for macOS arm64
(`aarch64-apple-darwin`), Linux amd64 (`x86_64-unknown-linux-gnu`) and
Linux arm64 (`aarch64-unknown-linux-gnu`), and `SHA256SUMS`, their
SHA-256 sums. An archive holds the binary, the licence and the
completions of bash, zsh and fish:

```sh
version=0.1.0 target=aarch64-apple-darwin
base=https://github.com/sperano/gordctl/releases/download/v$version
curl -fsSLO "$base/gordctl-$version-$target.tar.gz" -O "$base/SHA256SUMS"
shasum -a 256 -c --ignore-missing SHA256SUMS   # Linux: sha256sum -c --ignore-missing SHA256SUMS
tar -xzf "gordctl-$version-$target.tar.gz"
install -m 755 "gordctl-$version-$target/gordctl" ~/.local/bin/
```

The completion scripts are in its `completions/` directory: copy
`gordctl.bash` to `~/.local/share/bash-completion/completions/gordctl`,
`_gordctl` to a directory of zsh's `$fpath`, `gordctl.fish` to
`~/.config/fish/completions/`. `gordctl completions <shell>` prints the
same scripts. A macOS binary downloaded with a browser is quarantined:
`xattr -d com.apple.quarantine ~/.local/bin/gordctl` (`curl` sets no
quarantine). From a checkout instead: `cargo install --locked --path .`.

## Running it

Mint a token in the web app (Settings, API tokens), then:

```sh
mkdir -p ~/.config/gordctl
echo 'https://<token listener host>' > ~/.config/gordctl/server
install -m 600 /dev/stdin ~/.config/gordctl/token <<< 'gordon_pat_...'
gordctl
```

The server URL is read from `--server` (or `GORDON_URL`), else
`$XDG_CONFIG_HOME/gordctl/server` (`~/.config/gordctl/server`). The
token is read from `GORDON_TOKEN`, else the file `--token-file` (or
`GORDON_TOKEN_FILE`) names, else `$XDG_CONFIG_HOME/gordctl/token`
(`~/.config/gordctl/token`). It is a bearer secret: the client refuses
plain `http` but to a loopback host unless `--allow-http` is passed.

Before it takes the terminal (or sends an `ask`), `gordctl` reads the
project list once: a missing or malformed setting, a token Gordon
refuses or a server it cannot reach exits 1 with one message naming the
setting to fix. `gordctl --version` prints its version.

### Keys

| Where | Keys |
| --- | --- |
| everywhere | `Ctrl+C` quit |
| screens | `1`/`i` inbox, `2`/`b` board, `3`/`c` chats, `r` reload, `?` the screen's keys, `q` quit |
| lists | `j`/`k` or arrows move, `PgUp`/`PgDn`, `g`/`G` first/last, `Enter` open |
| board | `p` pick the project (type to filter), `[` / `]` previous / next project (every project first) |
| task page | `a` (or `m`) reply box, `j`/`k` scroll, `PgUp`/`PgDn`, `G` back to the tail, `Tab` next pane (thread, run, details), `d` details pane (or back to the thread), `Esc` back |
| task details | `j`/`k` (or `PgUp`/`PgDn`, `G`) select a pull request or related task, `Enter` open it, `p` open the pull request (the selected one, else the newest), `o` open the task's web page, `y` copy its link |
| reply box | `Enter` send, `Tab` next mode (the task's `messageModes`, ask first when it takes one), `Alt+Enter` or `Ctrl+J` new line, `Esc` close (asks first when text is typed) |
| confirm dialog | `y`/`Enter` yes, `n`/`Esc` no |
| picker | type to filter, arrows or `Ctrl+N`/`Ctrl+P` move, `Tab` mark (several choices), `Enter` choose, `Esc` cancel |

The details pane shows the task's status, mode, agent, effort,
priority, tags, flags, snooze, open blockers and cost, its pull
requests, its related tasks by kind (parents, subtasks, blocked by,
blocking, related) and its runs with how they ended. A terminal at
least 120 columns wide shows it beside the thread; a narrower one
shows it in place of the thread while it has the focus. `Enter` on a
related task opens its page; `Esc` goes back through the tasks visited
that way, then to the list the first was opened from.

The browser is opened with `open` on macOS, `xdg-open` elsewhere. The
task's web page and its link are under the web app's URL, which is not
the token listener's: pass `--web-url` (or set `GORDON_WEB_URL`), e.g.
`--web-url https://gordon.example`; without it `o` and `y` say so. A
link is copied with an OSC 52 escape sequence, which works over ssh
but needs a terminal that accepts it (tmux: `set -g set-clipboard on`).

The status line names the keys taken now; `?` lists them all, from the
same key map the keys are handled by. Its notices are marked `•` info,
`✓` success or `✗` error, shown at least 2 s before a newer one replaces
them, then 6 s in all (15 s for an error). The screens need at least
80x24; a smaller terminal shows a message instead. `NO_COLOR` set to
anything but empty draws without colours.

The inbox and the board are read again every 30 s while shown (they
have no stream). A task page reads up to five transcript pages, then
follows the stream after the last entry; it reconnects as the web app
does (3 s, doubling to 30 s, a 429's `Retry-After` honoured) and stops
on a refused token, a task gone or an event it cannot read (`r` reads
the page again). A send that fails without an answer keeps its text and
its idempotency key, so `Enter` retries it and Gordon decides it once;
editing the text or changing the mode before the retry takes a new key.

### The ask lane from a shell

```sh
gordctl ask --task 151 'why does the board skip archived projects?'
gordctl ask --project gordon 'where is the lease fenced?'
gordctl ask --global 'what failed overnight?'
```

`ask` sends one `ASK` message, prints the reply as its drafts stream
(without its control characters, so no escape sequence reaches the
terminal) and
exits 0 once the reply is recorded; it exits 1 on a refusal (the refused
command's notice), a task that takes no ask, a stream that ends, or no
reply within `--timeout` seconds (600 by default). The reply followed is
the first ask reply recorded after the message, so a second ask sent to
the same task at the same moment may be printed instead.

## Checks

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The tests use an in-process fake server (`wiremock`), never a live
Gordon. Every GraphQL operation the client sends is validated against
`schema/`, a copy of Gordon's schema at the commit in `schema/VERSION`
(see AGENTS.md for refreshing it).

## Releases

A tag `vX.Y.Z` pushed to GitHub runs `.github/workflows/release.yml`:
it fails unless the tag is `v` followed by `Cargo.toml`'s `version`,
runs the tests, builds the three targets natively (the Linux ones on
Ubuntu 22.04, for its older glibc) and publishes the release with the
archives, `SHA256SUMS` and generated notes. To cut one:

1. Open a pull request that sets `version` in `Cargo.toml` and runs
   `cargo check` (so `Cargo.lock` follows), and merge it.
2. Tag the merged commit and push the tag:

   ```sh
   git switch main && git pull --ff-only
   git tag -a v0.2.0 -m 'gordctl 0.2.0'
   git push origin v0.2.0
   ```

A run that failed on a runner fault is re-run from the Actions tab. One
that failed on the tagged commit (a version that does not match, a
failing test or build) published nothing: delete the tag
(`git tag -d vX.Y.Z && git push origin :refs/tags/vX.Y.Z`) and push it
again on the fixed commit. Once a release is published its version is
spent: fix forward with the next one.

## Not done yet

- Task commands beyond messages (start, cancel, merge when green,
  relations, subtask approvals), creating a task, search.
- Markdown is shown as its text; imported HTML is reduced to text.
- The run pane shows the newest followed run only.
- The details pane follows the stream for the status, mode and agent
  only; the rest is as last read (`r` reads it again).
