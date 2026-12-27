//! The key map: every key the app takes, by layer (screen, reply box,
//! dialog, help), with what it does in words. `App::key` resolves keys
//! through it and the help overlay and the status line's hints are drawn
//! from it, so what is shown and what is done cannot disagree.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::newtask::Entry;
use super::picker::{Pick, Picker};
use super::thread::TaskView;
use super::{App, Modal, Screen};

/// What a key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    Inbox,
    Board,
    Chats,
    Notifications,
    MarkAllRead,
    Builds,
    Pods,
    Limits,
    Reload,
    Search,
    Help,
    Down,
    Up,
    PageDown,
    PageUp,
    First,
    Last,
    Open,
    PrevProject,
    NextProject,
    PickProject,
    PrevColumn,
    NextColumn,
    Favorite,
    Archive,
    Commands,
    Settings,
    Filter,
    ClearFilter,
    Keep,
    Back,
    Pane,
    Details,
    OpenPr,
    OpenWeb,
    CopyLink,
    Reply,
    Links,
    Send,
    NextMode,
    NewLine,
    Edit,
    Delete,
    Close,
    Yes,
    No,
    Toggle,
    Choose,
    CancelBuild,
    Runs,
    Fold,
    Expand,
    Find,
    NextMatch,
    PrevMatch,
    NewTask,
    QuickAdd,
    Save,
    SaveSend,
    NextField,
    PrevField,
    NextChoice,
    PrevChoice,
    /// Decide proposals: the go or the no-go.
    Decide,
    /// Open or close the subtasks' dependency view.
    Graph,
}

/// A key: its code and the Ctrl and Alt it is pressed with (Shift is
/// part of the character).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub code: KeyCode,
    pub mods: KeyModifiers,
}

/// The Ctrl key opening the reply box's text in `$VISUAL` or `$EDITOR`.
pub const EDITOR_KEY: char = 'g';

/// The Ctrl key saving a new task and sending its first message: a
/// start, or the description asked of the ask lane.
pub const SEND_KEY: char = 's';

/// The modifiers a key is told apart by.
const CHORD: KeyModifiers = KeyModifiers::CONTROL.union(KeyModifiers::ALT);

const fn plain(code: KeyCode) -> Key {
    Key {
        code,
        mods: KeyModifiers::NONE,
    }
}

const fn ch(c: char) -> Key {
    plain(KeyCode::Char(c))
}

const fn ctrl(c: char) -> Key {
    Key {
        code: KeyCode::Char(c),
        mods: KeyModifiers::CONTROL,
    }
}

impl Key {
    /// Whether the press k is this key.
    pub fn matches(&self, k: &KeyEvent) -> bool {
        self.code == k.code && self.mods == k.modifiers & CHORD
    }

    /// The key as the help names it.
    pub fn label(&self) -> String {
        let name = match self.code {
            KeyCode::Char(' ') => "Space".into(),
            KeyCode::Char(c) => c.to_string(),
            KeyCode::Enter => "Enter".into(),
            KeyCode::Esc => "Esc".into(),
            KeyCode::Tab => "Tab".into(),
            KeyCode::BackTab => "Shift+Tab".into(),
            KeyCode::Backspace => "Backspace".into(),
            KeyCode::Left => "←".into(),
            KeyCode::Right => "→".into(),
            KeyCode::Up => "↑".into(),
            KeyCode::Down => "↓".into(),
            KeyCode::PageUp => "PgUp".into(),
            KeyCode::PageDown => "PgDn".into(),
            KeyCode::Home => "Home".into(),
            KeyCode::End => "End".into(),
            other => format!("{other:?}"),
        };
        let mut out = String::new();
        if self.mods.contains(KeyModifiers::CONTROL) {
            out.push_str("Ctrl+");
        }
        if self.mods.contains(KeyModifiers::ALT) {
            out.push_str("Alt+");
        }
        out + &name
    }
}

/// Keys and what they do.
#[derive(Debug, Clone, Copy)]
pub struct Binding {
    pub keys: &'static [Key],
    pub action: Action,
    pub help: &'static str,
    /// Named on the status line (by its first key).
    pub hint: bool,
}

