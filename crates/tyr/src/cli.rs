//! Command-line definition.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum, ValueHint};
use clap_complete::engine::ArgValueCompleter;

use crate::complete;

const ABOUT: &str = "Requirements management in plain text files";

const LONG_ABOUT: &str = "\
Requirements management in plain text files.

Requirements are <tyr-item> nodes in Markdown files and in comments of source files.
A tyr-model.yaml (or .tyr-model.yaml) at the project root defines which item types,
fields and links are allowed. tyr finds it by walking up from the current directory
and scans everything below it.

Items are referred to by full id, by a unique id prefix, or by the value of a unique
field such as a requirement key (SW-BRK-1).";

const AFTER_HELP: &str = "\
Examples (the item keys are those of examples/brake):
  tyr init                           start a project: a commented tyr-model.yaml
  tyr list -q 'status == \"draft\"'    find items with a CEL query
  tyr tui SW-BRK-1                   browse from an item; space: what you can do
  tyr check                          validate items and required links
  tyr set SW-BRK-1 status=approved   change a field
  tyr diff SW-BRK-1                  what changed in it since the last commit
  tyr impact --base main             what a branch changed, and what it affects
  tyr mcp                            serve tyr to an AI assistant

`tyr <command> --help` tells more about a command.
Tab completion: add `source <(tyr completions bash)` to ~/.bashrc
(`tyr completions --help` covers the other shells).";

/// The top-level commands under headings, in the order of a working day. `tyr --help`
/// lists them this way, and the user guide's `docs/guide/commands.md` follows it (a test
/// checks both).
pub const GROUPS: &[(&str, &[&str])] = &[
    ("Start", &["init", "config", "completions", "help"]),
    (
        "Find and read",
        &["list", "show", "doc", "trace", "tui", "webui", "point"],
    ),
    (
        "Your pinned items (not the project's)",
        &["pins", "pin", "unpin"],
    ),
    (
        "Check",
        &["check", "coverage", "known-gaps", "events", "report"],
    ),
    (
        "Change",
        &[
            "create", "set", "link", "unlink", "ref", "obsolete", "delete", "move", "review",
            "edit",
        ],
    ),
    (
        "History (needs vcs: git in the model)",
        &["log", "diff", "impact"],
    ),
    ("Project", &["info", "projects"]),
    (
        "For tools",
        &["model", "schema", "mcp", "guide", "self-test"],
    ),
];

/// The summary of clap's own `help` command, which is added when the help is built.
const HELP_SUMMARY: &str = "Show this help, or the help of a command";

/// The top-level commands as [`GROUPS`] orders them, with their one-line summaries.
pub fn grouped_commands(cmd: &clap::Command) -> String {
    let heading = anstyle::Style::new().bold().underline();
    let name = anstyle::Style::new().bold();
    let width = GROUPS
        .iter()
        .flat_map(|(_, names)| names.iter().map(|n| n.len()))
        .max()
        .unwrap_or(0);
    let mut out = String::new();
    for (title, names) in GROUPS {
        out.push_str(&format!("{heading}{title}:{heading:#}\n"));
        for n in *names {
            let summary = match cmd.find_subcommand(n) {
                Some(sub) => sub.get_about().map(|a| a.to_string()).unwrap_or_default(),
                None => HELP_SUMMARY.to_string(),
            };
            out.push_str(&format!("  {name}{n:<width$}{name:#}  {summary}\n"));
        }
        out.push('\n');
    }
    out
}

const PROJECTS_HELP: &str = "\
A model names the projects it links into by id, under `externals`. Where a project is
on this machine comes from the first of these that names its id:
  1. --project-path ID=PATH, or the TYR_PROJECTS environment variable (ID=PATH entries
     separated like PATH);
  2. a tyr-projects.yml in the project's directory or any directory above it, nearest
     first: for one checkout, or one folder holding the checkouts that belong together
     (git worktrees of several repositories, for example);
  3. `path:` in the model, for a project in the same repository;
  4. tyr-projects.yml beside your tyr-config.yml: the usual place of each project.

Examples:
  tyr projects add                    record the project here in your tyr-projects.yml
  tyr projects add ../customer-reqs   record the project in that directory
  tyr projects add --local ../customer-reqs
                                      record it in ./tyr-projects.yml, for this checkout only
  tyr --project regs init             start the external project regs where it is located
  tyr --project regs check            run any command in it, with its own model";

/// Changes to the files that say where projects are.
#[derive(Subcommand, Debug)]
pub enum ProjectsAction {
    /// Record where a project is: the one here, or the one in PATH.
    Add {
        /// [ID] PATH: the project's directory, and optionally the id it must have.
        #[arg(num_args = 0..=2, value_name = "[ID] PATH", value_hint = ValueHint::DirPath)]
        args: Vec<String>,
        /// Write tyr-projects.yml in this project's directory, not your user file: for
        /// this checkout only, and it wins over the user file.
        #[arg(long)]
        local: bool,
        /// Replace an entry that points elsewhere.
        #[arg(long)]
        force: bool,
    },
    /// Forget where a project is.
    Remove {
        /// The project id.
        id: String,
        /// Change tyr-projects.yml in this project's directory, not your user file.
        #[arg(long)]
        local: bool,
    },
}

#[derive(Parser, Debug)]
#[command(
    name = "tyr",
    version,
    about = ABOUT,
    long_about = LONG_ABOUT,
    after_help = AFTER_HELP,
    propagate_version = true,
    max_term_width = 100
)]
pub struct Cli {
    // The options of every command, in a struct of their own: their builder's frame is
    // gone before the subcommands' is entered, so that a debug build stays well within
    // the stack `command_line_fits_a_small_stack` allows.
    #[command(flatten)]
    pub global: GlobalArgs,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Args, Debug)]
pub struct GlobalArgs {
    /// Run as if tyr was started in DIR. A relative path argument not found there is
    /// looked up in the directory tyr was started in, and a new file goes under the first
    /// of the two where its folder exists in the project.
    #[arg(short = 'C', value_name = "DIR", global = true, value_hint = ValueHint::DirPath)]
    pub dir: Option<PathBuf>,

    /// Output format [default: text].
    ///
    /// Every read command and every change can print JSON; only `tyr report` and
    /// `tyr self-test` HTML, one page that needs no other file.
    #[arg(long, value_enum, global = true)]
    pub format: Option<Format>,

    /// Where an external project is, for this run (repeatable).
    ///
    /// Its id and directory. Wins over every other source (see `tyr projects --help`).
    #[arg(long, value_name = "ID=PATH", global = true)]
    pub project_path: Vec<String>,

    /// Do not load external projects.
    #[arg(long, global = true)]
    pub no_externals: bool,

    /// Run in this project instead: the id of one of this project's externals (or the id's
    /// last part), as `tyr projects` lists them, with its own model and paths. Commands
    /// write there as they would with -C, unless this project's model marks it
    /// `readonly: true`; `list` lists its items as seen from here.
    #[arg(long, value_name = "ID", global = true)]
    pub project: Option<String>,

    /// When to use colours.
    #[arg(long, value_enum, global = true, default_value_t = ColorArg::Auto)]
    pub color: ColorArg,
}

/// The commit this tyr was built from: `TYR_BUILD_COMMIT` when it was built, which the
/// release workflows set; none for a local build (no build script runs git).
pub fn build_commit() -> Option<&'static str> {
    option_env!("TYR_BUILD_COMMIT")
        .map(str::trim)
        .filter(|c| tyr_core::api::stamp::is_commit(c))
}

/// What `tyr --version` prints after `tyr `: the version, and the build commit's first
/// 12 digits when there is one (`0.3.0 (4f2c9a1e07b3)`).
pub fn version_text(version: &str, build: Option<&str>) -> String {
    match build {
        Some(b) => format!("{version} ({})", &b[..b.len().min(12)]),
        None => version.to_string(),
    }
}

impl Cli {
    /// The command line with the logo above the top-level help (not above the help of a
    /// subcommand). `color` is what `--color` asked for, when it did: clap prints the
    /// help before tyr sees the option.
    pub fn command_with_logo(color: Option<ColorArg>) -> clap::Command {
        use clap::CommandFactory;
        let logo = crate::logo::logo(crate::logo::unicode_locale());
        let cmd = Cli::command();
        // clap lists commands in one flat list: the command part is ours, grouped.
        let heading = anstyle::Style::new().bold().underline();
        let template = format!(
            "{{before-help}}{{about-with-newline}}\n{{usage-heading}} {{usage}}\n\n{}{heading}Options:{heading:#}\n{{options}}{{after-help}}",
            grouped_commands(&cmd)
        );
        static VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let version =
            VERSION.get_or_init(|| version_text(env!("CARGO_PKG_VERSION"), build_commit()));
        let cmd = cmd
            .version(version.as_str())
            .before_help(logo.trim_end().to_string())
            .help_template(template);
        match color {
            Some(ColorArg::Always) => cmd.color(clap::ColorChoice::Always),
            Some(ColorArg::Never) => cmd.color(clap::ColorChoice::Never),
            Some(ColorArg::Auto) | None => cmd,
        }
    }

