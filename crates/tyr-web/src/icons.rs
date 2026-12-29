//! Icons from Lucide (https://lucide.dev, ISC licence: static/LICENSE-lucide.txt), the
//! shapes of the release 1.88.0 copied as they are. Only the icons the app uses are here;
//! each is drawn at the size of the text around it, in its colour.
//!
//! An icon is decoration: the control that holds it carries the name (its text, or an
//! `aria-label` and a `title` when the icon stands alone).

use crate::prelude::*;

/// An icon of the app, named by what it means here (the Lucide name is in `body`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    ChevronRight,
    ChevronDown,
    ChevronUp,
    ChevronLeft,
    PanelLeft,
    PanelRight,
    X,
    Search,
    Sun,
    Moon,
    SunMoon,
    Help,
    Flag,
    Live,
    Offline,
    Ok,
    Error,
    Warning,
    Up,
    Down,
    Plus,
    Pencil,
    Copy,
    File,
    Folder,
    External,
    Bold,
    Italic,
    Code,
    Paragraph,
    Heading,
    Heading1,
    Heading3,
    Heading4,
    List,
    ListOrdered,
    Quote,
    CodeBlock,
    Reference,
    Trace,
    Files,
    Filter,
    Browse,
    Document,
    Check,
    Review,
    Impact,
    Log,
    Model,
    Archive,
    /// An item made two: Lucide's `split`.
    Split,
    Trash,
    Eye,
    Reload,
    Changed,
    Activity,
    Command,
    Tick,
    Table,
    Bot,
    User,
    Disk,
    Undo,
    /// `move-vertical`.
    Move,
    UnfoldAll,
    FoldAll,
    ListX,
    GoTo,
    Build,
    Columns,
    Run,
    SideBySide,
    Sigma,
    Grip,
    Ellipsis,
    Pin,
    Unpin,
    Crosshair,
    LocateFixed,
    SquarePlus,
    ChooseText,
    ArrowUp,
    ArrowDown,
    Info,
    Tip,
    Important,
    Caution,
}

impl Icon {
    #[cfg(test)]
    pub const ALL: &[Icon] = &[
        Icon::ChevronRight,
        Icon::ChevronDown,
        Icon::ChevronUp,
        Icon::ChevronLeft,
        Icon::PanelLeft,
        Icon::PanelRight,
        Icon::X,
        Icon::Search,
        Icon::Sun,
        Icon::Moon,
        Icon::SunMoon,
        Icon::Help,
        Icon::Flag,
        Icon::Live,
        Icon::Offline,
        Icon::Ok,
        Icon::Error,
        Icon::Warning,
        Icon::Up,
        Icon::Down,
        Icon::Plus,
        Icon::Pencil,
        Icon::Copy,
        Icon::File,
        Icon::Folder,
        Icon::External,
        Icon::Bold,
        Icon::Italic,
        Icon::Code,
        Icon::Paragraph,
        Icon::Heading,
        Icon::Heading1,
        Icon::Heading3,
        Icon::Heading4,
        Icon::List,
        Icon::ListOrdered,
        Icon::Quote,
        Icon::CodeBlock,
        Icon::Reference,
        Icon::Trace,
        Icon::Files,
        Icon::Filter,
        Icon::Browse,
        Icon::Document,
        Icon::Check,
        Icon::Review,
        Icon::Impact,
        Icon::Log,
        Icon::Model,
        Icon::Archive,
        Icon::Split,
        Icon::Trash,
        Icon::Eye,
        Icon::Reload,
        Icon::Changed,
        Icon::Activity,
        Icon::Command,
        Icon::Tick,
        Icon::Table,
        Icon::Bot,
        Icon::User,
        Icon::Disk,
        Icon::Undo,
        Icon::Move,
        Icon::UnfoldAll,
        Icon::FoldAll,
        Icon::ListX,
        Icon::GoTo,
        Icon::Build,
        Icon::Columns,
        Icon::Run,
        Icon::SideBySide,
        Icon::Sigma,
        Icon::Grip,
        Icon::Ellipsis,
        Icon::Pin,
        Icon::Unpin,
        Icon::Crosshair,
        Icon::LocateFixed,
        Icon::SquarePlus,
        Icon::ChooseText,
        Icon::ArrowUp,
        Icon::ArrowDown,
        Icon::Info,
        Icon::Tip,
        Icon::Important,
        Icon::Caution,
    ];