impl Binding {
    /// Every key of the binding, as the help names them.
    pub fn keys_label(&self) -> String {
        self.keys
            .iter()
            .map(Key::label)
            .collect::<Vec<_>>()
            .join("/")
    }
}

/// A titled group of bindings.
#[derive(Debug)]
pub struct Section {
    pub title: &'static str,
    pub bindings: &'static [Binding],
}

impl Section {
    /// The hints of the section: "key help" of each hinted binding.
    pub fn hints(&self) -> impl Iterator<Item = String> + '_ {
        self.bindings
            .iter()
            .filter(|b| b.hint)
            .map(|b| format!("{} {}", b.keys[0].label(), b.help))
    }
}

const fn bind(keys: &'static [Key], action: Action, help: &'static str) -> Binding {
    Binding {
        keys,
        action,
        help,
        hint: false,
    }
}

const fn hint(keys: &'static [Key], action: Action, help: &'static str) -> Binding {
    Binding {
        keys,
        action,
        help,
        hint: true,
    }
}

/// The keys taken everywhere, dialogs and the reply box included.
pub static ALWAYS: Section = Section {
    title: "Everywhere",
    bindings: &[bind(&[ctrl('c')], Action::Quit, "quit")],
};

/// The keys of every screen while no box or dialog is open.
const SCREEN_KEYS: [Binding; 11] = [
    bind(&[ch('1'), ch('i')], Action::Inbox, "inbox"),
    bind(&[ch('2'), ch('b')], Action::Board, "board"),
    bind(&[ch('3'), ch('c')], Action::Chats, "chats"),
    bind(&[ch('4')], Action::Notifications, "notifications"),
    bind(&[ch('5')], Action::Builds, "image builds"),
    bind(&[ch('6')], Action::Pods, "pods"),
    bind(&[ch('7')], Action::Limits, "limits"),
    bind(&[ch('r')], Action::Reload, "reload"),
    hint(&[ch('/')], Action::Search, "search"),
    hint(&[ch('?')], Action::Help, "help"),
    hint(&[ch('q')], Action::Quit, "quit"),
];

/// The keys of every screen while no box or dialog is open.
pub static SCREENS: Section = Section {
    title: "Screens",
    bindings: &SCREEN_KEYS,
};

/// The keys of every screen while Gordon lists no pods: the pods' key
/// (`SCREEN_KEYS[5]`) left out.
pub static SCREENS_NO_PODS: Section = Section {
    title: "Screens",
    bindings: &[
        SCREEN_KEYS[0],
        SCREEN_KEYS[1],
        SCREEN_KEYS[2],
        SCREEN_KEYS[3],
        SCREEN_KEYS[4],
        SCREEN_KEYS[6],
        SCREEN_KEYS[7],
        SCREEN_KEYS[8],
        SCREEN_KEYS[9],
        SCREEN_KEYS[10],
    ],
};

/// The moves of a list of builds or pods.
const LIST_MOVES: [Binding; 6] = [
    bind(&[ch('j'), plain(KeyCode::Down)], Action::Down, "next"),
    bind(&[ch('k'), plain(KeyCode::Up)], Action::Up, "previous"),
    bind(&[plain(KeyCode::PageDown)], Action::PageDown, "page down"),
    bind(&[plain(KeyCode::PageUp)], Action::PageUp, "page up"),
    bind(&[ch('g'), plain(KeyCode::Home)], Action::First, "first"),
    bind(&[ch('G'), plain(KeyCode::End)], Action::Last, "last"),
];

/// The builds screen's keys.
pub static BUILDS: Section = Section {
    title: "Builds",
    bindings: &[
        LIST_MOVES[0],
        LIST_MOVES[1],
        LIST_MOVES[2],
        LIST_MOVES[3],
        LIST_MOVES[4],
        LIST_MOVES[5],
        hint(&[plain(KeyCode::Enter)], Action::Open, "output"),
        hint(&[ch('x')], Action::CancelBuild, "cancel the build"),
    ],
};