    /// What `--color` asks for in `args`, by a plain look at them (`--color X` and
    /// `--color=X`); the last one wins, as in clap.
    pub fn color_in(args: &[String]) -> Option<ColorArg> {
        let mut found = None;
        let mut it = args.iter();
        while let Some(a) = it.next() {
            let value = match a.strip_prefix("--color") {
                Some("") => it.next().map(String::as_str),
                Some(rest) => rest.strip_prefix('='),
                None => None,
            };
            found = match value {
                Some("always") => Some(ColorArg::Always),
                Some("never") => Some(ColorArg::Never),
                Some("auto") => Some(ColorArg::Auto),
                _ => found,
            };
        }
        found
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Text,
    Json,
    /// One page for a browser (only `tyr report`)
    Html,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ColorArg {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ShellArg {
    Bash,
    Zsh,
    Fish,
    Powershell,
    Elvish,
}

impl ShellArg {
    pub fn name(self) -> &'static str {
        match self {
            ShellArg::Bash => "bash",
            ShellArg::Zsh => "zsh",
            ShellArg::Fish => "fish",
            ShellArg::Powershell => "powershell",
            ShellArg::Elvish => "elvish",
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Create a starter tyr-model.yaml here.
    ///
    /// In the current directory, commented, with `vcs: git` when it is in a git repository.
    /// With --index PATH, a tyr-index.yaml instead: started here or in a directory under
    /// here (with no nearer model), tyr opens the project in PATH, a directory below, as
    /// `tyr -C PATH` would; a starter model is written in PATH first when it has none.
    /// A directory holds a model or an index, not both: init beside an index is refused.
    #[command(after_help = INIT_HELP)]
    Init(InitCli),

    /// Validate items against the model.
    ///
    /// Fields, links and the coverage the link rules require. Exits with status 1 when
    /// there are errors, and with --strict when there are warnings too.
    Check(CheckCli),

    /// Show how far the project is, then what it holds.
    ///
    /// How far: the items per value of each field whose type says with `done` which values
    /// mean that an item is decided, how many items have the link each coverage rule asks
    /// for, what is left to review (when the model reviews links) and what to repair. Then
    /// the documents per file type, items and links per type, references, lists, tables and
    /// queries, external projects with the links and references written into them, each
    /// coverage rule in numbers (`tyr coverage` lists the items without the link), and the
    /// load time per phase.
    Info(InfoCli),

    /// Show coverage per link rule, and the items that miss it.
    ///
    /// Covered and total items per `require_incoming` / `require_outgoing` rule, then the
    /// items its `except` excuses, with their reasons, and those without the link. What
    /// lies in an external project that is not available is not counted: such a rule reads
    /// `not checked`. Links written in the external projects that take this model's types
    /// count, each project named with how many items it covers; while such a project is not
    /// available, an item without the link here is missing it, and the project is named.
    /// Exits with status 0 whatever the coverage (`tyr check` fails on missing links),
    /// unless --strict: then with 1 unless every rule shown is met in full.
    #[command(visible_alias = "cov")]
    Coverage(CoverageCli),

    /// List the gaps a project accepts, or accept today's.
    ///
    /// A known gap is a link or a required field that an item still lacks and that the
    /// project accepts for now, with a reason, in tyr-known-gaps.yaml beside the model. It is
    /// counted and never taken for covered; any other gap fails the check. With --add, the
    /// present gaps of the --rule or --field named are added. `tyr check --fix` takes out the
    /// closed ones.
    #[command(after_help = KNOWN_GAPS_HELP)]
    KnownGaps(KnownGapsCli),

    /// Show what a run's events say of the items they annotate.
    ///
    /// Reads the `<tyr-event>` and `<tyr-event-source>` tags of the files given (a log,
    /// JUnit or other XML, any text; escaped tags too), never scanned with the project, and
    /// checks them against the model's `events:` and `event_sources:`. Per event type,
    /// under its label: the sources, each target with its outcome (fail when one of its
    /// events fails, pass when one passes and none fails, else not concluded) and its
    /// events, and through the outcome's links each item's status (pass only when every
    /// target linking to it passed), fail first. A pass whose link is suspect, or whose item
    /// or test changed since the run, is an outdated pass. Where the model names what makes
    /// runs different (`expect_each` of an event source), a target passes only with a pass in
    /// each run, and the runs without a result are named. The model's `out_of_scope` rules, shown
    /// with their reasons, say what the run is not meant to judge: a missing result they
    /// excuse is out of scope. An item without a target that the link's own rules except
    /// reads no link needed. Exits with status 1 on an error in the events, and with
    /// --strict also on a warning or an outcome or status that is not pass (or out of
    /// scope, or no link needed).
    #[command(after_help = EVENTS_HELP)]
    Events(EventsCli),

    /// Report a baseline's or a change's evidence in Markdown.
    ///
    /// Without --base, a baseline: the stamp (which tyr, model and commit), a verdict per
    /// gate, every item with its hash, a trace matrix per coverage rule both ways with the
    /// gaps first, every open finding and suspect or unreviewed link with its reason, and
    /// every reviewed link with the commit that recorded its review;
    /// --since REV adds what changed since that version. With --base REV, a change (both
    /// need `vcs: git`): the changed items with their text as
    /// a word diff, the items affected, links made suspect, check findings and coverage
    /// gaps introduced, closed or no longer asked for (the base version is checked too, as it
    /// wrote its files and model), reviews done, model changes for the tool owner, and external projects
    /// whose version moved. Markdown made to be posted (the first line `<!-- tyr-report
    /// -->`, each section folded with its counts), or JSON. Exits with status 0: `tyr check
    /// --strict` is the gate, the report the record.
    #[command(after_help = REPORT_HELP)]
    Report(ReportCli),

    /// List items, by path, query or field.
    ///
    /// Optionally limited to paths and filtered by a CEL query and flags.
    #[command(after_help = LIST_HELP)]
    List(ListCli),

    /// Show items: fields, text, and links upstream and downstream.
    ///
    /// An item with references also lists the items it refers to (`ref →`) and the places
    /// that refer to it (`ref ←`).
    ///
    /// With several items, each is headed by a rule naming it, in the order given; a file
    /// or directory stands for its items, in the order they are written. All arguments are
    /// checked before anything is shown. With `--format json` one item is an object;
    /// several, or any path, give `{"items": [...]}`. With `--use-layout` each item is shown
    /// as the TUI's document view shows it, by the layout of its file.
    Show(ShowCli),

    /// List documents, or show one by its layout.
    ///
    /// For a directory (or a pattern, or without PATH the whole project): every document below
    /// it, recursively (a file with items, references, lists or a `<tyr-doc>` tag), with how
    /// many items (and references and lists) each holds; `--tree` shows them as a tree of their
    /// directories; `--all` adds every other Markdown file. For a file: its items
    /// as `tyr show FILE --use-layout` shows them, without
    /// headings and prose; any Markdown file of the project without items, its prose,
    /// rendered on a terminal as `tyr show` renders text (`tyr doc README.md --rendered |
    /// less -R` to page it); `--outline` gives its prose with its items' keys and titles, and
    /// `--item-text` adds the items' text and, in JSON, their ids and the values their layout places (the `doc` operation). `--containing ITEM` lists the
    /// document holding an item, and those that only refer to it; `--tui` opens a document in
    /// the terminal UI's Document perspective. An edit (--replace, --add, --move, --from)
    /// ends with what it changed in `tyr check`'s report about the document (`findings` in
    /// JSON).
    Doc(DocCli),

    /// Open an item in your editor, then check its file.
    ///
    /// At the item's line, in the editor `tyr config` shows.
    Edit(EditCli),

    /// Show the tree upstream and downstream of an item.
    ///
    /// With `--down`, what a change of the item would reach, before it is made; `tyr impact`
    /// shows what the changes already made reach.
    Trace(TraceCli),

    /// Show changed items and the items they affect.
    ///
    /// The items a change added, modified or removed, and every item downstream of them.
    /// Needs `vcs: git` in the model.
    #[command(after_help = IMPACT_HELP)]
    Impact(ImpactCli),

    /// Show this project and the projects it links into.
    ///
    /// With where each was found and, under version control, at which version: its tag or
    /// commit, and whether files differ from it. Answers also where the project cannot be read
    /// since one it needs is missing. Subcommands record where projects are on this machine.
    #[command(after_help = PROJECTS_HELP)]
    Projects(ProjectsCli),

    /// Show the commits that changed items.
    ///
    /// The commits that changed an item, or items in the project or in paths, newest
    /// first. Needs `vcs: git` in the model.
    ///
    /// With no argument, or with paths: the commits that changed items there, each with
    /// those items, after the items with uncommitted changes. With no argument, also the
    /// commits that changed the model or a definition it takes from another project (what
    /// they changed, a line each) and those of the external projects, read through their own
    /// version control, marked `[PROJECT]`.
    ///
    /// With an item, also the merges that did not keep a change of it, or that have it decided
    /// or reviewed with a content no branch had so, and what is gone or joined
    /// (`tyr diff --commit MERGE` lists that for every item). An item that is not here any
    /// more is searched for in the history by its key or id, for at most 2 s: the log says
    /// how it went.
    #[command(after_help = LOG_HELP)]
    Log(LogCli),

    /// Show what changed in items: fields, links, text.
    ///
    /// Between two versions, by default the last commit and the working tree. Needs
    /// `vcs: git` in the model.
    ///
    /// With an item: that item, also one of an external project, compared through its
    /// project's version control. With paths, or with no argument: every item that changed
    /// there. Without versions: the uncommitted changes. With no argument, also what changed
    /// in the model, a line each, and the items of the external projects that changed,
    /// marked `[PROJECT]`: their uncommitted changes, and for versions given, those of a
    /// repository they share with this project (another one is named in a note).
    #[command(after_help = DIFF_HELP)]
    Diff(DiffCli),

    /// Create an item from its type's template.
    ///
    /// With `--prose TEXT`, the item is made of a Markdown document's existing text where it
    /// stands, byte for byte (whole paragraphs, headings, lists, list entries and tables outside items);
    /// `tyr delete ITEM --keep-text` turns it back into text. It ends with what the write changed in `tyr check`'s report about the items it touched (`findings` in JSON). A new item's missing incoming link is left out.
    #[command(after_help = CREATE_HELP)]
    Create(CreateCli),

    /// Add links: FROM [LINKTYPE] TO….
    ///
    /// The link is written into FROM. LINKTYPE may be left out when the model allows only
    /// one link type between the two items' types. With several TO, or with --query for the
    /// sources, every source is linked to every TO, all or nothing: when one link is not
    /// allowed, nothing is written and each item in the way is named. Links that exist are
    /// counted. One link of a reviewed type records its target as reviewed; several, or those of
    /// --query, wait for `tyr review`. It ends with what the write changed in `tyr check`'s report about the items it touched (`findings` in JSON).
    ///
    /// With --instead-of OLD the links that lead to OLD point at TO instead, in one step, each
    /// keeping its place and type: FROM… [LINKTYPE] TO, where every word before LINKTYPE and TO
    /// is a source. All or nothing: a source without a link to OLD is an error, and one that
    /// --query finds is counted. A link so pointed always needs a review, whatever the old one had.
    ///
    /// In a file, a link is `<tyr-link type="LINKTYPE" target="ID"/>` inside FROM. Written by
    /// hand with the target's key as `target`, `tyr check --fix` writes the id; with
    /// `link_text: true` in the model, tyr writes TO's key between the tags.
    Link(LinkCli),

    /// Refer to items in text: FROM TO….
    ///
    /// Writes a `<tyr-ref>` into the text of FROM, an item or a Markdown document's file
    /// (its text outside items), with the reference's text as `tyr check --fix` writes it.
    /// By default TO's key (or `--mention TEXT`), where it stands once in the text as a
    /// word of its own, becomes the reference. With `--list`, the items are added to the
    /// last `<tyr-list>` in FROM, or a new one at the end of its text, where documents show
    /// them as blocks. With `--query`, a `<tyr-query>` shows the items a CEL query finds,
    /// kept up to date by `tyr check --fix`; with `--table` or `--columns`, the items and
    /// the query go into a `<tyr-table>`, a row each. A new list or table in a document goes
    /// at its end, or `--before`/`--after` an item or a heading. `--remove` takes references
    /// out again: those to TO (only in the list or table on line N with `--line N`), or that
    /// list or table whole. A reference is not a
    /// link: it counts for no coverage rule. It ends with what the write changed in
    /// `tyr check`'s report about FROM (`findings` in JSON).
    ///
    /// Written by hand: `<tyr-ref target="KEY"/>` in the text; `tyr check --fix` writes the
    /// id and the text.
    #[command(after_help = REF_HELP)]
    Ref(RefCli),

    /// Remove links: FROM [LINKTYPE] TO….
    ///
    /// Without LINKTYPE, links of every type are removed. With several TO, FROM is still one
    /// item, and its link to each of them goes: when one is missing, nothing is written. With
    /// --query for the sources, the items without such a link are counted, and a TO that none of
    /// them links to is an error. To point links at another item, see `tyr link --instead-of`. It ends with what the write changed in `tyr check`'s report about the items it touched (`findings` in JSON).
    Unlink(UnlinkCli),

    /// Change fields of items: NAME=VALUE, and one's title or text.
    ///
    /// Several items, or all that --query finds, take the same fields, all or nothing: when
    /// one cannot take them, nothing is written and each item in the way is named. --check
    /// shows what would change first; there is no undo. An empty value removes the field; a field of several lines (`text`, `markdown`) also takes NAME=@FILE, or NAME=@- for standard input (`@@` writes a literal `@`). Values are checked against the model before anything is written; the field keeps
    /// the way it is written, and the rest of the file stays as it is. It ends with what the write changed in `tyr check`'s report about the items it touched (`findings` in JSON).
    #[command(after_help = SET_HELP)]
    Set(SetCli),

    /// Delete items that nothing else links to.
    ///
    /// For samples or drafts that were never released, and for the item of a test that goes: tags
    /// and text are removed from their files, all or nothing. In a source file only the item's own
    /// comment lines go, never code: the answer names the test that stays without an item, and
    /// an item that shares its lines with code or other text is refused, naming the line. Links and
    /// references between the items deleted
    /// together do not count. An item that a reference, list or table names is refused,
    /// saying where, unless --force; one whose tags share a line with other tags or text
    /// always. With --keep-text only the tags, fields and links go and
    /// the text stays as the document's prose. A released item, one of a Markdown file that a tag holds
    /// (`vcs: git`), is refused unless --force: retire it with `tyr obsolete` instead,
    /// so that its key and history stay. Of two items with the same id, such as a merge can
    /// leave, FILE:LINE names the one to delete; links then lead to the other. It ends with what the write changed in `tyr check`'s
    /// report about the items around (`findings` in JSON).
    Delete(DeleteCli),

    /// Move items next to an item, under a heading or into a file.
    ///
    /// An item keeps its id, fields, links and text, so links to it and their review
    /// fingerprints stay as they were. Between Markdown files its bytes move as they are;
    /// into or out of a source file it is written again in that file's comment style, there
    /// also above the function on a line (--line); the code itself stays where it is, and
    /// a source file left empty stays too.
    /// Attributes tyr does not know move with it.
    /// A moved title keeps its level; the answer says when the item beside it has another.
    /// Several items keep the order given. Refused where the model does not allow the
    /// item's type, when code, other text or another's tags stand on the item's lines,
    /// naming the line, and when it would not read the same where it lands, naming what the
    /// file cannot hold; all or nothing. A
    /// chapter (a heading with its prose and items) moves with `tyr doc FILE --move HEADING`.
    #[command(group(clap::ArgGroup::new("place").required(true).multiple(true).args(["before", "after", "under", "line", "to"])))]
    Move(MoveCli),

    /// Retire an item, or bring it back.
    ///
    /// An obsolete item keeps its id, key and links, so references and history stay
    /// valid, but it is left out of listings, info and coverage by default. It is still
    /// checked. In the file, it is the attribute `obsolete="true"` on the item's tag. It
    /// ends with what the write changed in `tyr check`'s report about the item and the items
    /// around it, such as references to it (`findings` in JSON).
    Obsolete(ObsoleteCli),

    /// Mark links reviewed after their targets changed.
    ///
    /// For link types with `review: true` in the model, each link records the fingerprint
    /// of its target as reviewed. A link is suspect when the target changed since, and
    /// unreviewed without a fingerprint; `tyr check` warns about both. This writes the
    /// targets' current fingerprints on the links of the items given, or of the items in
    /// the files and directories given (`.` for all). Without ITEM|PATH, or with --list, it
    /// lists the links to review and changes nothing. With version control, the list groups
    /// suspect links whose targets have only the same small change (a value, field or type
    /// renamed in the model, the key, the heading level, line breaks of paragraphs): read the
    /// change once, then --group confirms them together. A link the model does not allow, or
    /// one to an obsolete item, is not reviewed: it is listed under `not reviewed:`, to
    /// point at the item meant or, last, to remove. Nor is one to an item whose file holds an
    /// unresolved merge conflict; a review of ITEM itself is then refused. When the items'
    /// own links are current and links to them wait, it says so (`to_these` in JSON).
    /// Marking says of each suspect link of an ITEM what was confirmed: the parts of the target
    /// that changed and the `tyr diff` command that shows them. It ends with what the write
    /// changed in `tyr check`'s report about the items reviewed (`findings` in JSON).
    /// ITEM --undo takes reviews back: each link gets the mark it had before, or none, and
    /// waits for review again. A listing ends with the links
    /// external projects write to these items that wait for review there, one line per
    /// project with the command that lists them (`elsewhere` in JSON): they are reviewed
    /// in their own project. In a model that reviews no link type, a listing says so and
    /// lists nothing else (`note` in JSON); marking, and --link, are refused.
    #[command(after_help = REVIEW_HELP)]
    Review(ReviewCli),

    /// Print the model as tyr understands it.
    ///
    /// With --schema, the JSON Schema of tyr-model.yaml instead: every key with what it
    /// means, for writing a model. It needs no project. With --replace and --with, or
    /// --content, or several replacements with --from, change tyr-model.yaml as text (the
    /// `edit_model` operation): it is written only when the result is a valid model, and
    /// every problem is reported otherwise.
    Model(ModelCli),

    /// Print the JSON Schemas of tyr's operations.
    ///
    /// The operations of tyr's API with the schemas of their arguments and results: what
    /// `--format json`, the MCP tools and other frontends exchange.
    Schema(SchemaCli),

    /// Browse and edit items in a terminal UI.
    ///
    /// With an item: start with it focused, shown with its text and links and selected
    /// in the tree. With paths: limit the tree to them.
    ///
    /// It needs a terminal: when standard input or output is not one (a script, an agent)
    /// it refuses to start; an agent points the user at places with `tyr point`. It stops
    /// when its terminal goes away.
    Tui(TuiCli),

    /// Serve tyr's commands as MCP tools on stdin/stdout.
    ///
    /// For AI assistants. With --readonly only the tools that change no project file are offered. With --port, MCP
    /// over HTTP (Streamable HTTP) at http://127.0.0.1:N/mcp, behind a bearer token; it
    /// prints the address and a ready `claude mcp add` line.
    Mcp(McpCli),

    /// Open the web UI: browse, review and edit in your browser.
    ///
    /// Serves the project on 127.0.0.1 and opens your browser, logged in with a one-time
    /// address. Changes made by assistants, the command line or an editor show up live. A
    /// second `tyr webui` for the same project opens the running one, or is refused where that
    /// one does not serve as the flags given ask. With --mcp it also
    /// serves MCP over HTTP at /mcp, for an assistant working beside you.
    Webui(WebuiCli),

    /// Point the user at places to look at, in every open UI.
    ///
    /// For an assistant (or a script) to show what it did: every UI open for this project,
    /// the web UI (`tyr webui`) and the terminal UI started with `tyr tui --mcp`, offers
    /// the places with the message, and the user chooses to go through them, keep them for
    /// later or dismiss them, in any of them: an answer in one counts in all. Nothing moves
    /// without the user, and nothing waits for them: `--status` tells later what they did.
    #[command(after_help = point_help())]
    Point(PointCli),

    /// List your pins in this project and its external projects.
    ///
    /// Pinned items are your own short list, in your order: the web UI shows them above
    /// the tree, the terminal UI lists them with `'`, and `p` pins the focused item in
    /// either. They are kept in your state directory, one list per project opened, not in
    /// the project: pinning changes no project file. With --project, an external
    /// project's items are pinned in the list of the project opened, which it shows too,
    /// saying whose it is; an external project opened on its own (-C) has its own list. A pin no longer in the project stays until you
    /// unpin it, shown by the key it had. An assistant reads them (MCP `tyr_pins`) and
    /// points at items with `tyr point`; it does not pin.
    #[command(after_help = PINS_HELP)]
    Pins(PinsCli),

    /// Pin items to your list in every UI.
    ///
    /// New pins go last, or at --at N (1 the first), which also moves an item already
    /// pinned; pinning one already pinned otherwise leaves it where it is. ITEM is an id,
    /// unique id prefix, key, PROJECT:KEY for an external project's item, a document's
    /// path (with --project, that project's), or PROJECT:path for an external project's
    /// document. The list is yours, in your state directory, not in the project: it works
    /// on a read-only project too.
    #[command(after_help = PINS_HELP)]
    Pin(PinCli),

    /// Take items off your pinned list.
    ///
    /// ITEM as for `tyr pin`; a pin no longer in the project by the key it had. --all
    /// takes every pin off.
    #[command(after_help = PINS_HELP)]
    Unpin(UnpinCli),

    /// Print the guide for AI assistants working with tyr.
    ///
    /// How to model, write and check requirements with tyr's tools. The same text as the skill in the repository's skills/tyr-requirements/SKILL.md, for
    /// assistants that do not load skills: point them at `tyr guide`.
    Guide,

    /// Test this tyr binary against the cases it carries.
    ///
    /// Not your project (that is `tyr check`): this binary, as installed, for a team that
    /// validates tyr in its own environment. It runs itself as separate processes on
    /// every case of tyr's validation cases it carries (`check`, `coverage`, `info`, and
    /// the baseline `report`, `review --list` and `events` where the case expects them,
    /// as JSON, tyr's environment variables cleared; the change cases,
    /// `report-change-*`, instead `report --base` and `--since` on a git history it
    /// builds, `events-change-*` `events` and `report` on a run of an earlier commit
    /// of one, and `review-*` `review --list` on one), each twice, compares the whole
    /// reports and exit statuses with the expected ones, and reports each classified use (U2–U5 and U7, U5 the reports)
    /// with its requirements, their cases and a verdict, and a digest of the results (`results_sha256`) that two runs of one
    /// binary share. A control case whose expected report is wrong on purpose must be
    /// found to differ, or the run fails. Cases a system cannot build are listed as not
    /// run, with the reason, and the requirements left without one, such as where git is not
    /// installed, are named at the top and in the last lines: the run still passes, but says
    /// nothing of them. The digest then differs from the release's: run it as an
    /// ordinary user, as the release's results were made (as root, the case of paths it
    /// cannot read is not run). With --cases, your own cases run beside tyr's, the same
    /// way. Exits 1 unless it passed. Works anywhere: it needs no project.
    #[command(after_help = SELF_TEST_HELP)]
    SelfTest(SelfTestCli),

    /// Show your tyr-config.yml and the settings in use.
    ///
    /// Where tyr-config.yml is, the editor tyr will use, whether the TUI starts with the
    /// mouse on, and how often the web UI, `tyr mcp --port` and the TUI walk the whole tree
    /// for files that gained their first tag (`watch.walk_every`).
    #[command(after_help = CONFIG_HELP)]
    Config(ConfigCli),

    /// Print a shell script for tab completion.
    #[command(after_help = COMPLETIONS_HELP)]
    Completions(CompletionsCli),
}

#[derive(Args, Debug)]
pub struct InitCli {
    /// Overwrite an existing model file (with --index: an existing tyr-index.yaml).
    #[arg(long)]
    pub force: bool,
    /// The project id to write; by default one made from the directory's name.
    #[arg(long, value_name = "ID")]
    pub id: Option<String>,
    /// Write a tyr-index.yaml here that opens the project in PATH, a directory below
    /// (relative, without `..`); with a starter model there when it has none.
    #[arg(long, value_name = "PATH")]
    pub index: Option<String>,
}

const INIT_HELP: &str = concat!(
    "Examples:\n",
    "  tyr init                          a project here\n",
    "  tyr init --index software/reqs    open software/reqs from here: writes\n",
    "                                    tyr-index.yaml, and a model there if none\n",
);

#[derive(Args, Debug)]
pub struct CheckCli {
    /// Give a new UUIDv4 to every item that has no id, rewrite tags in the model's style,
    /// wrap long opening tags, write the id of a link target written by key (and with
    /// `link_text: true` each link's target key as its text), with `plain_keys: fix` write
    /// keys typed as plain text as references, rewrite stale references,
    /// the items stale queries find and
    /// the rows of stale tables, write self-closing tags in documentation comments paired,
    /// write a reviewed link's fingerprint of an older form that still matches in the
    /// current form, remove values written under a derived field's name, take the gaps that are closed out of `tyr-known-gaps.yaml`, then
    /// check (the `assign_ids` operation, `tyr_assign_ids` over MCP).
    #[arg(long)]
    pub fix: bool,
    /// Also check wording: every item has a title, and the item types' wording rules in
    /// the model hold: one of `required_words` (e.g. shall), none of `forbidden_words`, a
    /// paragraph starting with each of `required_paragraphs` (e.g. Acceptance:), and with
    /// `one_requirement` one sentence holding a required word. Text in alerts
    /// (> [!NOTE]), code and HTML comments does not count. A note names the item types without
    /// wording rules, whose text it does not check; `tyr model` shows each type's rules. Warnings
    /// then fail the check too (exit status 1), such as suspect and unreviewed links,
    /// missing links of `warn` rules and an unavailable external project: a gate for CI.
    #[arg(long)]
    pub strict: bool,
    /// Fail when an external project is not available, or its copy is not the version this
    /// project's model names, instead of warning.
    #[arg(long)]
    pub require_externals: bool,
    /// Also search the files the scan skips (an extension no item type's file type reads;
    /// not hidden or ignored paths, nor binary files, and only each file's first MiB) for
    /// `<tyr-item`, and report each as an error (for CI).
    #[arg(long)]
    pub unscanned: bool,
    /// Count the problems per code instead of listing each, with the first three of each.
    #[arg(long)]
    pub summary: bool,
    /// List the errors only, such as in a commit hook of a project with known gaps: the
    /// warnings are still counted, and with --strict they still fail the check.
    #[arg(long, conflicts_with = "tui")]
    pub errors: bool,
    /// Name the result's source: tyr's version and build commit, the SHA-256 of each model
    /// file read and, with version control, the commit and whether the files differ
    /// from it (a last line `stamp: …`, `stamp` in JSON).
    #[arg(long, conflicts_with = "tui")]
    pub stamp: bool,
    /// Only report problems in these files or directories (relative to the current
    /// directory; globs allowed), and always those of the model and the mistakes in the list
    /// of known gaps, but not its outdated entries of items in other files. The whole project
    /// is still read, so links resolve.
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    pub paths: Vec<String>,
    /// Open the terminal UI in its Check perspective, with the paths, --strict,
    /// --require-externals and --unscanned given (not with --fix or --summary).
    #[arg(long, conflicts_with = "summary")]
    pub tui: bool,
    /// With --tui: browse without changing any file.
    #[arg(long, requires = "tui")]
    pub readonly: bool,
    /// With --tui: start without the mouse.
    #[arg(long, requires = "tui")]
    pub no_mouse: bool,
}

#[derive(Args, Debug)]
pub struct InfoCli {
    /// Only count items in these files or directories (relative to the current
    /// directory; globs allowed).
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    pub paths: Vec<String>,
    /// Files or globs of a run's results: also count what `tyr events` says of them
    /// (repeatable).
    #[arg(long, value_name = "PATH", value_hint = ValueHint::AnyPath)]
    pub events: Vec<String>,
    /// Name the result's source: tyr's version and build commit, the SHA-256 of each model
    /// file read and, with version control, the commit and whether the files differ
    /// from it (a last line `stamp: …`, `stamp` in JSON).
    #[arg(long)]
    pub stamp: bool,
}

#[derive(Args, Debug)]
pub struct KnownGapsCli {
    /// Only gaps of these items (id, unique id prefix or key) or of the items in these
    /// files, directories or globs.
    #[arg(value_name = "ITEM|PATH", add = ArgValueCompleter::new(complete::items))]
    pub items: Vec<String>,
    /// Only missing links that the rules of this link name ask for (repeatable).
    #[arg(long, value_name = "LINKTYPE", add = ArgValueCompleter::new(complete::link_types))]
    pub rule: Vec<String>,
    /// Only missing values of this required field (repeatable).
    #[arg(long, value_name = "FIELD", add = ArgValueCompleter::new(complete::required_fields))]
    pub field: Vec<String>,
    /// Exit with status 1 while the list names any of them, the list printed all the same:
    /// for a release that may have none.
    #[arg(long, conflicts_with = "add")]
    pub strict: bool,
    /// Accept the gaps there are now of the --rule and --field named; those on the list
    /// already stay as they are.
    #[arg(long)]
    pub add: bool,
    /// With --add: why they are accepted, one line, shown wherever they are counted.
    #[arg(long, value_name = "TEXT", requires = "add")]
    pub reason: Option<String>,
    /// With --add: only tell what would be added.
    #[arg(long, requires = "add")]
    pub check: bool,
}

#[derive(Args, Debug)]
pub struct CoverageCli {
    /// Only count items in these files or directories (relative to the current
    /// directory; globs allowed).
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    pub paths: Vec<String>,
    /// Only the rules of this link name (repeatable); a rule whose `any_of` lists it
    /// counts too. A rule on an external project's type is picked this way.
    #[arg(long, value_name = "LINKTYPE", add = ArgValueCompleter::new(complete::link_types))]
    pub rule: Vec<String>,
    /// Only items of this type, and the rules they are subject to (repeatable).
    #[arg(short = 't', long = "type", value_name = "TYPE", add = ArgValueCompleter::new(complete::item_types))]
    pub types: Vec<String>,
    /// Each rule's numbers, without the uncovered items.
    #[arg(long)]
    pub summary: bool,
    /// Exit with status 1 unless every rule shown is met, the report printed all the same:
    /// a gate for CI. No rule, a rule with no items or none that needs the link, an item
    /// without its link (of a `warn` rule too) that is no known gap (`tyr known-gaps`), links
    /// into a project not available, a file or tag that could not be read, whose items are
    /// in no count, a copy of another project that is not the version the model names, and an
    /// item covered only through a test that isn't there (`no-test-function`) fail it.
    #[arg(long, conflicts_with = "tui")]
    pub strict: bool,
    /// Name the result's source: tyr's version and build commit, the SHA-256 of each model
    /// file read and, with version control, the commit and whether the files differ
    /// from it (a last line `stamp: …`, `stamp` in JSON).
    #[arg(long, conflicts_with = "tui")]
    pub stamp: bool,
    /// Open the terminal UI in its Check perspective showing the coverage of each rule,
    /// with the paths, --rule and --type given (not with --summary); `z c` there switches
    /// to the problems.
    #[arg(long, conflicts_with = "summary")]
    pub tui: bool,
    /// With --tui: browse without changing any file.
    #[arg(long, requires = "tui")]
    pub readonly: bool,
    /// With --tui: start without the mouse.
    #[arg(long, requires = "tui")]
    pub no_mouse: bool,
}

#[derive(Args, Debug)]
pub struct EventsCli {
    /// The run's files, or globs (`build/logs/*.log`), relative to the current directory.
    #[arg(value_name = "PATH", required = true, value_hint = ValueHint::AnyPath)]
    pub paths: Vec<String>,
    /// Only events of this type (repeatable).
    #[arg(short = 't', long = "type", value_name = "TYPE")]
    pub types: Vec<String>,
    /// Exit with status 1 on a warning too, and unless every outcome and status of the run is
    /// pass (or out of scope, or no link needed): a gate for CI.
    #[arg(long)]
    pub strict: bool,
    /// Say first what does not pass and why, by test, run and line; count the rest (what
    /// passes, is out of scope or needs no link, and the sources).
    #[arg(long)]
    pub summary: bool,
    /// Show only the items matching this CEL query (see `tyr list --help`) and the targets
    /// linking to them; statuses, counts and the exit status stay the whole run's.
    #[arg(short = 'q', long, value_name = "QUERY")]
    pub query: Option<String>,
    /// Count the items per value of these fields (comma-separated; `type` too) and status,
    /// in place of the lists; with --query, only those it matches.
    #[arg(
        long,
        value_delimiter = ',',
        value_name = "FIELD,…",
        conflicts_with = "summary"
    )]
    pub group_by: Vec<String>,
    /// Judge the project as this version has it, its requirements, tests, links and model: a
    /// release's tag or commit [default: the working tree]. The run's files are read as they
    /// are now. Needs `vcs: git`.
    #[arg(long, value_name = "REV")]
    pub head: Option<String>,
    /// Open the terminal UI on the run, in Check: what is open and why, each item beside it,
    /// `e` the log at the line. The files are read again when they change.
    #[arg(long, conflicts_with_all = ["types", "strict", "summary", "query", "group_by"])]
    pub tui: bool,
    /// With --tui: browse without changing any file.
    #[arg(long, requires = "tui")]
    pub readonly: bool,
    /// With --tui: start without the mouse.
    #[arg(long, requires = "tui")]
    pub no_mouse: bool,
}

const EVENTS_HELP: &str = "\
Examples:
  tyr events build/test-results/*.log          test results of a CI run
  tyr events run.log hil.xml --strict          fail unless everything passed
  tyr events 'logs/*.log' --strict --summary   the same gate, in short: what fails, and why
  tyr events run.log -q 'asil == \"D\"'        only these requirements; judged as a whole
  tyr events run.log --group-by asil           how many pass, fail, … per level
  tyr events 'v0.9/*.log' --head v0.9 --strict the results of a release, at that release
  tyr events 'logs/*.log' --tui                the run in the terminal UI, kept up to date
  tyr events run.log --format json             the same as data

A log line: <tyr-event target=\"ITEM ID\" status=\"passed\"/>, after a
<tyr-event-source type=\"…\" commit=\"…\"/> naming the run. The model's
`events:` and `event_sources:` say what they hold (`tyr model`).";

#[derive(Args, Debug)]
pub struct ReportCli {
    /// Only items in these files or directories (relative to the current directory;
    /// globs allowed).
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    pub paths: Vec<String>,
    /// A baseline: add what changed since this version (the last baseline's tag). Needs
    /// `vcs: git`.
    #[arg(long, value_name = "REV", conflicts_with = "base")]
    pub since: Option<String>,
    /// A change report: the version compared with, as in `tyr impact` (pass the merge base
    /// for a branch). Needs `vcs: git`.
    #[arg(long, value_name = "REV")]
    pub base: Option<String>,
    /// The version reported on, as a clean checkout of it would be, or with --base the changed
    /// version [default: the working tree]. Needs `vcs: git`.
    #[arg(long, value_name = "REV")]
    pub head: Option<String>,
    /// Judge the check as `tyr check --strict` does (wording rules; warnings fail).
    #[arg(long)]
    pub strict: bool,
    /// Only the manifest, the verdict and each section's counts.
    #[arg(long)]
    pub summary: bool,
    /// At most N rows per list; the counts stay whole.
    #[arg(long, value_name = "N")]
    pub limit: Option<usize>,
    /// Only this section (repeatable; the manifest always): verdict, items, trace, open,
    /// reviews, since (baseline); verdict, changed, impact, findings, gaps, reviews, model, inputs
    /// (change).
    #[arg(long, value_name = "SECTION", value_delimiter = ',')]
    pub section: Vec<String>,
    /// A baseline: a field shown for each item, and beside each gap and each item of a run (repeatable)
    /// [default: status in the list of all items, when the model has it].
    #[arg(long, value_name = "FIELD")]
    pub field: Vec<String>,
    /// With --base: how word diffs are marked, html (<del>, <ins>) or markdown (~~old~~ **new**).
    #[arg(long, value_name = "MARKS", default_value = "html", value_parser = ["html", "markdown"])]
    pub diff_marks: String,
    /// With --base: an item's text changed in more words than N is counted, not diffed
    /// [default: 300].
    #[arg(long, value_name = "N")]
    pub diff_limit: Option<usize>,
    /// A baseline: add what the events in these files say, a section per event type as
    /// `tyr events` gives it, and each file's SHA-256 in the manifest (one file, or a glob
    /// in quotes; repeatable).
    #[arg(long, value_name = "PATH", value_hint = ValueHint::AnyPath)]
    pub events: Vec<String>,
    /// With --events: before each event type's lists, its counts per value of these fields
    /// (comma-separated; `type` too), as in `tyr events --group-by`.
    #[arg(
        long,
        value_delimiter = ',',
        value_name = "FIELD,…",
        requires = "events"
    )]
    pub group_by: Vec<String>,
    /// Write the report to FILE instead (relative to -C's DIR): Markdown in one that ends in
    /// .md, a page for a browser in .html, JSON in .json; with another ending --format says which. An earlier report of
    /// tyr's there is replaced, any other file refused.
    #[arg(long, value_name = "FILE", value_hint = ValueHint::FilePath)]
    pub out: Option<PathBuf>,
}

#[derive(Args, Debug)]
pub struct ShowCli {
    /// Items (ids, unique id prefixes, or unique field values), or files and
    /// directories whose items are shown in the order they are written (relative to
    /// the current directory; globs allowed). An argument that is not an existing path
    /// is taken as an item.
    #[arg(required = true, value_name = "ITEM|PATH", value_hint = ValueHint::AnyPath, add = ArgValueCompleter::new(complete::items))]
    pub items: Vec<String>,
    /// Show the text, field names and values exactly as written. By default they are
    /// rendered (as in the TUI: names and values as the model's `display:` shows them) on
    /// a terminal, and shown as written when the output is piped.
    #[arg(long, conflicts_with = "rendered")]
    pub plain: bool,
    /// Render the text as the TUI does (headings, lists, tables, clickable links, field
    /// names and values in plain words), also when the output is piped.
    #[arg(long)]
    pub rendered: bool,
    /// Show each item as the TUI's document view does: only the fields its document's
    /// layout names, where the layout puts them, under a line naming each file and its
    /// layout; no links and no text outside items.
    #[arg(long)]
    pub use_layout: bool,
    /// Open the item in the terminal UI instead, as `tyr tui ITEM` does.
    #[arg(long, conflicts_with_all = ["plain", "rendered", "use_layout"])]
    pub tui: bool,
    /// With --tui: browse without changing any file.
    #[arg(long, requires = "tui")]
    pub readonly: bool,
    /// With --tui: start without the mouse.
    #[arg(long, requires = "tui")]
    pub no_mouse: bool,
}

#[derive(Args, Debug)]
#[command(group(clap::ArgGroup::new("placed").args(["add", "move_section"])))]
#[command(group(clap::ArgGroup::new("hashed").args(["replace", "move_section"])))]
pub struct DocCli {
    /// A directory, pattern or file (relative to the current directory; globs
    /// allowed).
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    pub path: Option<String>,
    /// List the document that holds ITEM (an id, unique id prefix or key);
    /// repeatable. With --tui: open it with ITEM focused.
    #[arg(long, value_name = "ITEM", conflicts_with = "path", add = ArgValueCompleter::new(complete::items))]
    pub containing: Vec<String>,
    /// Show the documents as a tree of their directories.
    #[arg(long, conflicts_with_all = ["plain", "rendered"])]
    pub tree: bool,
    /// List every other Markdown file of the project too: "no items yet" where an item
    /// type may be (a converted specification, whose text `tyr create TYPE FILE --prose
    /// TEXT` makes items of), "no items" where none may (a README).
    #[arg(long, conflicts_with_all = ["containing", "outline", "item_text", "tui"])]
    pub all: bool,
    /// Open the terminal UI in its Document perspective: at ITEM's document with ITEM
    /// focused, at a FILE, or at the first document of a directory or the project.
    #[arg(long, conflicts_with_all = ["tree", "plain", "rendered"])]
    pub tui: bool,
    /// With --tui: browse without changing any file.
    #[arg(long, requires = "tui")]
    pub readonly: bool,
    /// With --tui: start without the mouse.
    #[arg(long, requires = "tui")]
    pub no_mouse: bool,
    /// For a file: show the text, field names and values exactly as written (as when
    /// piped).
    #[arg(long, conflicts_with = "rendered")]
    pub plain: bool,
    /// For a file: render the text as the TUI does (field names and values in plain
    /// words; a Markdown file without items, its prose), also when piped.
    #[arg(long)]
    pub rendered: bool,
    /// For a file: its prose and its items' keys and titles, without item text.
    #[arg(long, conflicts_with_all = ["tree", "tui", "plain", "rendered"])]
    pub outline: bool,
    /// For a file: the outline with each item's text, prose and items in file order, and in
    /// JSON each item's id and the values its layout places (the `item_text` argument of
    /// the `doc` operation).
    #[arg(long, conflicts_with_all = ["tree", "tui", "plain", "rendered", "add", "replace", "from"])]
    pub item_text: bool,
    /// For a file: the outline (or --item-text) from line N on: what holds that line first,
    /// prose cut there.
    #[arg(long, value_name = "N", conflicts_with_all = ["containing", "tree", "tui", "all", "plain", "rendered", "add", "replace", "move_section", "from"])]
    pub from_line: Option<tyr_core::api::document::FromLine>,
    /// Prose of the file to replace (outside every item); it must occur once. With --add,
    /// the `edit_doc` operation (`tyr_edit_doc` over MCP).
    #[arg(long, value_name = "OLD", requires = "with", conflicts_with_all = ["tree", "tui", "outline", "add"])]
    pub replace: Option<String>,
    /// The text to put in place of --replace (empty: remove it).
    #[arg(long, value_name = "NEW", requires = "replace")]
    pub with: Option<String>,
    /// Prose to add: at the end of the file (created if missing), or by --before/--after.
    #[arg(long, value_name = "TEXT", conflicts_with_all = ["tree", "tui", "outline"])]
    pub add: Option<String>,
    /// With --add or --move: just before this item, or before this heading (its text, its
    /// line with #s, or TEXT:LINE).
    #[arg(long, value_name = "ITEM|HEADING", requires = "placed", conflicts_with = "after", add = ArgValueCompleter::new(complete::items))]
    pub before: Option<String>,
    /// With --add or --move: just after this item, or after the whole chapter of this
    /// heading.
    #[arg(long, value_name = "ITEM|HEADING", requires = "placed", add = ArgValueCompleter::new(complete::items))]
    pub after: Option<String>,
    /// With --add: under this heading, after its own text and items (a heading: as its last
    /// subchapter). With --move: as the last subchapter of this heading.
    #[arg(long, value_name = "HEADING", requires = "placed", conflicts_with_all = ["before", "after"])]
    pub under: Option<String>,
    /// Move a chapter of the file: the heading (its text, its line with #s, or TEXT:LINE), its
    /// prose, items and subchapters, up to the next heading of the same or a higher level;
    /// --before/--after an item or heading, --under a heading, or to the end of --to. It
    /// takes the level of the heading it goes next to; items keep their text, ids, links and
    /// fingerprints, and a place where one would stand under another heading is refused.
    #[arg(long = "move", value_name = "HEADING", conflicts_with_all = ["tree", "tui", "outline", "add", "replace", "from", "item_text"])]
    pub move_section: Option<String>,
    /// With --move: the Markdown file the chapter goes to (created if missing, with the
    /// chapter's heading as its title).
    #[arg(long, value_name = "FILE", requires = "move_section", value_hint = ValueHint::FilePath)]
    pub to: Option<String>,
    /// Several edits in one go: a JSON list of edits, each with the arguments of the
    /// `edit_doc` operation (replace, with, add, before, after, under, move, to, file), from a
    /// file or `-`; all or nothing.
    #[arg(long, value_name = "FILE", value_hint = ValueHint::FilePath,
          conflicts_with_all = ["replace", "add", "tree", "tui", "outline"])]
    pub from: Option<String>,
    /// With --replace: the hash of the prose it replaces as last read (each part's `hash` in
    /// `tyr doc FILE --outline --format json`); the edit is refused if that prose changed
    /// since. With --move: the `hash` of the heading in `headings` there, of its whole
    /// chapter.
    #[arg(long, value_name = "HASH", requires = "hashed")]
    pub expected: Option<String>,
    /// With --replace: replace the first place the text stands on or after line N, when it
    /// stands in several. With --move, --before, --after or --under: the first such heading on
    /// or after line N, when several read the same.
    #[arg(long, value_name = "N")]
    pub line: Option<usize>,
}

#[derive(Args, Debug)]
pub struct EditCli {
    /// Item id, unique id prefix, or unique field value.
    #[arg(add = ArgValueCompleter::new(complete::items))]
    pub item: String,
}

#[derive(Args, Debug)]
pub struct ImpactCli {
    /// The version to compare with [default: the last commit].
    #[arg(long, value_name = "REV")]
    pub base: Option<String>,
    /// The changed version [default: the working tree, uncommitted changes included].
    #[arg(long, value_name = "REV")]
    pub head: Option<String>,
    /// Only changes in these files or directories (relative to the current directory;
    /// globs allowed). Affected items elsewhere are still listed.
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    pub paths: Vec<String>,
    /// Open the terminal UI in its Impact perspective, compared with --base, the tree
    /// limited to the paths (not with --head: it compares with the working tree).
    #[arg(long, conflicts_with = "head")]
    pub tui: bool,
    /// With --tui: browse without changing any file.
    #[arg(long, requires = "tui")]
    pub readonly: bool,
    /// With --tui: start without the mouse.
    #[arg(long, requires = "tui")]
    pub no_mouse: bool,
}

#[derive(Args, Debug)]
pub struct ProjectsCli {
    /// Also list projects the location files know that this project does not use.
    #[arg(long)]
    pub all: bool,
    #[command(subcommand)]
    pub action: Option<ProjectsAction>,
}

#[derive(Args, Debug)]
pub struct LogCli {
    /// An item (id, unique id prefix, or unique field value), or files and directories
    /// (relative to the current directory; globs allowed). An argument that is not an
    /// existing path is taken as an item.
    #[arg(value_name = "ITEM|PATH", value_hint = ValueHint::AnyPath, add = ArgValueCompleter::new(complete::items))]
    pub targets: Vec<String>,
    /// At most this many commits.
    #[arg(short = 'n', long, value_name = "N", default_value_t = 20)]
    pub limit: usize,
    /// How far back to look: at most N commits of the history, whether they changed
    /// items or not (for an item, of the commits that changed it) [default: 1000],
    /// or `all`; 0 shows only the uncommitted changes. A log that stops before the
    /// beginning of the history ends with how to go on.
    #[arg(long, value_name = "N|all")]
    pub depth: Option<tyr_core::api::history::Depth>,
    /// Only the commits since this date (`2026-12-19`, `yesterday`, `1 week ago`) or
    /// version (a commit, branch or tag). The log says which commit a date became: the last
    /// one made by then. Uncommitted changes are listed as always.
    #[arg(long, value_name = "DATE|REV")]
    pub since: Option<String>,
    /// Go on where an earlier log stopped: the `--next` it ended with, with the same
    /// other arguments. Leaves out the uncommitted changes, which came with it.
    #[arg(long, value_name = "NEXT")]
    pub next: Option<String>,
    /// Under each commit, show what it changed, as `tyr diff -c` does: fields, links
    /// and text of the item, or of each item the commit changed. The options below
    /// imply it; with --only or --field, commits that changed nothing in those parts
    /// are left out.
    #[arg(short = 'p', long)]
    pub patch: bool,
    #[command(flatten)]
    pub opts: DiffOpts,
    /// Open the log in the terminal UI's Log perspective, with what the selected commit
    /// changed beside it. Older commits are read as you scroll (not with -n or -p);
    /// --only and --field set what the diff shows, without leaving out commits.
    #[arg(long, conflicts_with_all = ["patch", "limit", "depth", "since", "next"])]
    pub tui: bool,
}

#[derive(Args, Debug)]
pub struct LinkCli {
    /// FROM [LINKTYPE] TO…; with --query, [LINKTYPE] TO…; with --instead-of, FROM…
    /// [LINKTYPE] TO. The word before TO is the link type when the model has one of that name.
    #[arg(num_args = 1.., required = true, value_name = "ITEM", add = ArgValueCompleter::new(complete::link_args))]
    pub args: Vec<String>,
    /// Instead of FROM: every item this CEL query finds, as `tyr list -q` does. Obsolete
    /// ones are left out and counted, unless the query uses `obsolete`.
    #[arg(short = 'q', long, value_name = "QUERY")]
    pub query: Option<String>,
    /// Point the links to OLD at TO instead, in one step; they then need a review. OLD may be
    /// an item that is gone, by the id its links are written with.
    #[arg(long, value_name = "OLD", add = ArgValueCompleter::new(complete::items))]
    pub instead_of: Option<String>,
    /// Write the link without its target's fingerprint, as needing a review: `tyr check`
    /// warns unreviewed-link until `tyr review FROM --to TO` confirms it. For a link
    /// brought in from another tool where it needed a review. No effect for a link type
    /// without `review: true`, nor on a link that exists already. A link to an obsolete item
    /// gets no fingerprint either way.
    #[arg(long)]
    pub unreviewed: bool,
    /// The hash of FROM as last read (`tyr show --format json`): refuse the change if
    /// the item changed since.
    #[arg(long, value_name = "HASH")]
    pub expected: Vec<String>,
}

#[derive(Args, Debug)]
pub struct RefCli {
    /// The item, or the Markdown document's file, to write the reference in.
    #[arg(value_name = "FROM", add = ArgValueCompleter::new(complete::items))]
    pub from: String,
    /// The items referred to (several with --list or --table); PROJECT:ITEM for another
    /// project's. With --remove, those whose references to remove (a target no item has
    /// by the id the reference writes).
    #[arg(value_name = "TO", required_unless_present_any = ["query", "line", "all"], add = ArgValueCompleter::new(complete::items))]
    pub to: Vec<String>,
    /// How the reference shows its target: key (its key, else its short id) or key-title.
    #[arg(long, value_parser = ["key", "key-title"])]
    pub show: Option<String>,
    /// The text that becomes the reference (default: the target's key); it must stand once
    /// in the text, outside tags and code.
    #[arg(long, conflicts_with = "list")]
    pub mention: Option<String>,
    /// Add the items to a `<tyr-list>` instead: the last one in FROM, else a new one at the
    /// end of its text.
    #[arg(long, conflicts_with_all = ["table", "columns"])]
    pub list: bool,
    /// Also show the items this CEL query finds (see `tyr list --help`), kept up to date by
    /// `tyr check --fix`: a `<tyr-query>` in the list (implies --list), or with --table in
    /// the table.
    #[arg(short = 'q', long, value_name = "QUERY", conflicts_with = "mention")]
    pub query: Option<String>,
    /// With --query: order its items by key (numbers as numbers) or by file (the default).
    #[arg(long, value_parser = ["file", "key"], requires = "query")]
    pub sort: Option<String>,
    /// With --query: keep its first N items.
    #[arg(long, value_name = "N", requires = "query")]
    pub limit: Option<usize>,
    /// With --query: the project it queries, an external's id or its last part (default:
    /// this one), written as the query's `project`.
    #[arg(long, value_name = "ID", requires = "query")]
    pub query_project: Option<String>,
    /// Add the items (and the query) to a `<tyr-table>`: the last one in FROM, else a new
    /// one with the columns key and title.
    #[arg(long, conflicts_with = "mention")]
    pub table: bool,
    /// The columns of a new table (implies --table), as `tyr list --select` names them, or
    /// fields of a project whose items it lists: --columns key,title,status.
    #[arg(
        long,
        value_name = "COLUMN",
        value_delimiter = ',',
        conflicts_with = "mention"
    )]
    pub columns: Vec<String>,
    /// The hash of FROM, when it is an item, as last read (`tyr show --format json`): refuse the change if
    /// the item changed since. For a document, with --remove --line N: the `list_hash` that `tyr doc
    /// --outline --format json` gives of that list or table, which is removed also where it moved to, and never
    /// another
    #[arg(long, value_name = "HASH")]
    pub expected: Option<String>,
    /// Where a new list or table goes in a document (FROM a file): before this item, or
    /// before this heading (its text, or its line with #s). Default: the document's end.
    #[arg(long, value_name = "ITEM|HEADING", conflicts_with_all = ["after", "mention", "remove"])]
    pub before: Option<String>,
    /// Where a new list or table goes in a document: after this item, or at the end of
    /// this heading's section.
    #[arg(long, value_name = "ITEM|HEADING", conflicts_with_all = ["mention", "remove"])]
    pub after: Option<String>,
    /// Remove instead: the references to TO in FROM (a mention keeps its text; an entry of
    /// a list or table goes, and a list or table left empty goes whole), or with --line
    /// the list or table on that line.
    #[arg(long, conflicts_with_all = ["show", "mention", "list", "query", "table", "columns"])]
    pub remove: bool,
    /// With --remove: a line of the list or table to remove whole, or with TO to take only
    /// those items out of (`tyr doc FILE --outline` gives it). With a heading as --before or
    /// --after: the first such heading on or after line N, when several read the same.
    #[arg(long, value_name = "N")]
    pub line: Option<usize>,
    /// Write every key of this project's items typed as plain text in FROM as a reference: in
    /// an item's text, or in a file's text and the texts of its items. Code, headings, links,
    /// an item's own key and obsolete items are left alone, and so is a key that a listed
    /// project has too, which is named. Links to these items that were reviewed stay so.
    #[arg(long, conflicts_with_all = ["to", "show", "mention", "list", "query", "table", "columns", "before", "after", "remove", "line"])]
    pub all: bool,
    /// With --all: write nothing, say what would become references.
    #[arg(long, requires = "all")]
    pub check: bool,
}

#[derive(Args, Debug)]
pub struct UnlinkCli {
    /// FROM [LINKTYPE] TO…; with --query, [LINKTYPE] TO…. The word before TO is the link
    /// type when the model has one of that name.
    #[arg(num_args = 1.., required = true, value_name = "ITEM", add = ArgValueCompleter::new(complete::unlink_args))]
    pub args: Vec<String>,
    /// Instead of FROM: remove them from every item this CEL query finds, as `tyr list -q`
    /// does. Obsolete ones are left out and counted, unless the query uses `obsolete`.
    #[arg(short = 'q', long, value_name = "QUERY")]
    pub query: Option<String>,
    /// The hash of FROM as last read (`tyr show --format json`): refuse the change if
    /// the item changed since.
    #[arg(long, value_name = "HASH")]
    pub expected: Vec<String>,
}

#[derive(Args, Debug)]
pub struct SetCli {
    /// The items, then NAME=VALUE.
    ///
    /// ITEM is an id, unique id prefix, or unique field value; or a document's path alone, to
    /// set its own fields (those `documents:` declares, written in its `<tyr-doc>` tag). The
    /// first word is an item, unless --query gives them, and so are those after it up to the
    /// first NAME=VALUE.
    ///
    /// NAME=VALUE (repeatable in one call): an empty VALUE removes the field. In a unique
    /// field a value ending in `#` takes the next free number (`key=SW-ARCH-#`), for several
    /// items one after the other. A multiple field takes NAME=A,B for all its values,
    /// NAME+=C to add values and NAME-=A to remove them. A new key is also written in the
    /// references, lists and tables that show the old one.
    #[arg(value_name = "ITEM|NAME=VALUE", required_unless_present = "query", add = ArgValueCompleter::new(complete::set_args))]
    pub args: Vec<String>,
    /// Instead of ITEM: every item this CEL query finds, as `tyr list -q` does. Obsolete
    /// ones are left out and counted, unless the query uses `obsolete`.
    #[arg(short = 'q', long, value_name = "QUERY")]
    pub query: Option<String>,
    /// Write nothing: say what would change, in how many files, how many reviewed links
    /// would turn suspect, and for a key which references would be rewritten; for a title or
    /// text also what `tyr check` would then report.
    #[arg(long)]
    pub check: bool,
    /// NAME=VALUE as `create` takes it (repeatable): the same as the positional form.
    #[arg(short = 'f', long, value_name = "NAME=VALUE", add = ArgValueCompleter::new(complete::set_args))]
    pub field: Vec<String>,
    /// A new title (Markdown), written where the current one is (the heading, first line or first
    /// sentence).
    #[arg(long)]
    pub title: Option<String>,
    /// Text of the item to replace; it must occur once, between the item's tags.
    #[arg(long, value_name = "OLD", requires = "with")]
    pub replace: Option<String>,
    /// The text to put in place of --replace (empty: remove it).
    #[arg(long, value_name = "NEW", requires = "replace")]
    pub with: Option<String>,
    /// The item's new text. In Markdown a title written as a heading is kept unless TEXT
    /// starts with a heading; else TEXT is the whole text, title line included. With
    /// --title, the text below the new title. `-` reads it from standard input.
    #[arg(long, value_name = "TEXT", conflicts_with_all = ["replace", "from"])]
    pub text: Option<String>,
    /// Several replacements, applied in order, all or nothing: a JSON list of
    /// `{"replace": …, "with": …}` from FILE, or `-` for standard input (the `edits`
    /// argument).
    #[arg(long, value_name = "FILE")]
    pub from: Option<String>,
    /// The items' hashes as last read (`tyr show --format json`), one per ITEM in order:
    /// refuse the change if any changed since.
    #[arg(long, value_name = "HASH", value_delimiter = ',')]
    pub expected: Vec<String>,
}

#[derive(Args, Debug)]
pub struct DeleteCli {
    /// Item ids, unique id prefixes, or unique field values; FILE:LINE for one of several
    /// items with the same id, by any line of it.
    #[arg(required = true, add = ArgValueCompleter::new(complete::items))]
    pub item: Vec<String>,
    /// The items' hashes as last read (`tyr show --format json`), one per ITEM in order:
    /// refuse the change if any changed since.
    #[arg(long, value_name = "HASH", value_delimiter = ',')]
    pub expected: Vec<String>,
    /// Delete even released items, and when references, lists or tables name the items: they
    /// then dangle (`dangling-ref` in the answer). Links still refuse.
    #[arg(long)]
    pub force: bool,
    /// Keep each item's text in its place as the document's prose: only its tags, fields
    /// and links go. Turns an item made with `tyr create TYPE FILE --prose TEXT` back into
    /// text; a heading --title added stays. Markdown items only.
    #[arg(long)]
    pub keep_text: bool,
}

#[derive(Args, Debug)]
pub struct MoveCli {
    /// Item ids, unique id prefixes, or unique field values, in the order they land.
    #[arg(required_unless_present = "query", conflicts_with = "query", add = ArgValueCompleter::new(complete::items))]
    pub item: Vec<String>,
    /// Instead of ITEM: every item this CEL query finds, in the order `tyr list -q` gives
    /// them. Obsolete ones are left out and counted, unless the query uses `obsolete`.
    #[arg(short = 'q', long, value_name = "QUERY")]
    pub query: Option<String>,
    /// Put them just before this item (in a Markdown file).
    #[arg(long, value_name = "ITEM", conflicts_with = "after", add = ArgValueCompleter::new(complete::items))]
    pub before: Option<String>,
    /// Put them just after this item.
    #[arg(long, value_name = "ITEM", add = ArgValueCompleter::new(complete::items))]
    pub after: Option<String>,
    /// Put them under this heading of --to, else of their own document: last in its own text,
    /// before its first subheading. HEADING is its text, or its whole line with the `#`s.
    #[arg(long, value_name = "HEADING", conflicts_with_all = ["before", "after"])]
    pub under: Option<String>,
    /// With --under: right below the heading, above its text and items.
    #[arg(long, requires = "under")]
    pub first: bool,
    /// In a source file: above the code on line N of --to, else of their own file, and its
    /// attributes (in C and C++ the whole declaration), after the items in the comment there. With --under: the first such heading
    /// on or after line N, when several read the same.
    #[arg(long, value_name = "N", conflicts_with_all = ["before", "after"])]
    pub line: Option<usize>,
    /// With --line and without --under: the code on that line as last read; refuse the move if
    /// the line holds other code now.
    #[arg(long, value_name = "CODE", requires = "line", conflicts_with = "under")]
    pub expected_line: Option<String>,
    /// The file to move them to (created if missing): at its end, or with --before, --after,
    /// --under or --line naming a place in it.
    #[arg(long, value_name = "FILE")]
    pub to: Option<String>,
    /// The items' hashes as last read (`tyr show --format json`), one per ITEM in order:
    /// refuse the change if any changed since.
    #[arg(long, value_name = "HASH", value_delimiter = ',')]
    pub expected: Vec<String>,
}

#[derive(Args, Debug)]
pub struct ObsoleteCli {
    /// Item id, unique id prefix, or unique field value.
    #[arg(add = ArgValueCompleter::new(complete::items))]
    pub item: String,
    /// Make the item active again.
    #[arg(long)]
    pub undo: bool,
    /// The item's hash as last read (`tyr show --format json`): refuse the change if
    /// the item changed since.
    #[arg(long, value_name = "HASH")]
    pub expected: Option<String>,
}

#[derive(Args, Debug)]
pub struct ReviewCli {
    /// Items (id, unique id prefix or key) or paths (files, directories, globs).
    #[arg(value_name = "ITEM|PATH", add = ArgValueCompleter::new(complete::items))]
    pub targets: Vec<String>,
    /// Only links of this type.
    #[arg(long, value_name = "LINKTYPE", add = ArgValueCompleter::new(complete::link_types))]
    pub link: Option<String>,
    /// Only links to this item.
    #[arg(long, value_name = "ITEM", add = ArgValueCompleter::new(complete::items))]
    pub to: Option<String>,
    /// Hash of the --to item as you last read it (`tyr show` gives it): refused, with
    /// nothing marked, when that item changed since. With one ITEM.
    #[arg(long, value_name = "HASH", requires = "to", conflicts_with_all = ["list", "tui"])]
    pub expected: Option<String>,
    /// Mark the links of this group reviewed, as --list named it (with the same ITEM|PATH,
    /// --link, --to and --query): refused, with nothing marked, when anything in the group
    /// changed since.
    #[arg(long, value_name = "ID", conflicts_with_all = ["list", "expected", "no_reviewed_version", "stamp", "strict", "tui"])]
    pub group: Option<String>,
    /// Take the reviews of ITEM's links back, those --to and --link name only: the links wait
    /// for review again. Each gets the mark of the last commit, or where that has the review
    /// too, the one before the commit that recorded it; none where that is not known, or is of
    /// the target's text of now.
    #[arg(long, requires = "targets", conflicts_with_all = ["expected", "group", "query", "list", "all", "limit", "no_reviewed_version", "stamp", "strict", "tui"])]
    pub undo: bool,
    /// Only links written in items this CEL query finds (see `tyr list --help`).
    #[arg(short = 'q', long, value_name = "QUERY", conflicts_with = "tui")]
    pub query: Option<String>,
    /// List the links to review instead of marking them reviewed.
    #[arg(long)]
    pub list: bool,
    /// When listing: the reviewed links too, each with the commit that recorded its review (in
    /// the project's history, so not who judged) and what of its own item changed since.
    #[arg(long, conflicts_with_all = ["group", "expected", "tui"])]
    pub all: bool,
    /// When listing: at most N links, those to judge one by one first; every group is
    /// listed whole and the counts stay those of all.
    #[arg(long, value_name = "N", conflicts_with_all = ["group", "tui"])]
    pub limit: Option<usize>,
    /// Leave out the version each link was reviewed against and what changed since, in a list
    /// and in the answer of a review: no history is read.
    #[arg(long, conflicts_with = "tui")]
    pub no_reviewed_version: bool,
    /// When listing: name the list's source, as `tyr check --stamp` does.
    #[arg(long, conflicts_with = "tui")]
    pub stamp: bool,
    /// When listing: exit with status 1 when any link is listed, to review or not
    /// reviewed, the list printed all the same: a gate for CI (it passes in a model that
    /// reviews no link type).
    #[arg(long, conflicts_with = "tui")]
    pub strict: bool,
    /// Open the terminal UI in its Review perspective: the links to review, of the paths
    /// given with --list, or of the item given with --list focused (not with --link or
    /// --to; R there marks a link reviewed).
    #[arg(long, conflicts_with_all = ["link", "to"])]
    pub tui: bool,
    /// With --tui: browse without changing any file.
    #[arg(long, requires = "tui")]
    pub readonly: bool,
    /// With --tui: start without the mouse.
    #[arg(long, requires = "tui")]
    pub no_mouse: bool,
}

#[derive(Args, Debug)]
pub struct ModelCli {
    /// Print the JSON Schema of tyr-model.yaml.
    #[arg(long, conflicts_with_all = ["replace", "content", "check", "raw", "from"])]
    pub schema: bool,
    /// Print tyr-model.yaml as written, with its comments, even when it is not valid.
    #[arg(long, conflicts_with_all = ["replace", "content", "check", "from"])]
    pub raw: bool,
    /// Text of tyr-model.yaml to replace; it must occur once.
    #[arg(
        long,
        value_name = "OLD",
        requires = "with",
        conflicts_with = "content"
    )]
    pub replace: Option<String>,
    /// The text to put in place of --replace (empty: remove it).
    #[arg(long, value_name = "NEW", requires = "replace")]
    pub with: Option<String>,
    /// The whole new tyr-model.yaml; `-` reads it from standard input.
    #[arg(long, value_name = "TEXT")]
    pub content: Option<String>,
    /// Several replacements, applied in order, all or nothing: a JSON list of
    /// `{"replace": …, "with": …}` from FILE, or `-` for standard input (the `edits`
    /// argument).
    #[arg(long, value_name = "FILE", value_hint = ValueHint::FilePath,
          conflicts_with_all = ["replace", "content"])]
    pub from: Option<String>,
    /// Only validate (the change, or the current file); write nothing.
    #[arg(long)]
    pub check: bool,
    /// The file's hash as last read (`tyr model --raw --format json`): refuse the change
    /// if the file changed since.
    #[arg(long, value_name = "HASH", conflicts_with_all = ["schema", "raw"])]
    pub expected: Option<String>,
    /// Open the terminal UI in its Model perspective: the trace of the types, the coverage
    /// rules with their counts, the types with their fields (v: the file as written).
    #[arg(long, conflicts_with_all = ["schema", "raw", "replace", "content", "from", "check"])]
    pub tui: bool,
    /// With --tui: browse without changing any file.
    #[arg(long, requires = "tui")]
    pub readonly: bool,
    /// With --tui: start without the mouse.
    #[arg(long, requires = "tui")]
    pub no_mouse: bool,
}

#[derive(Args, Debug)]
pub struct SchemaCli {
    /// Only this operation.
    pub operation: Option<String>,
}

#[derive(Args, Debug)]
pub struct TuiCli {
    /// Start focused on this item; needed only to give an item together with paths,
    /// or an item named like an existing file (otherwise: `tyr tui ITEM`).
    #[arg(long, value_name = "ITEM", add = ArgValueCompleter::new(complete::items))]
    pub id: Option<String>,
    /// Start with the tree filtered by this CEL query (see `tyr list --help`).
    #[arg(short = 'q', long, value_name = "QUERY")]
    pub query: Option<String>,
    /// Files of a test run, for Results in Check (`z e`) and the item pane: what is open and
    /// why, as `tyr events` says it (one file, or a glob in quotes; repeatable).
    #[arg(long, value_name = "PATH", value_hint = ValueHint::AnyPath)]
    pub events: Vec<String>,
    /// Browse without changing any file: `e` opens no editor (with --mcp, the agent only reads too).
    #[arg(long)]
    pub readonly: bool,
    /// Start without the mouse, so that the terminal selects text as usual (M turns
    /// it on; see `tui: mouse` in tyr-config.yml).
    #[arg(long)]
    pub no_mouse: bool,
    /// Also serve MCP over HTTP at /mcp for an agent, with a token of its own: its
    /// writes show at once, and its requests to look at something are listed under `!`.
    /// `P` shows the address and the token.
    #[arg(long)]
    pub mcp: bool,
    /// The MCP endpoint offers only the tools that change no project file, while you edit in the terminal UI.
    #[arg(long, requires = "mcp")]
    pub mcp_readonly: bool,
    /// The MCP endpoint in file mode (see `tyr mcp --files`).
    #[arg(long, requires = "mcp", conflicts_with_all = ["mcp_readonly", "readonly"])]
    pub mcp_files: bool,
    /// The port to serve MCP on (default: a free one).
    #[arg(long, value_name = "N", requires = "mcp")]
    pub port: Option<u16>,
    /// An item to start on (id, unique id prefix, or unique field value), or files and
    /// directories to limit the tree to (relative to the current directory; globs
    /// allowed). One argument that is not an existing path is taken as an item.
    #[arg(value_name = "ITEM|PATH", value_hint = ValueHint::AnyPath, add = ArgValueCompleter::new(complete::items))]
    pub targets: Vec<String>,
}

#[derive(Args, Debug)]
pub struct McpCli {
    /// Only expose the tools that change no project file (reads, `tyr_guide`, `tyr_pins`,
    /// `tyr_point`); without a project it does not start.
    #[arg(long, conflicts_with = "write_externals")]
    pub readonly: bool,
    /// Let tools with `project` change the external projects too, each checked against
    /// its own model, but not one the model marks `readonly: true`; without it they are
    /// read-only from here.
    #[arg(long)]
    pub write_externals: bool,
    /// File mode: the assistant edits the items' files with its own tools; text results
    /// give each item of the project as file:line-end, and the instructions say to run
    /// tyr_assign_ids afterwards (ids, links and references written by key, the text tyr
    /// writes) and tyr_check. The write tools stay.
    #[arg(long, conflicts_with = "readonly")]
    pub files: bool,
    /// Serve on this TCP port instead of standard input and output: MCP over Streamable
    /// HTTP at /mcp (0 takes a free port).
    #[arg(long, value_name = "N")]
    pub port: Option<u16>,
    /// The address to listen on (default 127.0.0.1), printed as the server's; another than
    /// loopback needs --allowed-host.
    #[arg(long, value_name = "ADDR", requires = "port")]
    pub host: Option<std::net::IpAddr>,
    /// A host name clients use to reach the server, besides loopback's (repeatable).
    #[arg(long, value_name = "HOST", requires = "port")]
    pub allowed_host: Vec<String>,
    /// The bearer token clients must send (default: $TYR_MCP_TOKEN, else one kept per
    /// project in your runtime directory, so client settings survive restarts).
    #[arg(long, value_name = "TOKEN", requires = "port")]
    pub token: Option<String>,
}

const PINS_HELP: &str = "\
Examples:
  tyr pin SW-BRK-1 SW-BRK-2          pin two items, last in the list
  tyr pin requirements/overview.md   pin a document
  tyr pin SW-BRK-2 --at 1            move it to the top
  tyr pins                           list them, numbered
  tyr unpin SW-BRK-1                 take one off (tyr unpin --all: every one)

Where: $TYR_STATE_DIR, else $XDG_STATE_HOME/tyr or ~/.local/state/tyr (Linux),
~/Library/Application Support/tyr (macOS), %LOCALAPPDATA%\\tyr-state (Windows);
a file per project root under pins/. `tyr pins` names it.";

#[derive(Args, Debug)]
pub struct PinsCli {}

#[derive(Args, Debug)]
pub struct PinCli {
    /// Items to pin: id, unique id prefix, key, PROJECT:KEY, a document's path or
    /// PROJECT:path.
    #[arg(value_name = "ITEM", add = ArgValueCompleter::new(complete::items))]
    pub items: Vec<String>,
    /// Put them at this place in the list, 1 the first (moving one already pinned).
    #[arg(long, value_name = "N")]
    pub at: Option<usize>,
}

#[derive(Args, Debug)]
pub struct UnpinCli {
    /// Items to unpin, as for `tyr pin`.
    #[arg(value_name = "ITEM", conflicts_with = "all", add = ArgValueCompleter::new(complete::items))]
    pub items: Vec<String>,
    /// Unpin every item.
    #[arg(long)]
    pub all: bool,
}

#[derive(Args, Debug)]
pub struct PointCli {
    /// One item to point at (id, unique id prefix, or unique field value).
    #[arg(value_name = "ITEM", add = ArgValueCompleter::new(complete::items))]
    pub item: Option<String>,
    /// A file to point at as a document, relative to the project root.
    #[arg(long, value_name = "PATH", conflicts_with = "item")]
    pub file: Option<String>,
    /// The line of --file to show.
    #[arg(long, value_name = "N", requires = "file")]
    pub line: Option<usize>,
    /// The perspective: browse, doc, search, check, review, impact, log or model.
    #[arg(long, value_name = "NAME")]
    pub perspective: Option<String>,
    /// Several places, or places of any kind, each with a note: a JSON list (`-` reads it
    /// from standard input). See the kinds below.
    #[arg(long, value_name = "JSON")]
    pub targets: Option<String>,
    /// What was done and why to look: Markdown, at most 2000 characters (`-` reads it
    /// from standard input).
    #[arg(long, short, value_name = "TEXT")]
    pub message: Option<String>,
    /// The project the places are in (an external's id), else the opened one.
    #[arg(long, value_name = "ID")]
    pub project: Option<String>,
    /// What the user did with an earlier request: never waits.
    #[arg(long, value_name = "REQUEST", conflicts_with_all = ["item", "file", "perspective", "targets", "message", "withdraw"])]
    pub status: Option<String>,
    /// Take back an open request of yours: it leaves every UI.
    #[arg(long, value_name = "REQUEST", conflicts_with_all = ["item", "file", "perspective", "targets", "message"])]
    pub withdraw: Option<String>,
}

#[derive(Args, Debug)]
pub struct WebuiCli {
    /// Open the browser on this item (id, unique id prefix, or unique field value).
    #[arg(value_name = "ITEM", add = ArgValueCompleter::new(complete::items))]
    pub item: Option<String>,
    /// What a shell made of a pattern after `--events`, for a message that says so.
    #[arg(hide = true)]
    pub more: Vec<String>,
    /// The port to serve on (default: webui.port in tyr-config.yml, else a free one).
    #[arg(long, value_name = "N")]
    pub port: Option<u16>,
    /// The address to listen on (default 127.0.0.1), printed and opened as the server's;
    /// for one person reaching their own server, not for a team. Another than loopback
    /// needs --allowed-host.
    #[arg(long, value_name = "ADDR")]
    pub host: Option<std::net::IpAddr>,
    /// A host name the browser uses to reach the server, besides loopback's (repeatable).
    #[arg(long, value_name = "HOST")]
    pub allowed_host: Vec<String>,
    /// Print the address instead of opening the browser.
    #[arg(long)]
    pub no_open: bool,
    /// Files of a test run, for Results in Check and the item pane: what is open and why, as
    /// `tyr events` says it (one file, or a glob in quotes; repeatable).
    #[arg(long, value_name = "PATH", value_hint = ValueHint::AnyPath)]
    pub events: Vec<String>,
    /// Judge them at this revision, not by the project as it is now: with the requirements,
    /// tests and model it had then (as `tyr events --head`).
    #[arg(long, value_name = "REV", requires = "events")]
    pub head: Option<String>,
    /// Browse without changing any file (with --mcp, the agent only reads too). Refused while a
    /// web UI that changes files runs for the project.
    #[arg(long, conflicts_with = "write_externals")]
    pub readonly: bool,
    /// With --mcp: let the agent change the external projects too (the web UI changes
    /// the project you choose in the top bar, an external one included).
    #[arg(long, requires = "mcp")]
    pub write_externals: bool,
    /// Also serve MCP over HTTP at /mcp, with a token of its own.
    #[arg(long)]
    pub mcp: bool,
    /// The MCP endpoint offers only the tools that change no project file, while you edit in the browser.
    #[arg(long, requires = "mcp")]
    pub mcp_readonly: bool,
    /// The MCP endpoint in file mode (see `tyr mcp --files`).
    #[arg(long, requires = "mcp", conflicts_with_all = ["mcp_readonly", "readonly"])]
    pub mcp_files: bool,
}

#[derive(Args, Debug)]
pub struct ConfigCli {
    /// Write a commented tyr-config.yml there (refused if one exists).
    #[arg(long)]
    pub init: bool,
}

#[derive(Args, Debug)]
pub struct SelfTestCli {
    /// Also write the report to PATH: one file when it ends in .md, .html (a page for a
    /// browser) or .json, else a directory, as tyr-self-test-VERSION-TARGET.md and .json
    /// there; the output is then the report's head.
    #[arg(long, value_name = "PATH", value_hint = ValueHint::AnyPath)]
    pub out: Option<PathBuf>,
    /// Lay the cases out under DIR instead of the system's temporary directory (not
    /// inside a git work tree or a project).
    #[arg(long, value_name = "DIR", value_hint = ValueHint::DirPath)]
    pub work: Option<PathBuf>,
    /// Also run your own cases: each directory in DIR a project with its expected.json,
    /// as tyr's cases are; reported apart, as team cases.
    #[arg(long, value_name = "DIR", value_hint = ValueHint::DirPath)]
    pub cases: Option<PathBuf>,
    /// Write the expected.json of each of your cases that has no report yet, from this
    /// run (read it before committing it); one that has a report is never changed. A run
    /// that wrote one does not pass: run again without --bless to check against it.
    #[arg(long, requires = "cases")]
    pub bless: bool,
    /// Also write the results as events to FILE: one `<tyr-event>` per case of tyr's, for
    /// `tyr events`; written whatever the verdict.
    #[arg(long, value_name = "FILE", value_hint = ValueHint::FilePath)]
    pub events: Option<PathBuf>,
}

const SELF_TEST_HELP: &str = concat!(
    "Examples:\n",
    "  tyr self-test                     run, print the report as Markdown\n",
    "  tyr self-test --out reports       write reports/tyr-self-test-*.md and .json\n",
    "  tyr self-test --out test.html     write this one file, a page for a browser\n",
    "  tyr self-test --format json       the report as JSON\n",
    "  tyr self-test --events ev.log     also write the results as events\n",
    "  tyr self-test --cases acceptance  also run your cases in acceptance/\n",
    "  tyr self-test --cases acceptance --bless\n",
    "                                    write expected.json of your new cases\n",
    "\n",
    "A case of yours is a directory holding a project (its tyr-model.yaml and files) and\n",
    "expected.json: `args` (written by hand: --strict; --unscanned, --require-externals\n",
    "for check; --type T, --rule R for coverage; --events PATH for events, info and\n",
    "report, --query Q for events, --group-by F and --head REV for events and report; and\n",
    "paths), `codes` (optional: the diagnostic codes its check or events must give) and the\n",
    "reports, which --bless writes.\n",
);

#[derive(Args, Debug)]
pub struct CompletionsCli {
    /// Shell to enable completion for.
    #[arg(value_enum)]
    pub shell: ShellArg,
}

const CONFIG_HELP: &str = "\
tyr-config.yml holds your settings (not a project's): the editor that `tyr edit`,
`tyr create --edit` and `e` in the TUI open, at the item's line, whether the TUI starts
with the mouse on, and how often the open UIs walk the whole tree (watch.walk_every, in
seconds, 15 unless set). Its place:
  $TYR_CONFIG if set, else
  Linux, WSL   $XDG_CONFIG_HOME/tyr/ or ~/.config/tyr/
  macOS        ~/.config/tyr/ if it exists, else ~/Library/Application Support/tyr/
  Windows      %APPDATA%\\tyr\\

Example:
  editor:
    command: code --wait --goto {file}:{line}:{column}
  watch:
    walk_every: 30";

const LIST_HELP: &str = "\
Query language (CEL, https://cel.dev). Per item:
  id, type, file, line, title, data, key   strings (line is an int; key: else the short id)
  fields                                   map of all fields; every field is also a variable
  links                                    list of {type, target}
  obsolete                                 bool; using it also lists obsolete items
  reaches(item[, link])       an outgoing link path leads to item
  reached_by(item[, link])    item has an outgoing link path to this one
  related(item)               a direct link to or from item
                              (item may be another project's: a key, or PROJECT:REF)
  links_to(link)              has an outgoing link of this type
  linked_from(link)           an item that is not obsolete has a link of this type to
                              it, also in another project the model lists (--project)
  selected(\"TYPE\")            in the selection of an item of TYPE, a type marked
                              `selection: true`: the items its lists and tables name
  text, data                  the item's text as read (references as their text, no
                              tags, ids or link addresses); as written
  doc                         its document (doc.title, its fields)
An item for which the query cannot be evaluated (e.g. it lacks a field) does not match.

PATH limits the list to items in those files or directories, relative to the current
directory; a glob such as 'reqs/**/*.md' is matched by tyr. Without PATH: the whole project.

Examples:
  tyr list .                                   items in this directory and below
  tyr list -q 'type == \"sw_req\" && asil in [\"C\", \"D\"]'
  tyr list -q 'status == \"draft\"' reqs/sw
  tyr list -q 'has(fields.priority) && priority >= 3'
  tyr list -q 'asil >= \"B\"'                      B or higher, in the model's order
  tyr list -q 'data.contains(\"brake\")'
  tyr list -q 'reaches(\"REQ-SYS-1\", \"refines\")'
  tyr list -s 'brake pedal'                    title, key, text or fields hold both words
  tyr list --select key,title --offset 200 --limit 200   the second page of 200
  tyr list -t sw_req --sort=-asil,key          highest asil first (enum values in the
                                               model's order), then by key
  tyr list -t sw_req -f status=draft requirements/software/brake.md";

const CREATE_HELP: &str = "\
Without FILE, --after or --before, the item is printed instead of written, for pasting.
A test above its function: write the function, then
tyr create unittest tests/cli.rs --line 120 -l verifies=SW-12 --title \"Show and trace agree\"
puts the item above line 120 (and its #[test]); the answer names the code below it.
Under a heading, with the next free key:
tyr create sw_req reqs/brakes.md --under \"Limits\" --title \"Pedal travel\" -f key=SW-PED-#
Several at once: tyr create stk_req reqs/stk.md --from items.json, where items.json is
[{\"title\": \"Start in the cold\", \"fields\": {\"priority\": \"must\"}}, {\"title\": …}]
Like another, right after it: tyr create --like SW-PED-1 --title \"Pedal travel in the cold\"
Templates use MiniJinja (Jinja2) syntax with id, type, title, fields, file and text.";

/// `tyr point --help` after the flags: the kinds of places, from the one list of them.
fn point_help() -> String {
    format!(
        concat!(
            "The kinds of places in --targets (each may have a \"note\", at most 300 characters):\n",
            "{}\n",
            "Examples:\n",
            "  tyr point SW-12 -m \"Reworded the latency\"\n",
            "  tyr point --file reqs/sw.md --line 40\n",
            "  tyr point -m - --targets '[{{\"kind\":\"change\",\"item\":\"SW-12\"}},\n",
            "    {{\"kind\":\"link\",\"item\":\"SW-12\",\"link_type\":\"refines\",\"target\":\"SYS-3\"}}]' < summary.md\n",
            "  tyr point --status 3f9a1c2e      what the user did with it\n",
            "\n",
            "Point once, at the end of a piece of work. The user may answer much later or never:\n",
            "do not wait or ask again; --status at most when coming back to the work."
        ),
        tyr_core::api::point::kinds_help()
    )
}

const IMPACT_HELP: &str = "\
An item changed when a changed line is inside it, it moved to another file, or it is new or
gone. Affected items are found by following links downstream (the direction `tyr trace`
shows), nearest first; items that link to a removed item are affected too. Where links are
reviewed, `(suspect)` still waits for a review and `(reviewed since)` had one after the change;
with --head all is as that version has it, and a later review does not count. An item affected
that changed itself is counted, not listed again. \"Refer to a change\" names what refers to a modified item in its text: no
link leads there, so nothing waits for a review. In a project that others use, their items
count when its model lists them under `externals`, and a line says how many items of each the
change reaches. `Outside of items, 2 files with items or events changed: …` counts those of the
project's folder that changed in what no item holds. Nothing is said of a file without items and
events, such as code: `git status` and `git diff` do. External projects' changes count: their
uncommitted changes, and for versions given those of a repository the project shares. Another repository is named in a note:
`tyr impact --project ID` compares there.

Examples:
  tyr impact                     uncommitted changes
  tyr impact --base main         everything this branch changed
  tyr impact --base v1.0 --head v1.1 reqs/
  tyr trace SW-1 --down          before a change: what one of SW-1 would reach

Version control is optional: set `vcs: git` in tyr-model.yaml to use this.";

const REPORT_HELP: &str = "\
A finding is the same in both versions when its code, item and message without places are:
lines may move, and what the message of a missing incoming link says of other projects may
change. A coverage gap is an item without a required link, by rule. An item whose
text changed in more words than --diff-limit is named with its counts and the `tyr diff`
command that shows it. CI passes the branch's merge base as --base (such as
`git merge-base origin/main HEAD`) and posts the Markdown itself: tyr calls no host.

Examples:
  tyr report --out baseline.md               the baseline as it is, in a file
  tyr report --since v1.0 --out v1.1.json    as JSON, with what changed since v1.0
  tyr report --base main --limit 25          what this branch changes, opens and closes
  tyr report --base main --summary           the counts only
  tyr report --events 'logs/*.log'           with the test results of a run

Without `vcs: git` in tyr-model.yaml only the baseline without --since is made.";

const KNOWN_GAPS_HELP: &str = "\
Examples:
  tyr known-gaps                          the known gaps, by reason
  tyr known-gaps --rule verifies --strict fail while any missing `verifies` link is known
  tyr known-gaps --add --rule verifies --reason 'The rule came with 1.2; tests follow.'
  tyr known-gaps --add --field owner --reason 'Asked for since 1.3.' reqs/old/ --check";

const REVIEW_HELP: &str = "\
Turn review on with `review: true` on a link type in tyr-model.yaml; `suspect: false` on a
field leaves it out of fingerprints (a status, say). Then `tyr review .` once, to record
the targets as they are.

Examples:
  tyr review                        List the links to review
  tyr review SW-BRK-1               Mark SW-BRK-1's links reviewed
  tyr review reqs/sw --to SYS-BRK-1 Only links to SYS-BRK-1 from items in reqs/sw/
  tyr review . --link verifies      Every 'verifies' link of the project
  tyr review --group 5b1e09c2a7d4f310
                                    The links of that group of the list
  tyr review SW-BRK-1 --to SYS-BRK-1 --undo
                                    Take that review back";

const SET_HELP: &str = "\
Examples:
  tyr set REQ-BRK-10 status=approved
  tyr set REQ-BRK-10 asil=B owner=ann
  tyr set REQ-BRK-10 owner=               remove the field (unless it is required)
  tyr set REQ-BRK-10 market=eu,uk         a multiple field: all its values
  tyr set REQ-BRK-10 market+=us           add a value; market-=eu removes one
  tyr set REQ-BRK-10 --title 'Brake on pedal press'
  tyr set REQ-BRK-10 --replace 'within 100 ms' --with 'within 80 ms'
  tyr set REQ-BRK-10 REQ-BRK-11 status=approved      several items
  tyr set -q 'status == \"review\"' status=approved --check    look first

`id`, `type` and `obsolete` are not fields; retire an item with `tyr obsolete`.";

const REF_HELP: &str = "\
Examples:
  tyr ref SW-BRK-2 SYS-BRK-2              SW-BRK-2's mention of SYS-BRK-2 becomes a reference
  tyr ref SW-BRK-2 SYS-BRK-2 --show key-title
  tyr ref SW-BRK-2 1cb97a70 --mention 'the latency test'
  tyr ref docs/overview.md SW-BRK-1 SW-BRK-2 --list
  tyr ref docs/overview.md tyr/regulations:REG-7
  tyr ref docs/overview.md -q 'status != \"approved\"' --sort key
  tyr ref docs/overview.md -q 'type == \"sys_req\"' --columns key,title,asil
  tyr ref docs/overview.md SW-BRK-9 --table   add a row to the last table
  tyr ref docs/overview.md -q 'asil == \"D\"' --columns key,title --after 'Safety levels'
  tyr ref SW-BRK-2 SYS-BRK-2 --remove     the reference to SYS-BRK-2 becomes plain text
  tyr ref docs/overview.md --remove --line 27   remove the list or table on line 27

`tyr show ITEM` lists the references an item writes and those that name it.";

const LOG_HELP: &str = "\
With -p each commit is a rule across the screen, and what it changed stands below it
behind a gutter (│), so every line shows which commit and item it belongs to. Commits that
changed no item are not listed; the end says how many of them were looked at.

Examples:
  tyr log REQ-BRK-10                    the commits that changed it
  tyr log REQ-BRK-10 -p                 and what each of them changed in it
  tyr log REQ-BRK-10 --field status     only the commits that changed its status
  tyr log reqs/ -p -n 5 --style words   the last 5 commits that changed items in reqs/
  tyr --color always log -p | less -R   read a long log in a pager

Version control is optional: set `vcs: git` in tyr-model.yaml to use this.";

const DIFF_HELP: &str = "\
An item is compared part by part: its fields by name, its links (added and removed), and
its text line by line with the changed words marked. tyr compares the items itself, so the
result does not depend on the version control system. Without an item or a query it also says
which files with items or events changed outside of items; not code without any, which
`git status` and `git diff` show.

Examples:
  tyr diff REQ-BRK-10                   its uncommitted changes
  tyr diff REQ-BRK-10 -c 1a2b3c4        what that commit changed in it
  tyr diff --base v1.0                  every item changed since v1.0
  tyr diff reqs/ --base v1.0 --head v1.1 --only text --style words
  tyr diff REQ-BRK-10 --base main --field status
  tyr diff REQ-BRK-10 --tui             side by side in the terminal UI; < and > step
                                        through its versions

Version control is optional: set `vcs: git` in tyr-model.yaml to use this.";

const COMPLETIONS_HELP: &str = "\
Enable completion by adding one line to your shell's startup file:
  bash        ~/.bashrc                        source <(tyr completions bash)
  zsh         ~/.zshrc                         source <(tyr completions zsh)
  fish        ~/.config/fish/config.fish      tyr completions fish | source
  powershell  $PROFILE                         tyr completions powershell | Out-String | Invoke-Expression
  elvish      ~/.config/elvish/rc.elv          eval (tyr completions elvish | slurp)

Completion is dynamic: item types, link types, field names and values, and item ids and
keys come from the project you are in.";

#[derive(Args, Debug)]
pub struct ListCli {
    /// Only items matching this CEL expression; see below.
    #[arg(short = 'q', long, value_name = "QUERY")]
    pub query: Option<String>,
    /// Only items in these files or directories (relative to the current directory; globs
    /// allowed).
    #[arg(value_name = "PATH", value_hint = ValueHint::AnyPath)]
    pub paths: Vec<String>,
    /// Only items of this type (repeatable). `tyr-doc` lists the documents instead.
    #[arg(short = 't', long = "type", value_name = "TYPE", add = ArgValueCompleter::new(complete::item_types))]
    pub types: Vec<String>,
    /// Only items with this field (NAME) or value (NAME=VALUE; a multiple field holding
    /// every value of NAME=A,B), or without it (NAME=); repeatable, all must match.
    #[arg(short = 'f', long, value_name = "NAME[=VALUE]", add = ArgValueCompleter::new(complete::fields_any))]
    pub field: Vec<String>,
    /// Only items directly linked to or from this item.
    #[arg(long, value_name = "ITEM", add = ArgValueCompleter::new(complete::items))]
    pub linked_to: Option<String>,
    /// With --format json: include each item's fields, text and outgoing links.
    #[arg(long)]
    pub full: bool,
    /// Include obsolete items (also included when the query uses `obsolete`).
    #[arg(long)]
    pub obsolete: bool,
    /// Only these properties of each item (comma-separated): key, id, short_id, type,
    /// title, file, line, end_line, text, obsolete, hash, links (outgoing, as `type KEY`),
    /// link_ids (outgoing, as `type ID`), linked_from (incoming, as `KEY type`), laid (the
    /// values its document's layout places), tyr-found-in (with --search: the fields that
    /// alone hold a word), or field names.
    #[arg(
        long,
        value_delimiter = ',',
        value_name = "NAME,…",
        conflicts_with = "full"
    )]
    pub select: Vec<String>,
    /// Only how many items match.
    #[arg(long, conflicts_with_all = ["select", "full"])]
    pub count: bool,
    /// Count the items per combination of these fields' values (comma-separated; `type`
    /// too).
    #[arg(long, value_delimiter = ',', value_name = "FIELD,…", conflicts_with_all = ["select", "full"])]
    pub group_by: Vec<String>,
    /// At most N items.
    #[arg(long, value_name = "N")]
    pub limit: Option<usize>,
    /// Skip the first N matching items (with --limit, a page).
    #[arg(long, value_name = "N")]
    pub offset: Option<usize>,
    /// Only items whose title, key, text or text fields hold every one of these words, in any
    /// case: those with every word in the title or key first, then in the text, then in
    /// fields, each of these naming the fields (`in acceptance`). Not searched: values of a
    /// fixed set (enum), numbers, derived fields.
    #[arg(short = 's', long, value_name = "WORDS")]
    pub search: Option<String>,
    /// Order by these properties (key, id, short_id, type, title, file, line, obsolete) or
    /// fields (comma-separated), -NAME descending, before --offset and --limit page them;
    /// items without the value last, ties in the list's order. Write `--sort=-NAME` when
    /// the first is descending.
    #[arg(
        long,
        value_delimiter = ',',
        value_name = "[-]NAME,…",
        allow_hyphen_values = true,
        conflicts_with_all = ["count", "group_by"]
    )]
    pub sort: Vec<String>,
    /// The global --project: list that project's items, seen from here.
    #[arg(skip)]
    pub project: Option<String>,
    /// Open the terminal UI with the tree filtered as listed: the query, --type, --field
    /// and --linked-to become one query (shown in the header, F clears it), the paths limit
    /// the tree, --obsolete shows obsolete items (not with --select, --count, --group-by,
    /// --full or --limit).
    #[arg(long, conflicts_with_all = ["select", "count", "group_by", "full", "limit", "offset", "search", "sort"])]
    pub tui: bool,
    /// With --tui: browse without changing any file.
    #[arg(long, requires = "tui")]
    pub readonly: bool,
    /// With --tui: start without the mouse.
    #[arg(long, requires = "tui")]
    pub no_mouse: bool,
}

/// How `tyr diff` lays out an item's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DiffStyle {
    /// Removed and added lines under each other, marked - and +.
    Unified,
    /// The old text left, the new text right.
    SideBySide,
    /// One running text with removed and added words marked; a paragraph that was only
    /// wrapped differently shows no change.
    Words,
}