    /// The SVG elements inside the 24×24 view box.
    pub fn body(self) -> &'static str {
        match self {
            // chevron-right
            Icon::ChevronRight => r#"<path d="m9 18 6-6-6-6"/>"#,
            // chevron-down
            Icon::ChevronDown => r#"<path d="m6 9 6 6 6-6"/>"#,
            Icon::ChevronUp => r#"<path d="m18 15-6-6-6 6"/>"#,
            Icon::ChevronLeft => r#"<path d="m15 18-6-6 6-6"/>"#,
            // panel-left, panel-right: a pane to open
            Icon::PanelLeft => {
                r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>"#
            }
            Icon::PanelRight => {
                r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M15 3v18"/>"#
            }
            // x
            Icon::X => r#"<path d="M18 6 6 18"/> <path d="m6 6 12 12"/>"#,
            // search
            Icon::Search => r#"<path d="m21 21-4.34-4.34"/> <circle cx="11" cy="11" r="8"/>"#,
            // sun
            Icon::Sun => {
                r#"<circle cx="12" cy="12" r="4"/> <path d="M12 2v2"/> <path d="M12 20v2"/> <path d="m4.93 4.93 1.41 1.41"/> <path d="m17.66 17.66 1.41 1.41"/> <path d="M2 12h2"/> <path d="M20 12h2"/> <path d="m6.34 17.66-1.41 1.41"/> <path d="m19.07 4.93-1.41 1.41"/>"#
            }
            // moon
            Icon::Moon => {
                r#"<path d="M20.985 12.486a9 9 0 1 1-9.473-9.472c.405-.022.617.46.402.803a6 6 0 0 0 8.268 8.268c.344-.215.825-.004.803.401"/>"#
            }
            // sun-moon
            Icon::SunMoon => {
                r#"<path d="M12 2v2"/> <path d="M14.837 16.385a6 6 0 1 1-7.223-7.222c.624-.147.97.66.715 1.248a4 4 0 0 0 5.26 5.259c.589-.255 1.396.09 1.248.715"/> <path d="M16 12a4 4 0 0 0-4-4"/> <path d="m19 5-1.256 1.256"/> <path d="M20 12h2"/>"#
            }
            // circle-question-mark
            Icon::Help => {
                r#"<circle cx="12" cy="12" r="10"/> <path d="M9 9.5a3 2.5 0 0 1 6 0c0 2-2 2-3 3.5"/> <path d="M12 17h.01"/>"#
            }
            // flag
            Icon::Flag => {
                r#"<path d="M4 22V4a1 1 0 0 1 .4-.8A6 6 0 0 1 8 2c3 0 5 2 7.333 2q2 0 3.067-.8A1 1 0 0 1 20 4v10a1 1 0 0 1-.4.8A6 6 0 0 1 16 16c-3 0-5-2-8-2a6 6 0 0 0-4 1.528"/>"#
            }
            // radio
            Icon::Live => {
                r#"<path d="M16.247 7.761a6 6 0 0 1 0 8.478"/> <path d="M19.075 4.933a10 10 0 0 1 0 14.134"/> <path d="M4.925 19.067a10 10 0 0 1 0-14.134"/> <path d="M7.753 16.239a6 6 0 0 1 0-8.478"/> <circle cx="12" cy="12" r="2"/>"#
            }
            // wifi-off
            Icon::Offline => {
                r#"<path d="M12 20h.01"/> <path d="M8.5 16.429a5 5 0 0 1 7 0"/> <path d="M5 12.859a10 10 0 0 1 5.17-2.69"/> <path d="M19 12.859a10 10 0 0 0-2.007-1.523"/> <path d="M2 8.82a15 15 0 0 1 4.177-2.643"/> <path d="M22 8.82a15 15 0 0 0-11.288-3.764"/> <path d="m2 2 20 20"/>"#
            }
            // circle-check
            Icon::Ok => r#"<circle cx="12" cy="12" r="10"/> <path d="m16 9-5.5 5.5L8 12"/>"#,
            // circle-x
            Icon::Error => {
                r#"<circle cx="12" cy="12" r="10"/> <path d="m15 9-6 6"/> <path d="m9 9 6 6"/>"#
            }
            // triangle-exclamation-point
            Icon::Warning => {
                r#"<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/> <path d="M12 9v4"/> <path d="M12 17h.01"/>"#
            }
            // info, lightbulb, message-square-exclamation-point, octagon-exclamation-point
            // (`-warning` and `-alert` before 1.88): alerts, with Warning
            Icon::Info => {
                r#"<circle cx="12" cy="12" r="10"/> <path d="M12 16v-4"/> <path d="M12 8h.01"/>"#
            }
            Icon::Tip => {
                r#"<path d="M15 14c.2-1 .7-1.7 1.5-2.5 1-.9 1.5-2.2 1.5-3.5A6 6 0 0 0 6 8c0 1 .2 2.2 1.5 3.5.7.7 1.3 1.5 1.5 2.5"/> <path d="M9 18h6"/> <path d="M10 22h4"/>"#
            }
            Icon::Important => {
                r#"<path d="M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z"/> <path d="M12 15h.01"/> <path d="M12 7v4"/>"#
            }
            Icon::Caution => {
                r#"<path d="M12 16h.01"/> <path d="M12 8v4"/> <path d="M15.312 2a2 2 0 0 1 1.414.586l4.688 4.688A2 2 0 0 1 22 8.688v6.624a2 2 0 0 1-.586 1.414l-4.688 4.688a2 2 0 0 1-1.414.586H8.688a2 2 0 0 1-1.414-.586l-4.688-4.688A2 2 0 0 1 2 15.312V8.688a2 2 0 0 1 .586-1.414l4.688-4.688A2 2 0 0 1 8.688 2z"/>"#
            }
            // arrow-up-left
            // arrow-up
            Icon::ArrowUp => r#"<path d="m5 12 7-7 7 7"/> <path d="M12 19V5"/>"#,
            // arrow-down
            Icon::ArrowDown => r#"<path d="M12 5v14"/> <path d="m19 12-7 7-7-7"/>"#,
            Icon::Up => r#"<path d="M7 17V7h10"/> <path d="M17 17 7 7"/>"#,
            // arrow-down-right
            Icon::Down => r#"<path d="m7 7 10 10"/> <path d="M17 7v10H7"/>"#,
            // plus
            Icon::Plus => r#"<path d="M5 12h14"/> <path d="M12 5v14"/>"#,
            // pencil
            Icon::Pencil => {
                r#"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/> <path d="m15 5 4 4"/>"#
            }
            // copy
            Icon::Copy => {
                r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/> <path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#
            }
            // file-text
            Icon::File => {
                r#"<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"/> <path d="M14 2v5a1 1 0 0 0 1 1h5"/> <path d="M10 9H8"/> <path d="M16 13H8"/> <path d="M16 17H8"/>"#
            }
            // folder
            Icon::Folder => {
                r#"<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>"#
            }
            // external-link
            Icon::External => {
                r#"<path d="M15 3h6v6"/> <path d="M10 14 21 3"/> <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>"#
            }
            // letter-b
            Icon::Bold => {
                r#"<path d="M6 12h9a4 4 0 0 1 0 8H7a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h7a4 4 0 0 1 0 8"/>"#
            }
            // italic
            Icon::Italic => {
                r#"<line x1="19" x2="10" y1="4" y2="4"/> <line x1="14" x2="5" y1="20" y2="20"/> <line x1="15" x2="9" y1="4" y2="20"/>"#
            }
            // code
            Icon::Code => r#"<path d="m16 18 6-6-6-6"/> <path d="m8 6-6 6 6 6"/>"#,
            // square-code
            Icon::CodeBlock => {
                r#"<path d="m10 9-3 3 3 3"/> <path d="m14 15 3-3-3-3"/> <rect x="3" y="3" width="18" height="18" rx="2"/>"#
            }
            // pilcrow
            Icon::Paragraph => {
                r#"<path d="M13 4v16"/> <path d="M17 4v16"/> <path d="M19 4H9.5a4.5 4.5 0 0 0 0 9H13"/>"#
            }
            // heading-2
            Icon::Heading => {
                r#"<path d="M4 12h8"/> <path d="M4 18V6"/> <path d="M12 18V6"/> <path d="M21 18h-4c0-4 4-3 4-6 0-1.5-2-2.5-4-1"/>"#
            }
            // heading-1
            Icon::Heading1 => {
                r#"<path d="M4 12h8"/> <path d="M4 18V6"/> <path d="M12 18V6"/> <path d="m17 12 3-2v8"/>"#
            }
            // heading-3
            Icon::Heading3 => {
                r#"<path d="M4 12h8"/> <path d="M4 18V6"/> <path d="M12 18V6"/> <path d="M17.5 10.5c1.7-1 3.5 0 3.5 1.5a2 2 0 0 1-2 2"/> <path d="M17 17.5c2 1.5 4 .3 4-1.5a2 2 0 0 0-2-2"/>"#
            }
            // heading-4
            Icon::Heading4 => {
                r#"<path d="M12 18V6"/> <path d="M17 10v3a1 1 0 0 0 1 1h3"/> <path d="M21 10v8"/> <path d="M4 12h8"/> <path d="M4 18V6"/>"#
            }
            // list
            Icon::List => {
                r#"<path d="M3 5h.01"/> <path d="M3 12h.01"/> <path d="M3 19h.01"/> <path d="M8 5h13"/> <path d="M8 12h13"/> <path d="M8 19h13"/>"#
            }
            // list-ordered
            Icon::ListOrdered => {
                r#"<path d="M11 5h10"/> <path d="M11 12h10"/> <path d="M11 19h10"/> <path d="M4 4h1v5"/> <path d="M4 9h2"/> <path d="M6.5 20H3.4c0-1 2.6-1.925 2.6-3.5a1.5 1.5 0 0 0-2.6-1.02"/>"#
            }
            // text-quote
            Icon::Quote => {
                r#"<path d="M17 5H3"/> <path d="M21 12H8"/> <path d="M21 19H8"/> <path d="M3 12v7"/>"#
            }
            // at-sign
            Icon::Reference => {
                r#"<circle cx="12" cy="12" r="4"/> <path d="M16 8v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8"/>"#
            }
            // list-tree
            Icon::Trace => {
                r#"<path d="M8 5h13"/> <path d="M13 12h8"/> <path d="M13 19h8"/> <path d="M3 10a2 2 0 0 0 2 2h3"/> <path d="M3 5v12a2 2 0 0 0 2 2h3"/>"#
            }
            // files
            Icon::Files => {
                r#"<path d="M15 2h-4a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V8"/> <path d="M16.706 2.706A2.4 2.4 0 0 0 15 2v5a1 1 0 0 0 1 1h5a2.4 2.4 0 0 0-.706-1.706z"/> <path d="M5 7a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 1.732-1"/>"#
            }
            // list-filter
            Icon::Filter => r#"<path d="M2 5h20"/> <path d="M6 12h12"/> <path d="M9 19h6"/>"#,
            // list-x
            Icon::ListX => {
                r#"<path d="M16 5H3"/> <path d="M11 12H3"/> <path d="M16 19H3"/> <path d="m15.5 9.5 5 5"/> <path d="m20.5 9.5-5 5"/>"#
            }
            // corner-down-right
            Icon::GoTo => r#"<path d="m15 10 5 5-5 5"/> <path d="M4 4v7a4 4 0 0 0 4 4h12"/>"#,
            // sliders-horizontal
            Icon::Build => {
                r#"<path d="M10 5H3"/> <path d="M12 19H3"/> <path d="M14 3v4"/> <path d="M16 17v4"/> <path d="M21 12h-9"/> <path d="M21 19h-5"/> <path d="M21 5h-7"/> <path d="M8 10v4"/> <path d="M8 12H3"/>"#
            }
            // columns-3
            // columns-2
            // sigma
            Icon::Sigma => {
                r#"<path d="M18 7V5a1 1 0 0 0-1-1H6.5a.5.5 0 0 0-.4.8l4.5 6a2 2 0 0 1 0 2.4l-4.5 6a.5.5 0 0 0 .4.8H17a1 1 0 0 0 1-1v-2"/>"#
            }
            // grip-vertical
            Icon::Grip => {
                r#"<circle cx="9" cy="12" r="1"/> <circle cx="9" cy="5" r="1"/> <circle cx="9" cy="19" r="1"/> <circle cx="15" cy="12" r="1"/> <circle cx="15" cy="5" r="1"/> <circle cx="15" cy="19" r="1"/>"#
            }
            // ellipsis
            Icon::Ellipsis => {
                r#"<circle cx="12" cy="12" r="1"/> <circle cx="19" cy="12" r="1"/> <circle cx="5" cy="12" r="1"/>"#
            }
            // pin
            Icon::Pin => {
                r#"<path d="M12 17v5"/> <path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>"#
            }
            // pin-off
            Icon::Unpin => {
                r#"<path d="M12 17v5"/> <path d="M15 9.34V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H7.89"/> <path d="m2 2 20 20"/> <path d="M9 9v1.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h11"/>"#
            }
            // crosshair: trace from here (the navigator's Current)
            Icon::Crosshair => {
                r#"<circle cx="12" cy="12" r="10"/> <line x1="22" x2="18" y1="12" y2="12"/> <line x1="6" x2="2" y1="12" y2="12"/> <line x1="12" x2="12" y1="6" y2="2"/> <line x1="12" x2="12" y1="22" y2="18"/>"#
            }
            // locate-fixed: show the selected item (Document's bar, `L`)
            // square-plus
            Icon::SquarePlus => {
                r#"<rect width="18" height="18" x="3" y="3" rx="2"/> <path d="M8 12h8"/> <path d="M12 8v8"/>"#
            }
            // square-dashed-text: choose a block of text (Document, to make items of it)
            Icon::ChooseText => {
                r#"<path d="M14 21h1"/> <path d="M14 3h1"/> <path d="M19 3a2 2 0 0 1 2 2"/> <path d="M21 14v1"/> <path d="M21 19a2 2 0 0 1-2 2"/> <path d="M21 9v1"/> <path d="M3 14v1"/> <path d="M3 9v1"/> <path d="M5 21a2 2 0 0 1-2-2"/> <path d="M5 3a2 2 0 0 0-2 2"/> <path d="M7 12h10"/> <path d="M7 16h6"/> <path d="M7 8h8"/> <path d="M9 21h1"/> <path d="M9 3h1"/>"#
            }
            Icon::LocateFixed => {
                r#"<line x1="2" x2="5" y1="12" y2="12"/> <line x1="19" x2="22" y1="12" y2="12"/> <line x1="12" x2="12" y1="2" y2="5"/> <line x1="12" x2="12" y1="19" y2="22"/> <circle cx="12" cy="12" r="7"/> <circle cx="12" cy="12" r="3"/>"#
            }
            Icon::SideBySide => {
                r#"<rect width="18" height="18" x="3" y="3" rx="2"/> <path d="M12 3v18"/>"#
            }
            Icon::Columns => {
                r#"<rect width="18" height="18" x="3" y="3" rx="2"/> <path d="M9 3v18"/> <path d="M15 3v18"/>"#
            }
            // play
            Icon::Run => {
                r#"<path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z"/>"#
            }
            // compass
            Icon::Browse => {
                r#"<circle cx="12" cy="12" r="10"/> <path d="m16.24 7.76-1.804 5.411a2 2 0 0 1-1.265 1.265L7.76 16.24l1.804-5.411a2 2 0 0 1 1.265-1.265z"/>"#
            }
            // book-open-text
            Icon::Document => {
                r#"<path d="M12 5v16"/> <path d="M16 13h2"/> <path d="M16 9h2"/> <path d="M20.001 19A2 2 0 0 0 22 17V5a2 2 0 0 0-1.999-2L16 3.002A5 5 0 0 0 12 5a5 5 0 0 0-4-2H4a2 2 0 0 0-2 2v12a2 2 0 0 0 1.999 2H8a5 5 0 0 1 4 2 5 5 0 0 1 4-2z"/> <path d="M6 13h2"/> <path d="M6 9h2"/>"#
            }
            // shield-check
            Icon::Check => {
                r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/> <path d="m9 12 2 2 4-4"/>"#
            }
            // git-compare
            Icon::Review => {
                r#"<circle cx="18" cy="18" r="3"/> <circle cx="6" cy="6" r="3"/> <path d="M13 6h3a2 2 0 0 1 2 2v7"/> <path d="M11 18H8a2 2 0 0 1-2-2V9"/>"#
            }
            // waypoints
            Icon::Impact => {
                r#"<path d="m10.586 5.414-5.172 5.172"/> <path d="m18.586 13.414-5.172 5.172"/> <path d="M6 12h12"/> <circle cx="12" cy="20" r="2"/> <circle cx="12" cy="4" r="2"/> <circle cx="20" cy="12" r="2"/> <circle cx="4" cy="12" r="2"/>"#
            }
            // git-commit-vertical
            Icon::Log => {
                r#"<path d="M12 3v6"/> <circle cx="12" cy="12" r="3"/> <path d="M12 15v6"/>"#
            }
            // boxes
            Icon::Model => {
                r#"<path d="M2.97 12.92A2 2 0 0 0 2 14.63v3.24a2 2 0 0 0 .97 1.71l3 1.8a2 2 0 0 0 2.06 0L12 19v-5.5l-5-3z"/> <path d="m7 16.5-4.74-2.85"/> <path d="m7 16.5 5-3"/> <path d="M7 16.5v5.17"/> <path d="M12 13.5V19l3.97 2.38a2 2 0 0 0 2.06 0l3-1.8a2 2 0 0 0 .97-1.71v-3.24a2 2 0 0 0-.97-1.71L17 10.5z"/> <path d="m17 16.5-5-3"/> <path d="m17 16.5 4.74-2.85"/> <path d="M17 16.5v5.17"/> <path d="M7.97 4.42A2 2 0 0 0 7 6.13v4.37l5 3 5-3V6.13a2 2 0 0 0-.97-1.71l-3-1.8a2 2 0 0 0-2.06 0z"/> <path d="M12 8 7.26 5.15"/> <path d="m12 8 4.74-2.85"/> <path d="M12 13.5V8"/>"#
            }
            // list-chevrons-up-down
            Icon::UnfoldAll => {
                r#"<path d="M3 5h8"/> <path d="M3 12h8"/> <path d="M3 19h8"/> <path d="m15 8 3-3 3 3"/> <path d="m15 16 3 3 3-3"/>"#
            }
            // list-chevrons-down-up
            Icon::FoldAll => {
                r#"<path d="M3 5h8"/> <path d="M3 12h8"/> <path d="M3 19h8"/> <path d="m15 5 3 3 3-3"/> <path d="m15 19 3-3 3 3"/>"#
            }
            // archive
            Icon::Archive => {
                r#"<rect width="20" height="5" x="2" y="3" rx="1"/> <path d="M4 8v11a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8"/> <path d="M10 12h4"/>"#
            }
            // split
            Icon::Split => {
                r#"<path d="M16 3h5v5"/> <path d="M8 3H3v5"/> <path d="M12 22v-8.3a4 4 0 0 0-1.172-2.872L3 3"/> <path d="m15 9 6-6"/>"#
            }
            // trash
            Icon::Trash => {
                r#"<path d="M10 11v6"/> <path d="M14 11v6"/> <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/> <path d="M3 6h18"/> <path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>"#
            }
            // eye
            Icon::Eye => {
                r#"<path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0"/> <circle cx="12" cy="12" r="3"/>"#
            }
            // rotate-ccw
            Icon::Reload => {
                r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/> <path d="M3 3v5h5"/>"#
            }
            // circle-dot
            Icon::Changed => r#"<circle cx="12" cy="12" r="1"/> <circle cx="12" cy="12" r="10"/>"#,
            // inbox
            Icon::Activity => {
                r#"<polyline points="22 12 16 12 14 15 10 15 8 12 2 12"/> <path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11"/>"#
            }
            // command
            Icon::Command => {
                r#"<path d="M15 6v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3V6a3 3 0 1 0-3 3h12a3 3 0 1 0-3-3"/>"#
            }
            // check
            Icon::Tick => r#"<path d="M20 6 9 17l-5-5"/>"#,
            // table-2
            Icon::Table => {
                r#"<path d="M3 9h18"/> <path d="M9 3v18"/> <rect x="3" y="3" width="18" height="18" rx="2"/>"#
            }
            // bot
            Icon::Bot => {
                r#"<path d="M12 8V4H8"/> <rect width="16" height="12" x="4" y="8" rx="2"/> <path d="M2 14h2"/> <path d="M20 14h2"/> <path d="M15 13v2"/> <path d="M9 13v2"/>"#
            }
            // user
            Icon::User => {
                r#"<path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/> <circle cx="12" cy="7" r="4"/>"#
            }
            // hard-drive
            Icon::Disk => {
                r#"<path d="M10 16h.01"/> <path d="M2.212 11.577a2 2 0 0 0-.212.896V18a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-5.527a2 2 0 0 0-.212-.896L18.55 5.11A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/> <path d="M21.946 12.013H2.054"/> <path d="M6 16h.01"/>"#
            }
            // undo-2
            Icon::Move => {
                r#"<path d="M12 2v20"/> <path d="m8 18 4 4 4-4"/> <path d="m8 6 4-4 4 4"/>"#
            }
            Icon::Undo => {
                r#"<path d="M9 14 4 9l5-5"/> <path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11"/>"#
            }
        }
    }
}

