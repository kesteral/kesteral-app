//! Thin line icons (24×24, stroked with currentColor) and the logo mark.

use leptos::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconName {
    Dashboard,
    People,
    Folder,
    Connections,
    File,
    Alert,
    Copy,
    History,
    Search,
    Sidebar,
    User,
    Chevron,
    Plus,
    Pin,
    Keyboard,
    Pencil,
    Trash,
    Close,
    Upload,
    Image,
    Globe,
    Note,
    ArrowLeft,
    ArrowRight,
    External,
    Check,
    Tag,
    Info,
    Audio,
    Video,
}

impl IconName {
    fn markup(self) -> &'static str {
        match self {
            IconName::Dashboard => {
                r#"<rect x="3.5" y="3.5" width="7" height="8" rx="1"/><rect x="13.5" y="3.5" width="7" height="5" rx="1"/><rect x="13.5" y="11.5" width="7" height="9" rx="1"/><rect x="3.5" y="14.5" width="7" height="6" rx="1"/>"#
            }
            IconName::People => {
                r#"<circle cx="9" cy="8" r="3.5"/><path d="M2.5 20a6.5 6.5 0 0 1 13 0"/><path d="M15.5 4.7a3.5 3.5 0 0 1 0 6.6"/><path d="M18 14.2a6.5 6.5 0 0 1 3.5 5.8"/>"#
            }
            IconName::Folder => {
                r#"<path d="M3.5 7.5a2 2 0 0 1 2-2h3.6l2 2h7.4a2 2 0 0 1 2 2v8.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>"#
            }
            IconName::Connections => {
                r#"<circle cx="6" cy="6.5" r="2.5"/><circle cx="18" cy="8" r="2.5"/><circle cx="9.5" cy="18" r="2.5"/><path d="M8.5 6.8l7 .9"/><path d="M6.8 8.9l1.9 6.7"/><path d="M16.4 10l-5.3 6"/>"#
            }
            IconName::File => {
                r#"<path d="M14 3.5H7a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-10z"/><path d="M14 3.5v5h5"/>"#
            }
            IconName::Alert => {
                r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 7.8v4.7"/><path d="M12 16.2h.01"/>"#
            }
            IconName::Copy => {
                r#"<rect x="8.5" y="8.5" width="12" height="12" rx="1.5"/><path d="M15.5 8.5V5a1.5 1.5 0 0 0-1.5-1.5H5A1.5 1.5 0 0 0 3.5 5v9A1.5 1.5 0 0 0 5 15.5h3.5"/>"#
            }
            IconName::History => {
                r#"<path d="M3.5 12a8.5 8.5 0 1 0 2.6-6.1L3.5 8.5"/><path d="M3.5 3.5v5h5"/><path d="M12 7.5V12l3 2"/>"#
            }
            IconName::Search => r#"<circle cx="11" cy="11" r="6.5"/><path d="m20 20-4.4-4.4"/>"#,
            IconName::Sidebar => {
                r#"<rect x="3.5" y="4.5" width="17" height="15" rx="1.5"/><path d="M9.5 4.5v15"/>"#
            }
            IconName::User => r#"<circle cx="12" cy="8.5" r="3.8"/><path d="M5 20a7 7 0 0 1 14 0"/>"#,
            IconName::Chevron => r#"<path d="m7 9.5 5 5 5-5"/>"#,
            IconName::Plus => r#"<path d="M12 5.5v13"/><path d="M5.5 12h13"/>"#,
            IconName::Pin => {
                r#"<path d="M12 16.5V21"/><path d="M9 4h6l-1 6.5 3.5 3.5v2.5h-11V14L10 10.5z"/>"#
            }
            IconName::Keyboard => {
                r#"<rect x="2.5" y="6" width="19" height="12" rx="1.5"/><path d="M6.5 10h.01M10 10h.01M14 10h.01M17.5 10h.01M7.5 14h9"/>"#
            }
            IconName::Pencil => {
                r#"<path d="M4 20h4L19.2 8.8a2 2 0 0 0 0-2.8l-1.2-1.2a2 2 0 0 0-2.8 0L4 16z"/><path d="m13.5 6.5 4 4"/>"#
            }
            IconName::Trash => {
                r#"<path d="M4.5 7h15"/><path d="M9.5 7V4.5h5V7"/><path d="M6.5 7l.9 12.5h9.2L17.5 7"/>"#
            }
            IconName::Close => r#"<path d="m6.5 6.5 11 11"/><path d="m17.5 6.5-11 11"/>"#,
            IconName::Upload => r#"<path d="M12 15.5V4.5"/><path d="m7.5 9 4.5-4.5L16.5 9"/><path d="M4.5 15v3.5a1.5 1.5 0 0 0 1.5 1.5h12a1.5 1.5 0 0 0 1.5-1.5V15"/>"#,
            IconName::Image => {
                r#"<rect x="3.5" y="4.5" width="17" height="15" rx="1.5"/><circle cx="9" cy="10" r="1.8"/><path d="m4 18 5-5 3.5 3.5 2.5-2.5 5 5"/>"#
            }
            IconName::Globe => {
                r#"<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17"/><path d="M12 3.5c2.4 2.3 3.5 5.2 3.5 8.5s-1.1 6.2-3.5 8.5c-2.4-2.3-3.5-5.2-3.5-8.5s1.1-6.2 3.5-8.5z"/>"#
            }
            IconName::Note => {
                r#"<path d="M5.5 3.5h9l4 4v13h-13z"/><path d="M8.5 11.5h7M8.5 15h7M8.5 8h3"/>"#
            }
            IconName::ArrowLeft => r#"<path d="m14.5 6-6 6 6 6"/>"#,
            IconName::ArrowRight => r#"<path d="m9.5 6 6 6-6 6"/>"#,
            IconName::External => {
                r#"<path d="M13.5 4.5h6v6"/><path d="m19.5 4.5-8 8"/><path d="M17.5 14v4.5a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1v-11a1 1 0 0 1 1-1H10"/>"#
            }
            IconName::Check => r#"<path d="m5 12.5 4.5 4.5L19 7.5"/>"#,
            IconName::Tag => {
                r#"<path d="M3.5 12.2V4.5a1 1 0 0 1 1-1h7.7l8.3 8.3a1 1 0 0 1 0 1.4l-7.2 7.2a1 1 0 0 1-1.4 0z"/><circle cx="8" cy="8" r="1.3"/>"#
            }
            IconName::Info => r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5.2"/><path d="M12 7.8h.01"/>"#,
            IconName::Audio => {
                r#"<path d="M4 10v4"/><path d="M8 7v10"/><path d="M12 4v16"/><path d="M16 8v8"/><path d="M20 11v2"/>"#
            }
            IconName::Video => r#"<rect x="3" y="6" width="13" height="12" rx="1"/><path d="m16 10 5-3v10l-5-3"/>"#,
        }
    }
}

#[component]
pub fn Icon(name: IconName, #[prop(optional)] small: bool) -> impl IntoView {
    view! {
        <svg
            class=if small { "icon sm" } else { "icon" }
            viewBox="0 0 24 24"
            aria-hidden="true"
            inner_html=name.markup()
        ></svg>
    }
}

/// Angular kestrel mark.
#[component]
pub fn Logo() -> impl IntoView {
    view! {
        <svg class="logo" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M12 3 L13.7 8.1 L22.5 6.6 L15.2 11.8 L13.5 21 L12 18.4 L10.5 21 L8.8 11.8 L1.5 6.6 L10.3 8.1 Z" />
        </svg>
    }
}