/// What is compared and how it is shown: the same for `tyr diff` and `tyr log -p`.
#[derive(Args, Debug, Default)]
pub struct DiffOpts {
    /// Compare only these parts: fields, links, text (several separated by commas).
    #[arg(long, value_name = "PART", value_delimiter = ',', value_parser = ["fields", "links", "text"])]
    pub only: Vec<String>,
    /// Compare only this field (repeatable; `type` and `obsolete` count as fields).
    /// Without --only, nothing but the named fields is compared.
    #[arg(long = "field", value_name = "NAME")]
    pub fields: Vec<String>,
    /// How the text is laid out [default: unified; with --tui: side-by-side when wide].
    #[arg(long, value_enum, value_name = "STYLE")]
    pub style: Option<DiffStyle>,
    /// Unchanged lines shown around each change of the text [default: 3].
    #[arg(short = 'U', long, value_name = "N")]
    pub context: Option<usize>,
    /// Ignore changes in whitespace only, such as a paragraph wrapped differently.
    #[arg(short = 'w', long)]
    pub ignore_whitespace: bool,
}

impl DiffOpts {
    /// Whether any of the options was given.
    pub fn any(&self) -> bool {
        !self.only.is_empty()
            || !self.fields.is_empty()
            || self.style.is_some()
            || self.context.is_some()
            || self.ignore_whitespace
    }
}