/// An icon, hidden from screen readers (the control around it is named).
pub fn icon(i: Icon) -> AnyView {
    svg("i", "0 0 24 24", "2", i.body())
}

/// The one drawing of them all: as a type of its own each place that shows an icon would
/// copy how it is drawn. Not `InertElement`, a template copied whole: moving through
/// a list took 1.1 to 1.5 times as long with it, for 3 kB.
fn svg(
    class: &'static str,
    view_box: &'static str,
    width: &'static str,
    body: &'static str,
) -> AnyView {
    view! {
        <svg
            class=class
            viewBox=view_box
            fill="none"
            stroke="currentColor"
            stroke-width=width
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
            focusable="false"
            inner_html=body
        ></svg>
    }
    .into_any()
}

/// tyr's own mark (DESIGN.md, Icon): the rune ᛏ drawn as a trace, a parent item at the
/// apex in the accent (`.mark-apex`) and the three items that refine it below, in the
/// colour of the text. `static/favicon.svg` is the same drawing on an accent tile.
pub const MARK: &str = concat!(
    r#"<path d="M7.23 14.77L16 6L24.77 14.77M16 6V26.5"/>"#,
    r#"<circle cx="7.23" cy="14.77" r="3" fill="currentColor" stroke="none"/>"#,
    r#"<circle cx="24.77" cy="14.77" r="3" fill="currentColor" stroke="none"/>"#,
    r#"<circle cx="16" cy="27" r="3" fill="currentColor" stroke="none"/>"#,
    r#"<circle class="mark-apex" cx="16" cy="6" r="3.8" stroke="none"/>"#,
);