/// A build output's keys.
pub static BUILD_OUTPUT: Section = Section {
    title: "Build output",
    bindings: &[
        bind(&[ch('k'), plain(KeyCode::Up)], Action::Up, "scroll up"),
        bind(
            &[ch('j'), plain(KeyCode::Down)],
            Action::Down,
            "scroll down",
        ),
        bind(&[plain(KeyCode::PageUp)], Action::PageUp, "page up"),
        bind(&[plain(KeyCode::PageDown)], Action::PageDown, "page down"),
        bind(&[ch('g'), plain(KeyCode::Home)], Action::First, "top"),
        hint(&[ch('G'), plain(KeyCode::End)], Action::Last, "tail"),
        hint(&[ch('x')], Action::CancelBuild, "cancel the build"),
        hint(
            &[plain(KeyCode::Esc), plain(KeyCode::Backspace)],
            Action::Back,
            "back",
        ),
    ],
};

/// The pods screen's keys.
pub static PODS: Section = Section {
    title: "Pods",
    bindings: &[
        LIST_MOVES[0],
        LIST_MOVES[1],
        LIST_MOVES[2],
        LIST_MOVES[3],
        LIST_MOVES[4],
        LIST_MOVES[5],
        hint(&[plain(KeyCode::Enter)], Action::Open, "open its task"),
    ],
};

/// The limits screen's keys.
pub static LIMITS: Section = Section {
    title: "Limits",
    bindings: &[
        bind(&[ch('k'), plain(KeyCode::Up)], Action::Up, "scroll up"),
        bind(
            &[ch('j'), plain(KeyCode::Down)],
            Action::Down,
            "scroll down",
        ),
        bind(&[plain(KeyCode::PageUp)], Action::PageUp, "page up"),
        bind(&[plain(KeyCode::PageDown)], Action::PageDown, "page down"),
        bind(&[ch('g'), plain(KeyCode::Home)], Action::First, "top"),
        bind(&[ch('G'), plain(KeyCode::End)], Action::Last, "bottom"),
    ],
};

/// The inbox's and the board's keys.
pub static LIST: Section = Section {
    title: "List",
    bindings: &[
        bind(&[ch('j'), plain(KeyCode::Down)], Action::Down, "next"),
        bind(&[ch('k'), plain(KeyCode::Up)], Action::Up, "previous"),
        bind(&[plain(KeyCode::PageDown)], Action::PageDown, "page down"),
        bind(&[plain(KeyCode::PageUp)], Action::PageUp, "page up"),
        bind(&[ch('g'), plain(KeyCode::Home)], Action::First, "first"),
        bind(&[ch('G'), plain(KeyCode::End)], Action::Last, "last"),
        hint(&[plain(KeyCode::Enter)], Action::Open, "open"),
        hint(&[ch('x')], Action::Commands, "commands"),
        hint(&[ch('f')], Action::Filter, "filter"),
        bind(&[ch('F')], Action::ClearFilter, "clear the filter"),
        bind(&[ch('n')], Action::NewTask, "new task"),
        bind(&[ch('N')], Action::QuickAdd, "quick add"),
    ],
};

/// The inbox's key of an agent's subtask proposal (the board's is in
/// `BOARD`: a section of its own does not fit its help at 80x24).
pub static INBOX: Section = Section {
    title: "Inbox",
    bindings: &[bind(&[ch('v')], Action::Decide, PROPOSAL_HELP)],
};

/// What the inbox's and the board's `v` does.
const PROPOSAL_HELP: &str = "approve or reject its proposal";

/// The filter line's keys; any other character is typed, and each
/// edit narrows the list at once.
pub static FILTER: Section = Section {
    title: "Filter (words +project @agent #tag status:review)",
    bindings: &[
        hint(&[plain(KeyCode::Enter)], Action::Keep, "keep"),
        bind(&[plain(KeyCode::Backspace)], Action::Delete, "delete"),
        hint(&[plain(KeyCode::Esc)], Action::Close, "cancel"),
    ],
};