#[derive(Args, Debug)]
pub struct DiffCli {
    /// An item (id, unique id prefix, or unique field value), or files and directories
    /// (relative to the current directory; globs allowed). An argument that is not an
    /// existing path is taken as an item.
    #[arg(value_name = "ITEM|PATH", value_hint = ValueHint::AnyPath, add = ArgValueCompleter::new(complete::items))]
    pub targets: Vec<String>,
    /// The old version [default: the last commit]; for another project's item, a
    /// revision of that project's history.
    #[arg(long, value_name = "REV")]
    pub base: Option<String>,
    /// The new version [default: the working tree]; for another project's item, a
    /// revision of that project's history.
    #[arg(long, value_name = "REV")]
    pub head: Option<String>,
    /// What this commit changed: the version before it against it; of a merge also what it did
    /// not keep of the branches it joined, and what it has decided or reviewed with a content
    /// that no branch had so. For another project's item, a commit of that
    /// project's history.
    #[arg(short = 'c', long, value_name = "REV", conflicts_with_all = ["base", "head"])]
    pub commit: Option<String>,
    /// Only items this CEL query finds (see `tyr list --help`) in the old version, the new
    /// one or both, as `tyr list -q` finds them in a checkout of each: also those that came
    /// in or went out without a change of their own, with what did it. What is left out is
    /// counted at the end; what could not be asked is said first. Not with an ITEM.
    #[arg(short = 'q', long, value_name = "QUERY")]
    pub query: Option<String>,
    /// Write a draft of release notes as Markdown, to be edited: what is new, changed, now
    /// applies and no longer applies, of all items or those of --query. Texts are compared, and
    /// with --field also fields; what else changed is counted in a comment at the end. It is no
    /// evidence (`tyr report` is). Not with an ITEM.
    #[arg(long, conflicts_with_all = ["summary", "tui", "exit_code", "style", "context"])]
    pub markdown: bool,
    #[command(flatten)]
    pub opts: DiffOpts,
    /// Exit with 1 when something differs, as `git diff --exit-code` does; a query changes
    /// nothing of that, and one that could not be asked of everything exits with 1.
    #[arg(long)]
    pub exit_code: bool,
    /// One row per item: what changed, the names of the changed fields, the links, and
    /// whether the text changed, without values and text.
    #[arg(long, conflicts_with = "tui")]
    pub summary: bool,
    /// Open the diff in the terminal UI's Log perspective: the log of the item, or of
    /// all items in the paths, with the versions compared selected in it, and the diff
    /// beside it, side by side (inline with --style unified, inline by words with --style
    /// words).
    #[arg(long, conflicts_with = "exit_code")]
    pub tui: bool,
}