/// The mark, as decoration beside the name it stands for.
pub fn mark() -> AnyView {
    svg("mark", "0 0 32 32", "3", MARK)
}

/// The loading icon: the mark, turning about its stem and resting (a pulse under reduced
/// motion) once a short wait has passed.
pub fn spinner() -> AnyView {
    svg("i spin", "0 0 32 32", "3", MARK)
}

/// [`spinner`] as HTML, for controls written as a string.
pub fn spinner_html() -> String {
    svg_html("i spin", "0 0 32 32", "3", MARK)
}

/// [`icon`] as HTML, for text written as a string.
pub fn html(i: Icon) -> String {
    svg_html("i", "0 0 24 24", "2", i.body())
}

fn svg_html(class: &str, view_box: &str, width: &str, body: &str) -> String {
    format!(
        "<svg class=\"{class}\" viewBox=\"{view_box}\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"{width}\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\">{body}</svg>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="acc30eea-ab87-4967-a074-0ed76b1291ba" type="unittest">
    /// Every icon has a shape of SVG elements only, and no two icons share one.
    /// <tyr-link type="verifies" target="7d348254-1b51-4055-bcef-460d2086f97b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn icons_have_shapes() {
        let mut seen = std::collections::HashSet::new();
        for i in Icon::ALL {
            let b = i.body();
            assert!(b.starts_with('<') && b.ends_with("/>"), "{i:?}: {b}");
            assert!(!b.contains("<script") && !b.contains(" on"), "{i:?}");
            assert!(seen.insert(b), "{i:?} repeats a shape");
        }
    }

    /// <tyr-item id="b127f43f-f6a6-4b47-b23e-40f45dc453e0" type="unittest">
    /// tyr's icon is one drawing: the favicon is an SVG of 32 units on a tile of the light
    /// accent holding the mark's shapes, the app's page names it (and the 180 px
    /// apple-touch icon) as its icon, and the top bar's brand shows the mark before the
    /// name, its apex in the accent, also on hover.
    /// <tyr-link type="verifies" target="7d348254-1b51-4055-bcef-460d2086f97b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_icon_is_one_drawing() {
        let fav = include_str!("../static/favicon.svg");
        assert!(
            fav.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">"#),
            "{fav}"
        );
        assert!(fav.trim_end().ends_with("</svg>"), "{fav}");
        assert_eq!(fav.matches("<g ").count(), fav.matches("</g>").count());
        let css = include_str!("../static/tyr.css");
        // The light theme's accent: the first `:root` block's.
        let light = css.split(":root {").nth(1).unwrap();
        let accent = light[..light.find('}').unwrap()]
            .split("--accent: ")
            .nth(1)
            .unwrap();
        let accent = &accent[..accent.find(';').unwrap()];
        assert!(
            fav.contains(&format!(
                r#"<rect width="32" height="32" rx="7" fill="{accent}"/>"#
            )),
            "{accent}"
        );
        // The mark's shapes, the accent's class and the text's colour aside, are the tile's.
        let shapes = |s: &str| -> Vec<String> {
            s.split('<')
                .filter(|e| e.starts_with("path ") || e.starts_with("circle "))
                .map(|e| {
                    let attrs = |a: &str| {
                        e.split_once(&format!(" {a}=\""))
                            .map(|(_, r)| r[..r.find('"').unwrap()].to_string())
                    };
                    format!(
                        "{:?} {:?} {:?} {:?}",
                        attrs("d"),
                        attrs("cx"),
                        attrs("cy"),
                        attrs("r")
                    )
                })
                .collect()
        };
        assert_eq!(shapes(MARK).len(), 5);
        assert_eq!(shapes(MARK), shapes(fav));
        assert!(MARK.contains(r#"class="mark-apex""#));
        assert!(css.contains(".mark-apex { fill: var(--accent); }"));
        // On hover the name takes the accent, the mark keeps its two colours.
        assert!(css.contains(".brand:hover svg.mark { color: var(--text); }"));
        let index = include_str!("../static/index.html");
        assert!(
            index.contains(r#"<link rel="icon" type="image/svg+xml" href="/favicon.svg">"#),
            "{index}"
        );
        assert!(index.contains(r#"<link rel="apple-touch-icon" href="/apple-touch-icon.png">"#));
        let png = include_bytes!("../static/apple-touch-icon.png");
        assert_eq!(&png[1..4], b"PNG");
        let size = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!((size(16), size(20)), (180, 180));
        let shell = crate::shell::SOURCE;
        assert!(shell.contains(r#"{crate::icons::mark()}<span class="vh">"tyr"</span>"#));
    }
}
