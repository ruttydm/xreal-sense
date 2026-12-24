//! Icons on a 16-point grid, drawn for this panel.

use rune::Icon;

macro_rules! icons {
    ($($name:ident $id:literal $body:literal;)*) => {
        $(pub static $name: Icon = Icon {
            name: concat!("xreal-", $id),
            view: 16.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>"
            ),
        };)*
    };
}

icons! {
    GLASSES "glasses" r#"<path d="M1.5 6.2C1.5 5.5 2 5 2.7 5H6C6.7 5 7.1 5.4 7.2 6L7.3 6.6H8.7L8.8 6C8.9 5.4 9.3 5 10 5H13.3C14 5 14.5 5.5 14.5 6.2V8.4C14.5 9.8 13.5 11 12.1 11H11.4C10.3 11 9.4 10.4 9 9.4L8.7 8.4H7.3L7 9.4C6.6 10.4 5.7 11 4.6 11H3.9C2.5 11 1.5 9.8 1.5 8.4Z"/>"#;
    DESKTOP "desktop" r#"<rect x="2" y="2.8" width="12" height="8" rx="1.6"/><path d="M8 10.8V13.2M5.6 13.2H10.4"/>"#;
    PROFILES "profiles" r#"<path d="M8 2.2L14 5.4L8 8.6L2 5.4Z"/><path d="M2.4 8.3L8 11.3L13.6 8.3"/><path d="M2.4 10.9L8 13.9L13.6 10.9"/>"#;
    AUTOMATION "automation" r#"<path d="M8.9 1.8L3.4 9H7.5L7 14.2L12.6 7H8.5Z"/>"#;
    SENSORS "sensors" r#"<path d="M1.6 8.4H4L5.8 3.4L9 12.8L10.8 8.4H14.4"/>"#;
    RECENTER "recenter" r#"<circle cx="8" cy="8" r="4.6"/><path d="M8 1.6V4.6M8 11.4V14.4M1.6 8H4.6M11.4 8H14.4"/>"#;
    REFRESH "refresh" r#"<path d="M13.4 8A5.4 5.4 0 1 1 11.6 4L13.4 5.6"/><path d="M13.5 2.6V5.7H10.4"/>"#;
    PLUG "plug" r#"<path d="M5.6 1.8V4.8M10.4 1.8V4.8M3.8 4.8H12.2V7.2A4.2 4.2 0 0 1 3.8 7.2ZM8 11.4V14.2"/>"#;
    LOCK "lock" r#"<rect x="3.4" y="7" width="9.2" height="6.6" rx="1.6"/><path d="M5.4 7V5A2.6 2.6 0 0 1 10.6 5V7"/>"#;
    TRASH "trash" r#"<path d="M2.8 4.3H13.2M6.2 4.3V2.8H9.8V4.3M4 4.3L4.6 13.2H11.4L12 4.3M6.7 6.9V10.7M9.3 6.9V10.7"/>"#;
    SAVE "save" r#"<path d="M8 2.2V9.6M5 6.9L8 9.9L11 6.9M2.6 10.6V12.2A1.4 1.4 0 0 0 4 13.6H12A1.4 1.4 0 0 0 13.4 12.2V10.6"/>"#;
    CHECK "check" r#"<path d="M3.2 8.4L6.4 11.6L12.8 4.8"/>"#;
    WARNING "warning" r#"<path d="M8 2.4L14.4 13.2H1.6Z"/><path d="M8 6.6V9.4M8 11.3V11.4"/>"#;
}
