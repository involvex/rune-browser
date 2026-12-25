//! Browser marks that the kit catalog does not have: a bindrune, a reload arrow,
//! a shield, a gear, and a bookmark ribbon.

use rune::Icon;

/// Shield with a three-stroke stave. The window icon and the title strip use the same mark.
pub static MARK: Icon = Icon {
    name: "rune-mark",
    view: 16.0,
    body: r#"<path d="M8 1.4L13.6 4.2V8.7L11.2 12.2L8 14.6L4.8 12.2L2.4 8.7V4.2Z" stroke="currentColor" stroke-linejoin="round"/><path d="M8 4.5V11.5M8 6.7L11.1 5M8 8.6L5.1 11.3" stroke="currentColor" stroke-linecap="round"/>"#,
};

/// Circular arrow for reload. Stop stays on the kit close glyph.
pub static RELOAD: Icon = Icon {
    name: "rune-reload",
    view: 16.0,
    body: r#"<path d="M13.4 8.1A5.3 5.3 0 1 1 12.1 4.3" stroke="currentColor" stroke-linecap="round"/><path d="M12.1 1.7V4.5H9.3" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Ad-block shield. The address field keeps the lock for https.
pub static SHIELD: Icon = Icon {
    name: "rune-shield",
    view: 16.0,
    body: r#"<path d="M8 1.6L13.3 4V8.3C13.3 11.2 11 13.4 8 14.5C5 13.4 2.7 11.2 2.7 8.3V4Z" stroke="currentColor" stroke-linejoin="round"/>"#,
};

/// Settings gear, distinct from the info glyph.
pub static GEAR: Icon = Icon {
    name: "rune-gear",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="2.15" stroke="currentColor"/><path d="M8 2.3V4.2M8 11.8V13.7M2.3 8H4.2M11.8 8H13.7M4 4L5.35 5.35M10.65 10.65L12 12M12 4L10.65 5.35M5.35 10.65L4 12" stroke="currentColor" stroke-linecap="round"/>"#,
};

/// Puzzle piece for the extensions toolbar button.
pub static PUZZLE: Icon = Icon {
    name: "rune-puzzle",
    view: 16.0,
    body: r#"<path d="M6.2 2.4H9.8V4.1C9.8 4.8 10.4 5.3 11.1 5.3C11.8 5.3 12.4 4.8 12.4 4.1V2.4H13.6V6.2H11.9C11.2 6.2 10.7 6.8 10.7 7.5C10.7 8.2 11.2 8.8 11.9 8.8H13.6V13.6H9.8V11.9C9.8 11.2 9.2 10.7 8.5 10.7C7.8 10.7 7.2 11.2 7.2 11.9V13.6H2.4V8.8H4.1C4.8 8.8 5.3 8.2 5.3 7.5C5.3 6.8 4.8 6.2 4.1 6.2H2.4V2.4H6.2Z" stroke="currentColor" stroke-linejoin="round"/>"#,
};

/// Saved pages. The star stays the control for bookmarking the current page.
pub static RIBBON: Icon = Icon {
    name: "rune-ribbon",
    view: 16.0,
    body: r#"<path d="M3.2 2.3H9.3V13.7L6.25 11.5L3.2 13.7Z" stroke="currentColor" stroke-linejoin="round"/><path d="M9.3 4.2H12.8V13.7" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Down arrow into a tray for the downloads shelf.
pub static DOWNLOAD: Icon = Icon {
    name: "rune-download",
    view: 16.0,
    body: r#"<path d="M8 2.4V10.2M5.2 7.6L8 10.4L10.8 7.6" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round"/><path d="M3.2 12.8H12.8" stroke="currentColor" stroke-linecap="round"/>"#,
};
