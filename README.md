# gordctl

`gordctl`, a terminal client of Gordon's web API on its token
listener (see sperano/gordon's DEPLOYMENT.md, "API tokens (native
clients)"): the inbox, the board, the chats, the notifications and
the task pages are read over GraphQL (`/api/graphql`); a task page follows the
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

The tab bar shows the host, clipped to the room the tabs leave, then a
tab per screen; an unread count past 99 shows as `99+`.

| Where | Keys |
| --- | --- |
| everywhere | `Ctrl+C` quit |
| screens | `1`/`i` inbox, `2`/`b` board, `3`/`c` chats, `4` notifications, `5` image builds, `6` pods, `7` limits, `/` search, `r` reload, `?` the screen's keys, `q` quit |
| inbox and board | `j`/`k` or arrows move, `PgUp`/`PgDn`, `g`/`G` first/last, `Enter` open, `x` the selected task's commands, `f` filter, `F` clear the filter, `n` new task form, `N` quick add, `v` approve or reject the selected task's proposal |
| notifications | `j`/`k` or arrows move, `PgUp`/`PgDn`, `g`/`G` first/last, `Enter` open, `m` mark every notification listed read (no filter) |
| chats | `j`/`k` or arrows move, `Enter` open |
| filter line | type to narrow the list, `Enter` keep, `Esc` put back the filter the edit started from |
| search | type the query, arrows or `Ctrl+N`/`Ctrl+P` move, `PgUp`/`PgDn`, `Enter` open, `Esc` back to the list |
| board | `p` pick the project (type to filter), `[` / `]` previous / next project (every project first) |
| board columns | `h`/`l` or `←`/`→` previous / next column; the list keys move within the column |
| builds | `j`/`k` or arrows move, `PgUp`/`PgDn`, `g`/`G` first/last, `Enter` the build's output, `x` cancel the build |
| build output | `j`/`k` scroll, `PgUp`/`PgDn`, `g` top, `G` tail, `x` cancel the build, `Esc` back to the builds |
| pods | `j`/`k` or arrows move, `PgUp`/`PgDn`, `g`/`G` first/last, `Enter` the pod's task |
| limits | `j`/`k` scroll, `PgUp`/`PgDn`, `g`/`G` top/bottom |
| task page | `a` (or `m`) reply box, `o` the page's links (`Enter` opens one), `x` the task's commands, `s` its settings, description and relations, `j`/`k` scroll, `PgUp`/`PgDn`, `G` back to the tail, `Tab` next pane (thread, run, details), `d` details pane (or back to the thread), `R` choose the run shown, `Esc` back (from a full-screen run pane: back to both panes) |
| task subtasks | on a task with subtasks or proposals, or that is one: `v` approve or reject proposals, `t` the subtask tree |
| subtask tree | `j`/`k` or arrows move, `PgUp`/`PgDn`, `g`/`G` first/last, `Enter` open the subtask, `v` approve or reject proposals, `Esc`/`t` back to the page |
| task details | `j`/`k` (or `PgUp`/`PgDn`, `G`) select a pull request or related task, `Enter` open it, `p` open the pull request (the selected one, else the newest), `w` open the task's web page, `y` copy its link |
| run pane | `o` fold or unfold every tool call and result, `f` full screen, `/` search, `n`/`N` next/previous match, `g`/`Home` its start |
| search box | type the text, `Enter` search, `Esc` close |
| reply box | `Enter` or `Ctrl+Enter` send, `Tab` next mode (the task's `messageModes`, ask first when it takes one), `Alt+Enter`, `Shift+Enter` or `Ctrl+J` new line, `Ctrl+G` edit in `$VISUAL` (else `$EDITOR`, else `vi`), `Esc` close (the text is kept) |
| editing | arrows, `Ctrl+B`/`F`/`P`/`N` move; `Ctrl`/`Alt`+arrows or `Alt+B`/`F` by word; `Home`/`End` or `Ctrl+A`/`E` the line; `Ctrl+Home`/`End` the text; `Backspace`/`Delete`, `Ctrl+W`/`Alt+D` a word, `Ctrl+U`/`K` to the line's start/end |
| new task form | `Tab`/`Shift+Tab` next/previous field, `←`/`→` or `Space` change a choice, `Enter` save, `Ctrl+S` save and start (or ask), `Alt+Enter` or `Ctrl+J` new line in the description, `Esc` close (asks first when text was typed) |
| quick add | type the line, `Enter` save, `Ctrl+S` save and start (or ask), `Esc` close (asks first when text was typed) |
| confirm dialog | `y`/`Enter` yes, `n`/`Esc` no |
| snooze date | type a date (`YYYY-MM-DD`) or a number of days, `Enter` snooze, `Esc` cancel |
| picker | type to filter, arrows or `Ctrl+N`/`Ctrl+P` move, `Tab` mark (several choices), `Enter` choose, `Esc` cancel |
| description editor | type the Markdown, `Enter` (or `Alt+Enter`, `Ctrl+J`) new line, `Ctrl+S` save, `Ctrl+G` edit in `$VISUAL` (else `$EDITOR`, else `vi`), `Esc` close (asks first when changed) |
| relation finder | type a task id or words, arrows or `Ctrl+N`/`Ctrl+P` move, `Enter` relate, `Esc` cancel |
| project picker | `Ctrl+F` add to or remove from the favourites, `Ctrl+A` archive or bring back |

`/` searches every project's tasks (closed ones included) for the
words typed, in their title or description, once the typing pauses
for 250 ms; an answer to an older query is dropped, and the first 50
tasks found are shown. `Enter` opens the task chosen, and `Esc` on its
page comes back to the search. A query that is a task id (`12` or
`#12`) opens that task directly on `Enter`, unless a task found was
chosen with the arrows.

`n` opens the new task form: the project (the board's, else the
first), a title, a description, what Gordon's `newTaskOptions`
offers the project (mode, ops target, agent, effort, cores, memory,
account, auto merge), each at the project's default until changed, and
the local and manual steps flags, off until set. `N` opens the quick-add line: Gordon reads it
(`parseQuickAdd`) once the typing pauses for 150 ms, and its reading
(project, title, fields, relations, problems) is shown under it; only
a line whose reading is shown and has no problem is saved. A line
naming no `+project` goes to the board's. A saved task is only
stored: the form follows `createTaskOutcome` until Gordon created it,
then opens it (found by its title in its project, as `createTask`
answers no id), or stays with the reason Gordon gave. The task keeps
one idempotency key until Gordon decides it, so a save after a lost
answer resends that key and never creates two tasks; after a lost
answer, a save in another project asks first. `Esc` once saved closes
the form and leaves the task to Gordon. Attachments are not sent.

`f` filters the inbox or the board by the tasks already read, as
typed: a word must be in the title (or be the task's id), `+project`,
`@agent`, `#tag` and `status:review` (`waiting_on_you`,
`ready-to-merge`, ...) keep the tasks with that field, several values
of one field keep a task with any of them, and every word and field
must match, case ignored. The list's title shows the filter and how
many of the tasks read it keeps while it is set; each list keeps its
own filter across its reads and the board's projects.

### Task commands

`x` on a task page, or on a selected inbox or board row, reads the task
and lists the commands its state takes: start (with a choice of agent
when the task has none), cancel, restart a failed run, re-review the
pull request, merge it now (a task ready to merge whose auto merge is
off, at the head Gordon found ready), merge when green (or stop it),
run the post-merge steps, turn fixing review suggestions on or off,
move to another project (one of Gordon's `moveProjects`, offered to an
open task with no live agent run and no open pull request), close as
done or as won't do, delete (any task neither archived nor deleted).
Cancelling, closing, merging, post-merge steps and deleting ask first,
naming the task. A move, a relation or a delete done reads the task's
page again. Gordon
queues each command and decides it later: the status line says it is
stored, then whether it was done, changed nothing or was refused, with
Gordon's reason. A command whose answer was lost is sent again under the
same idempotency key when chosen again, so it is decided once.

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
120x30; a smaller terminal shows a message instead. `NO_COLOR` set to
anything but empty draws without colours.

The board shows its status columns side by side when each gets at
least 28 cells, and one list of them otherwise; a card shows its
priority, open blockers, tags and agent (and its project on the board
of every project). The project picker lists the favourites (`★`) first
and the archived projects last. The board's project is remembered
between runs in `$XDG_STATE_HOME/gordctl/project`
(`~/.local/state/gordctl/project`).

The inbox and the board are read again every 30 s while shown (they
have no stream), the notifications every 30 s on every screen; the
selection stays on the same task, or at its place in its column when
the task is gone. A task page reads up to five transcript pages, then
follows the stream after the last entry; it reconnects as the web app
does (3 s, doubling to 30 s, a 429's `Retry-After` honoured) and stops
on a refused token, a task gone or an event it cannot read (`r` reads
the page again). The reply box moves and deletes by grapheme, so an accented letter,
a flag or a wide character is one step and lines up in its cell. A
paste is taken as text (bracketed paste): its newlines never send. The
text left unsent when the box closes or the page is left is kept per
task while `gordctl` runs; `a` brings it back. `Ctrl+G` hands the text
to the editor, the terminal given back when it exits; an editor that
fails or exits non-zero leaves the box's text as it was.
A send that fails without an answer keeps its text and
its idempotency key, so `Enter` retries it and Gordon decides it once;
editing the text or changing the mode before the retry takes a new key.

The thread and the description are rendered, not shown as source:
Markdown (headings, emphasis, inline code, code blocks, lists, task
lists, quotes, links, tables) and imported HTML (`descriptionFormat`
`HTML`, Vikunja comments) go through one renderer, wrapped to the pane
(code blocks are kept as written) and without their control characters.
A link shows its text; `o` (the run pane not focused) lists the page's
links, bare URLs included, and opens the chosen one with `open` (macOS)
or `xdg-open`: only `http` and `https` links are opened. Each entry is
rendered once per width.

### Subtasks and proposals

An agent's subtasks start as proposals that wait for the owner's go.
The details pane of the parent lists them (`agentSubtasks`) with what
became of each, the proposals each waits for and the wake the agent
waits for; a subtask's own page names its parent and its proposal's
state (`ownProposal`). `v` decides the proposals waiting: the parent's
page offers its agent's (all marked, `Tab` unmarks one) and a proposal's
own page its own; `v` on an inbox or board row (the inbox's awaiting
approval section) reads that task's own proposal first. Then approve
or reject, then a confirm naming the proposals and their parent: the
decision is sent on the parent (`approveSubtasks`, `rejectSubtasks`,
with the ids shown) and followed as the task commands are. Once Gordon
decided it, the page is read again.

`t` shows the parent's subtasks as a tree of their blocked-by edges
(`taskGraph`) in place of the page's panes: each subtask under the
first subtask it waits for (the others named under it; a blocked-by
cycle no root reaches comes last), with its status, the scheduler's
state and its last message. `Enter` opens the selected subtask, `Esc`
from it comes back to the parent's page; `r` reads the tree again.

### Task settings, description and relations

`s` on a task page reads the task and lists the settings it takes, each
with its value now: its agent, mode (do, or ops with a target), account,
cores and memory, priority, tags and snooze, ending the snooze when
it has one, its description, and adding or removing a relation. Only the choices Gordon gives for the task are offered
(`agents`, `opsTargets`, `accountChoices`, `coreChoices`,
`memoryChoices`, the tags that exist), and a setting with none is left
out. A closed task takes only its priority, its tags, the end of its
snooze and its description, a deleted one the end of its snooze and its
description, an archived one only the end of its snooze, and a
live agent run keeps its
agent and mode. Relations are changed on an open task. The account, cores and memory offer `default` (none
chosen: Gordon's default); cores and memory are chosen one after the
other and sent together. Tags are a picker of several choices: the
task's are marked, `Tab` marks or unmarks one, and `no tags` clears
them. A snooze lasts 1, 3, 7, 14 or 30 days, until no open task blocks
it (when one does), or until a date typed: the start of that day in the
local time zone, or a number of days from 1 to 365.

The agent, mode, account, cores and memory are queued commands and
followed as the task commands are (stored, then done, unchanged or
refused). The priority, tags and snooze are written at once: the
details pane shows the task Gordon answers.

The description opens in an editor as Markdown, which is what Gordon
stores once it is edited. An imported HTML description is converted
first, as the web app converts it (its blocks, lists, quotes, code,
tables, links and inline formatting kept, Markdown syntax in its text
escaped so it shows as before; where the web app's text would not
render as the HTML showed, gordctl's differs), and the editor says so; saved
unchanged, nothing is sent, so an HTML description is never rewritten
unasked. `Ctrl+S` reads Gordon's description again first: when it
changed since the editor opened, the editor asks before overwriting
it. A description is at most 16 KiB.

A relation is added in two steps: its kind (parent, subtask, blocked
by, blocking, related), then the other task, found by its id or by
words searched in every project as `/` searches; a line that is a task
id relates that task unless a task found was chosen with the arrows. A
relation to itself, one the task holds already or the opposite of one
it holds is not sent, with the reason. Removing lists every relation by
kind. Both are queued `setRelation` commands, followed as the others.

### The run pane

A task with runs shows a run pane below its thread: one stored stream
(a run, or a retry of it) at a time, the live one by default, the
newest otherwise. `R` lists every stream with its run's family, agent
and state and how it ended (exit, duration, head), and the runs Gordon
holds no output of. A live run follows its tail as it streams;
scrolling up stops following and `G` follows again. A finished run
opens at its start and is read by pages of 200 events (`runEvents`) as
it is scrolled; at most five pages are held (six while the oldest holds
the top row shown), the farthest dropped and read again when scrolled
back to. A tool call or result shows one line, with the lines it hides; `o` shows every input and output in full (each
event's text up to 8192 characters). `/` searches the events held, not
the pages dropped or not read yet; the title shows the match and the
count. A run's start or end in the thread reads the runs again.
### Notifications

The tab bar counts the unread notifications on every screen (a task
entering waiting on you or ready to merge; at most one unread per
task). The notifications screen lists the newest 50, newest first;
`Enter` opens the task. Opening a task's page marks its listed
notifications read, as does a new one arriving for the page shown; `m`
marks every one listed read (and the older ones past the list's end).

A new notification can alert, as the config file
`$XDG_CONFIG_HOME/gordctl/config.toml` (`~/.config/gordctl/config.toml`)
says; it is off without one:

```toml
[notifications]
# off (the default), bell, osc9 or osc777
alert = "osc9"
```

`bell` rings the terminal's bell; `osc9` (iTerm2, kitty, WezTerm,
Ghostty) and `osc777` (rxvt-unicode, foot, WezTerm, Ghostty) ask the terminal for a desktop notification naming the task
(or how many arrived). What was already unread when the client started
never alerts, nor does one read before the next poll. tmux passes the
bell on but not the OSC sequences. A value or key the file does not
know stops the client before it starts, naming the file.

### Operations screens

`5` shows the image builds: the BuildKit builders' latest probes, then
each (image, environment) queue's running build, pending builds and
last finished ones. They come from Gordon's `builds` subscription,
which the token listener serves over server-sent events like the web
listener: the screen follows it while shown (reconnecting as the task
page does) and ends it when left. `Enter` opens the selected build's
output, the stream Gordon stored from its Kelos Task's pods, read again
every 3 s until it ends (the newest 5000 lines are kept). `x` cancels a
queued, waiting or running build after a confirmation; Gordon queues
the cancel and decides it later, so the status line says it is stored,
then whether the build was cancelled, had already finished, was not
found, or image builds are off. A cancel whose answer was lost is sent
again under the same key when chosen again.

`6` shows the agents' live pods: what each is for, its phase,
readiness and restarts, and its CPU and memory use against its limits
(no use without metrics-server). `Enter` opens a run's task. The screen
and its key are hidden when Gordon names no pods namespace (status
`OFF`). `7` shows each subscription account's limits (the limit stops
its runs met, and its provider's share used of each window when Gordon
holds the account's token) and GitHub's rate limit budgets. Every time
on these screens is in the local time zone.

The pods are read again every 10 s and the limits every 30 s while
shown, each read once the one before answered.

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

- New tags (the tag picker offers the tags
  that exist); a new task's attachments, and its relations in the form (quick add sets them).
- The description editor does not attach pasted images (the web app's
  does), and Gordon's `editDescription` takes no version to check, so a
  change landing between the editor's check and its write is
  overwritten.
- A proposal approved but not created yet cannot be rejected from here
  (the web app's "rejectable"), and a proposal's cores and memory are
  neither shown nor changed.
- The run pane shows an agent's Markdown as its text.
- The run pane folds every tool call and result at once, not one by one,
  and searches only the events it holds.
- The details pane follows the stream for the status, mode and agent
  only; the rest is as last read (`r` reads it again).