/// The search screen's keys; any other character is typed.
pub static SEARCH: Section = Section {
    title: "Search",
    bindings: &[
        hint(&[plain(KeyCode::Enter)], Action::Open, "open"),
        bind(&[plain(KeyCode::Down), ctrl('n')], Action::Down, "next"),
        bind(&[plain(KeyCode::Up), ctrl('p')], Action::Up, "previous"),
        bind(&[plain(KeyCode::PageDown)], Action::PageDown, "page down"),
        bind(&[plain(KeyCode::PageUp)], Action::PageUp, "page up"),
        bind(&[plain(KeyCode::Backspace)], Action::Delete, "delete"),
        hint(&[plain(KeyCode::Esc)], Action::Back, "back"),
    ],
};

/// The board's own keys.
pub static BOARD: Section = Section {
    title: "Board",
    bindings: &[
        hint(&[ch('p')], Action::PickProject, "project"),
        bind(&[ch('[')], Action::PrevProject, "previous project"),
        bind(&[ch(']')], Action::NextProject, "next project"),
        bind(&[ch('v')], Action::Decide, PROPOSAL_HELP),
    ],
};

/// The notifications screen's keys: the list's moves, without its
/// filter (it lists notifications, not tasks).
pub static NOTIFICATIONS: Section = Section {
    title: "Notifications",
    bindings: &[
        bind(&[ch('j'), plain(KeyCode::Down)], Action::Down, "next"),
        bind(&[ch('k'), plain(KeyCode::Up)], Action::Up, "previous"),
        bind(&[plain(KeyCode::PageDown)], Action::PageDown, "page down"),
        bind(&[plain(KeyCode::PageUp)], Action::PageUp, "page up"),
        bind(&[ch('g'), plain(KeyCode::Home)], Action::First, "first"),
        bind(&[ch('G'), plain(KeyCode::End)], Action::Last, "last"),
        hint(&[plain(KeyCode::Enter)], Action::Open, "open"),
        hint(&[ch('m')], Action::MarkAllRead, "mark all read"),
    ],
};

/// The board's keys while its columns are side by side: j/k (and the
/// rest of the list's) move within a column.
pub static COLUMNS: Section = Section {
    title: "Columns",
    bindings: &[
        bind(
            &[ch('h'), plain(KeyCode::Left)],
            Action::PrevColumn,
            "previous column",
        ),
        bind(
            &[ch('l'), plain(KeyCode::Right)],
            Action::NextColumn,
            "next column",
        ),
    ],
};

/// The chats screen's keys.
pub static CHATS: Section = Section {
    title: "Chats",
    bindings: &[
        bind(&[ch('j'), plain(KeyCode::Down)], Action::Down, "next"),
        bind(&[ch('k'), plain(KeyCode::Up)], Action::Up, "previous"),
        hint(&[plain(KeyCode::Enter)], Action::Open, "open"),
    ],
};

/// The task page's keys.
pub static TASK: Section = Section {
    title: "Task page",
    bindings: &[
        hint(&[ch('a'), ch('m')], Action::Reply, "reply"),
        hint(&[ch('x')], Action::Commands, "commands"),
        bind(&[ch('s')], Action::Settings, "settings"),
        bind(&[ch('k'), plain(KeyCode::Up)], Action::Up, "scroll up"),
        bind(
            &[ch('j'), plain(KeyCode::Down)],
            Action::Down,
            "scroll down",
        ),
        bind(&[plain(KeyCode::PageUp)], Action::PageUp, "page up"),
        bind(&[plain(KeyCode::PageDown)], Action::PageDown, "page down"),
        bind(&[ch('G'), plain(KeyCode::End)], Action::Last, "end"),
        hint(&[plain(KeyCode::Tab)], Action::Pane, "pane"),
        bind(&[ch('d')], Action::Details, "details"),
        hint(&[ch('R')], Action::Runs, "runs"),
        hint(
            &[plain(KeyCode::Esc), plain(KeyCode::Backspace)],
            Action::Back,
            "back",
        ),
    ],
};

/// The task page's keys of its subtasks, on a task that has subtasks or
/// proposals, or is one (a section always shown does not fit the task
/// page's help at 80x24).
pub static TASK_SUBTASKS: Section = Section {
    title: "Subtasks",
    bindings: &[
        bind(&[ch('v')], Action::Decide, "approve or reject proposals"),
        bind(&[ch('t')], Action::Graph, "subtask tree"),
    ],
};