#[derive(Args, Debug)]
pub struct TraceCli {
    /// Item id, unique id prefix, or unique field value.
    #[arg(add = ArgValueCompleter::new(complete::items))]
    pub item: String,
    /// Only upstream.
    #[arg(long, conflicts_with = "down")]
    pub up: bool,
    /// Only downstream.
    #[arg(long)]
    pub down: bool,
    /// Maximum depth.
    #[arg(long, value_name = "N")]
    pub depth: Option<usize>,
    /// Only follow this link type (repeatable).
    #[arg(long, value_name = "LINKTYPE", add = ArgValueCompleter::new(complete::link_types))]
    pub link: Vec<String>,
    /// Also show obsolete items.
    #[arg(long)]
    pub obsolete: bool,
    /// Open the terminal UI on the item, its upstream (--up) or downstream (--down) list
    /// selected, the tree by trace (not with --depth or --link).
    #[arg(long, conflicts_with_all = ["depth", "link"])]
    pub tui: bool,
    /// With --tui: browse without changing any file.
    #[arg(long, requires = "tui")]
    pub readonly: bool,
    /// With --tui: start without the mouse.
    #[arg(long, requires = "tui")]
    pub no_mouse: bool,
}

#[derive(Args, Debug)]
pub struct CreateCli {
    /// Item type; may be left out with --like, and with --from where each item names its own.
    #[arg(value_name = "TYPE", add = ArgValueCompleter::new(complete::item_types),
          required_unless_present_any = ["like", "from"])]
    pub item_type: Option<String>,
    /// File to append the item to (created if missing).
    #[arg(value_hint = ValueHint::FilePath)]
    pub file: Option<PathBuf>,
    /// Make it like this item: with its type, short fields and links upstream, each link to be
    /// reviewed. Not taken, and named with the reason: unique fields, long texts, links
    /// downstream or to obsolete items, a status (outside a review, or saying it is decided)
    /// and what excuses ITEM from a link. What you give wins; NAME= leaves a value out, and
    /// `-l LINKTYPE=` the links of that type. Without a place it goes right after ITEM in a
    /// Markdown document. No test comes along: the answer names what links to ITEM.
    #[arg(long, value_name = "ITEM", conflicts_with = "from", add = ArgValueCompleter::new(complete::items))]
    pub like: Option<String>,
    /// Title: the first line of the item's text.
    #[arg(long)]
    pub title: Option<String>,
    /// Field value (repeatable); a multiple field takes NAME=A,B. A value ending in `#`
    /// takes the next free number: `key=SW-ARCH-#` gives SW-ARCH-8 when SW-ARCH-7 is the
    /// highest in use. A `text` or `markdown` field also takes NAME=@FILE, or NAME=@- for
    /// standard input.
    #[arg(short = 'f', long, value_name = "NAME=VALUE", add = ArgValueCompleter::new(complete::fields_for_create))]
    pub field: Vec<String>,
    /// The item's text below the title, instead of the template's placeholder. Starting
    /// with a Markdown heading (`#### Title`), the heading is the title, as in `set`, and
    /// keeps its level (the template's `level`). `-` reads it from standard input.
    #[arg(long, value_name = "TEXT")]
    pub text: Option<String>,
    /// Insert after this item, in its file, its title at that item's level; in a source file,
    /// in its comment, about the same code.
    #[arg(long, value_name = "ITEM", add = ArgValueCompleter::new(complete::items))]
    pub after: Option<String>,
    /// Insert before this item, in its file, its title at that item's level; in a source file,
    /// in its comment, above its tag.
    #[arg(long, value_name = "ITEM", conflicts_with = "after", add = ArgValueCompleter::new(complete::items))]
    pub before: Option<String>,
    /// Put it under this heading of the Markdown document FILE: last in its own text, before
    /// its first subheading. HEADING is its text, or its whole line with the `#`s; the title
    /// is one level below it.
    #[arg(long, value_name = "HEADING", conflicts_with_all = ["after", "before", "heading", "doc_title", "intro"])]
    pub under: Option<String>,
    /// With --under: right below the heading, above its text and items.
    #[arg(long, requires = "under")]
    pub first: bool,
    /// With FILE, a source file: insert above the code at line N, and above the attributes
    /// or decorators over it (`#[test]`, `@pytest.mark…`); in C and C++ above the first line
    /// of the declaration that line N belongs to. An item's comment or a doc
    /// comment that ends right above takes it at its end (after the code's description, a
    /// blank comment line between). Not on a blank line, in a comment or in a string. With
    /// --prose or --under: the first such text or heading on or after line N, when there is
    /// more than one.
    #[arg(long, value_name = "N", conflicts_with_all = ["after", "before"])]
    pub line: Option<usize>,
    /// Make the item of this text of the Markdown document FILE, in its place and byte for
    /// byte, without the template: whole paragraphs, headings, lists, list entries and tables outside
    /// every item, as `tyr doc FILE` shows them. A leading heading is the title, else the
    /// first line; --title adds a heading one level below the section's. `-` reads it from
    /// standard input. `tyr delete ITEM --keep-text` turns it back into text.
    ///
    /// With --like ITEM: a piece of ITEM's text, which is taken out of it and becomes the text of
    /// the new item; --title is needed unless the piece starts with a heading. Refused is a piece
    /// that occurs more than once, or cuts a word, list entry, table, code, formula, link
    /// or reference in two. Both items are written, or neither. --text gives the new item other
    /// words than the piece; what is in neither text then is named. ITEM's own links lose their
    /// review: they were judged with the whole text.
    #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
    pub prose: Option<String>,
    /// With --prose, or --from with items that have `prose`: write nothing, say what would be
    /// made: the keys, the text between the items that is in none, and what check would report.
    #[arg(long, conflicts_with_all = ["edit", "like"])]
    pub check: bool,
    /// Refuse to write if what the item is about changed since it was read. With --prose: the
    /// `hash` of its prose part as `tyr doc FILE --outline --format json` gave it. With --like:
    /// the hash of ITEM (`tyr show --format json`). With --line
    /// in a source file: the code on that line, as it was read.
    #[arg(long, value_name = "HASH|CODE", allow_hyphen_values = true)]
    pub expected: Option<String>,
    /// Link from the new item: LINKTYPE=ITEM, or ITEM when only one link type fits (repeatable).
    #[arg(short = 'l', long, value_name = "[LINKTYPE=]ITEM", add = ArgValueCompleter::new(complete::create_links))]
    pub link: Vec<String>,
    /// A new section heading written before the item (`## ` is added unless it starts with
    /// `#`); --under for one that is there.
    #[arg(long, value_name = "TEXT")]
    pub heading: Option<String>,
    /// For a new FILE: the document's title, written first as `# TITLE`.
    #[arg(long, value_name = "TITLE")]
    pub doc_title: Option<String>,
    /// For a new FILE: the introduction between the title and the first item.
    #[arg(long, value_name = "TEXT")]
    pub intro: Option<String>,
    /// Open the new item in your editor (see `tyr config`) once it is written.
    #[arg(long)]
    pub edit: bool,
    /// Create several items: a JSON list of items, each with the arguments of the `create`
    /// operation (title, text, fields, link, type, file, after, before, under, first, line,
    /// prose), from a file or `-` for standard input. TYPE and FILE (or --after, --before,
    /// --under, --line) apply to every item that lacks them; items go in order, and later
    /// ones may link to earlier ones (after --line or --under, each after the one before it).
    /// All are created or, on an error, none. Items with `prose` are made of one file's text in
    /// one write, keys counting up down the document.
    #[arg(long, value_name = "FILE", value_hint = ValueHint::FilePath,
          conflicts_with_all = ["title", "field", "text", "link", "edit", "heading", "prose"])]
    pub from: Option<String>,
}