/// The keys of a task page's subtask tree, while it is shown.
pub static GRAPH: Section = Section {
    title: "Subtask tree",
    bindings: &[
        bind(&[ch('j'), plain(KeyCode::Down)], Action::Down, "next"),
        bind(&[ch('k'), plain(KeyCode::Up)], Action::Up, "previous"),
        bind(&[plain(KeyCode::PageDown)], Action::PageDown, "page down"),
        bind(&[plain(KeyCode::PageUp)], Action::PageUp, "page up"),
        bind(&[ch('g'), plain(KeyCode::Home)], Action::First, "first"),
        bind(&[ch('G'), plain(KeyCode::End)], Action::Last, "last"),
        hint(&[plain(KeyCode::Enter)], Action::Open, "open"),
        hint(&[ch('v')], Action::Decide, "approve or reject proposals"),
        hint(
            &[plain(KeyCode::Esc), ch('t')],
            Action::Graph,
            "back to the page",
        ),
    ],
};

/// The task page's keys of its links: the page's links, the details'
/// selected task or pull request, the browser and the clipboard.
pub static TASK_LINKS: Section = Section {
    title: "Task links",
    bindings: &[
        bind(&[ch('o')], Action::Links, "links"),
        bind(&[plain(KeyCode::Enter)], Action::Open, "open selected"),
        bind(&[ch('p')], Action::OpenPr, "open the PR"),
        bind(&[ch('w')], Action::OpenWeb, "open web page"),
        bind(&[ch('y')], Action::CopyLink, "copy link"),
    ],
};

/// The run pane's keys, while it has the focus.
pub static RUN: Section = Section {
    title: "Run pane",
    bindings: &[
        hint(&[ch('o')], Action::Fold, "fold tools"),
        hint(&[ch('f')], Action::Expand, "full screen"),
        hint(&[ch('/')], Action::Find, "search"),
        bind(&[ch('n')], Action::NextMatch, "next match"),
        bind(&[ch('N')], Action::PrevMatch, "previous match"),
        bind(&[ch('g'), plain(KeyCode::Home)], Action::First, "start"),
    ],
};

/// The run pane's search box; any other character is typed.
pub static RUN_SEARCH: Section = Section {
    title: "Search box",
    bindings: &[
        hint(&[plain(KeyCode::Enter)], Action::Choose, "search"),
        bind(&[plain(KeyCode::Backspace)], Action::Delete, "delete"),
        hint(&[plain(KeyCode::Esc)], Action::Close, "close"),
    ],
};

/// The reply box's keys; any other character is typed.
pub static COMPOSE: Section = Section {
    title: "Reply box",
    bindings: &[
        hint(
            &[
                plain(KeyCode::Enter),
                Key {
                    code: KeyCode::Enter,
                    mods: KeyModifiers::CONTROL,
                },
            ],
            Action::Send,
            "send",
        ),
        hint(&[plain(KeyCode::Tab)], Action::NextMode, "mode"),
        hint(
            &[
                Key {
                    code: KeyCode::Enter,
                    mods: KeyModifiers::ALT,
                },
                ctrl('j'),
            ],
            Action::NewLine,
            "new line",
        ),
        hint(&[ctrl(EDITOR_KEY)], Action::Edit, "editor"),
        bind(&[plain(KeyCode::Backspace)], Action::Delete, "delete"),
        hint(&[plain(KeyCode::Esc)], Action::Close, "close"),
    ],
};

/// The new task form's keys; any other key edits the focused text.
pub static FORM: Section = Section {
    title: "New task",
    bindings: &[
        hint(&[plain(KeyCode::Enter)], Action::Save, "save"),
        hint(&[ctrl(SEND_KEY)], Action::SaveSend, "save and start"),
        hint(&[plain(KeyCode::Tab)], Action::NextField, "next field"),
        bind(
            &[Key {
                code: KeyCode::BackTab,
                mods: KeyModifiers::NONE,
            }],
            Action::PrevField,
            "previous field",
        ),
        bind(
            &[plain(KeyCode::Right), ch(' ')],
            Action::NextChoice,
            "change",
        ),
        bind(&[plain(KeyCode::Left)], Action::PrevChoice, "change back"),
        bind(
            &[
                Key {
                    code: KeyCode::Enter,
                    mods: KeyModifiers::ALT,
                },
                ctrl('j'),
            ],
            Action::NewLine,
            "new line (description)",
        ),
        hint(&[plain(KeyCode::Esc)], Action::Close, "close"),
    ],
};

/// The description editor's keys; any other key edits the text.
pub static DESCRIPTION: Section = Section {
    title: "Description (Markdown)",
    bindings: &[
        hint(&[ctrl(SEND_KEY)], Action::Save, "save"),
        bind(
            &[
                plain(KeyCode::Enter),
                Key {
                    code: KeyCode::Enter,
                    mods: KeyModifiers::ALT,
                },
                ctrl('j'),
            ],
            Action::NewLine,
            "new line",
        ),
        hint(&[ctrl(EDITOR_KEY)], Action::Edit, "editor"),
        bind(&[plain(KeyCode::Backspace)], Action::Delete, "delete"),
        hint(&[plain(KeyCode::Esc)], Action::Close, "close"),
    ],
};

/// The relation finder's keys; any other key edits its line.
pub static FINDER: Section = Section {
    title: "Find the task",
    bindings: &[
        bind(&[plain(KeyCode::Down), ctrl('n')], Action::Down, "next"),
        bind(&[plain(KeyCode::Up), ctrl('p')], Action::Up, "previous"),
        hint(&[plain(KeyCode::Enter)], Action::Choose, "relate"),
        hint(&[plain(KeyCode::Esc)], Action::Close, "cancel"),
    ],
};

/// The quick-add line's keys; any other key edits the line.
pub static QUICK_ADD: Section = Section {
    title: "Quick add (+project @agent *mode *flag !effort #12 cores: mem:)",
    bindings: &[
        hint(&[plain(KeyCode::Enter)], Action::Save, "save"),
        hint(&[ctrl(SEND_KEY)], Action::SaveSend, "save and start"),
        hint(&[plain(KeyCode::Esc)], Action::Close, "close"),
    ],
};

/// The confirm dialog's keys.
pub static CONFIRM: Section = Section {
    title: "Confirm",
    bindings: &[
        hint(&[ch('y'), plain(KeyCode::Enter)], Action::Yes, "yes"),
        hint(&[ch('n'), plain(KeyCode::Esc)], Action::No, "no"),
    ],
};

/// The picker's keys; any other character filters.
pub static PICKER: Section = Section {
    title: "Picker",
    bindings: &[
        bind(&[plain(KeyCode::Down), ctrl('n')], Action::Down, "next"),
        bind(&[plain(KeyCode::Up), ctrl('p')], Action::Up, "previous"),
        bind(&[plain(KeyCode::Backspace)], Action::Delete, "delete"),
        hint(&[plain(KeyCode::Enter)], Action::Choose, "choose"),
        hint(&[plain(KeyCode::Esc)], Action::Close, "cancel"),
    ],
};

/// The date prompt's keys; any other key edits its line.
pub static PROMPT: Section = Section {
    title: "Snooze until",
    bindings: &[
        hint(&[plain(KeyCode::Enter)], Action::Choose, "snooze"),
        hint(&[plain(KeyCode::Esc)], Action::Close, "cancel"),
    ],
};

/// The keys of a picker of several choices.
pub static PICKER_MULTI: Section = Section {
    title: "Several choices",
    bindings: &[hint(&[plain(KeyCode::Tab)], Action::Toggle, "mark")],
};

/// The project picker's own keys: they mark the highlighted project.
pub static PROJECT_PICKER: Section = Section {
    title: "Project",
    bindings: &[
        hint(&[ctrl('f')], Action::Favorite, "favourite"),
        hint(&[ctrl('a')], Action::Archive, "archive"),
    ],
};

/// The help overlay's keys.
pub static HELP: Section = Section {
    title: "Help",
    bindings: &[
        bind(
            &[ch('j'), plain(KeyCode::Down)],
            Action::Down,
            "scroll down",
        ),
        bind(&[ch('k'), plain(KeyCode::Up)], Action::Up, "scroll up"),
        hint(
            &[plain(KeyCode::Esc), ch('?'), ch('q')],
            Action::Close,
            "close",
        ),
    ],
};

/// The sections of the screen shown, a box or a dialog over it aside:
/// what the help overlay lists.
pub fn screen_sections(app: &App) -> Vec<&'static Section> {
    if app.description.is_some() {
        return vec![&ALWAYS, &DESCRIPTION];
    }
    match app.new_task.as_ref().map(|nt| &nt.entry) {
        Some(Entry::Form(_)) => return vec![&ALWAYS, &FORM],
        Some(Entry::Quick(_)) => return vec![&ALWAYS, &QUICK_ADD],
        None => {}
    }
    if app.composing() {
        return vec![&ALWAYS, &COMPOSE];
    }
    if app.searching() {
        return vec![&ALWAYS, &RUN_SEARCH];
    }
    if app.screen == Screen::Search {
        return vec![&ALWAYS, &SEARCH];
    }
    if app.filtering() {
        return vec![&ALWAYS, &FILTER];
    }
    let run_focus = app
        .task
        .as_ref()
        .is_some_and(|t| t.focus == super::thread::Focus::Run);
    let graph = app.task.as_ref().is_some_and(|t| t.graph.is_some());
    let subtasks = app.task.as_ref().is_some_and(TaskView::has_subtasks);
    let own: &[&'static Section] = match app.screen {
        Screen::Inbox => &[&LIST, &INBOX],
        Screen::Board if app.board.columns.get() => &[&LIST, &COLUMNS, &BOARD],
        Screen::Board => &[&LIST, &BOARD],
        Screen::Chats => &[&CHATS],
        Screen::Notifications => &[&NOTIFICATIONS],
        Screen::Task if graph => &[&GRAPH],
        Screen::Task if run_focus && subtasks => &[&RUN, &TASK, &TASK_LINKS, &TASK_SUBTASKS],
        Screen::Task if run_focus => &[&RUN, &TASK, &TASK_LINKS],
        Screen::Task if subtasks => &[&TASK, &TASK_LINKS, &TASK_SUBTASKS],
        Screen::Task => &[&TASK, &TASK_LINKS],
        Screen::Search => &[],
        Screen::Builds if app.ops.builds.output.is_some() => &[&BUILD_OUTPUT],
        Screen::Builds => &[&BUILDS],
        Screen::Pods => &[&PODS],
        Screen::Limits => &[&LIMITS],
    };
    let mut out = vec![&ALWAYS];
    out.extend_from_slice(own);
    out.push(if app.pods_offered() {
        &SCREENS
    } else {
        &SCREENS_NO_PODS
    });
    out
}

/// The sections that take keys now: the help's, a dialog's, or the
/// screen's.
pub fn active(app: &App) -> Vec<&'static Section> {
    if app.help.is_some() {
        return vec![&ALWAYS, &HELP];
    }
    match &app.modal {
        Some(Modal::Confirm(_)) => vec![&ALWAYS, &CONFIRM],
        Some(Modal::Prompt(_)) => vec![&ALWAYS, &PROMPT],
        Some(Modal::Finder(_)) => vec![&ALWAYS, &FINDER],
        Some(Modal::Picker(p)) => {
            let mut out = vec![&ALWAYS];
            out.extend(picker_sections(p));
            out
        }
        None => screen_sections(app),
    }
}

/// The sections of picker p: what it takes and what its frame names.
pub fn picker_sections(p: &Picker) -> Vec<&'static Section> {
    let mut out = vec![&PICKER];
    if p.multi {
        out.push(&PICKER_MULTI);
    }
    if p.pick == Pick::Project {
        out.push(&PROJECT_PICKER);
    }
    out
}

/// The action k does in sections, the first section binding it winning.
pub fn lookup(sections: &[&Section], k: &KeyEvent) -> Option<Action> {
    sections
        .iter()
        .flat_map(|s| s.bindings)
        .find(|b| b.keys.iter().any(|key| key.matches(k)))
        .map(|b| b.action)
}

/// The status line's hints of sections, joined.
pub fn hints(sections: &[&Section]) -> String {
    sections
        .iter()
        .flat_map(|s| s.hints())
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
#[path = "keymap_test.rs"]
mod tests;
