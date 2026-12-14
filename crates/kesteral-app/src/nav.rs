//! Pages the sidebar and breadcrumb know about.

use crate::icons::IconName;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    People,
    Projects,
    Connections,
    Files,
    DoubleCheck,
    Doubles,
    ChangeLog,
}

impl Page {
    pub fn title(self) -> &'static str {
        match self {
            Page::Dashboard => "Dashboard",
            Page::People => "People",
            Page::Projects => "Projects",
            Page::Connections => "Connections",
            Page::Files => "Files",
            Page::DoubleCheck => "Double-check these",
            Page::Doubles => "Find doubles",
            Page::ChangeLog => "Change log",
        }
    }

    pub fn href(self) -> &'static str {
        match self {
            Page::Dashboard => "/",
            Page::People => "/people",
            Page::Projects => "/projects",
            Page::Connections => "/connections",
            Page::Files => "/files",
            Page::DoubleCheck => "/double-check",
            Page::Doubles => "/doubles",
            Page::ChangeLog => "/changes",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Page::Dashboard => IconName::Dashboard,
            Page::People => IconName::People,
            Page::Projects => IconName::Folder,
            Page::Connections => IconName::Connections,
            Page::Files => IconName::File,
            Page::DoubleCheck => IconName::Alert,
            Page::Doubles => IconName::Copy,
            Page::ChangeLog => IconName::History,
        }
    }

    /// Pages that work today. The rest stay out of the sidebar and off the
    /// dashboard until their milestone is built.
    pub fn is_built(self) -> bool {
        matches!(self, Page::Dashboard | Page::People | Page::Files | Page::DoubleCheck)
    }

    /// The page a URL path belongs to (`/people/42` belongs to People).
    pub fn from_path(path: &str) -> Page {
        let first = path.trim_start_matches('/').split('/').next().unwrap_or("");
        GROUPS
            .iter()
            .flat_map(|g| g.pages)
            .copied()
            .find(|p| p.href().trim_start_matches('/') == first)
            .unwrap_or(Page::Dashboard)
    }
}

pub struct NavGroup {
    pub label: &'static str,
    pub pages: &'static [Page],
}

pub const GROUPS: &[NavGroup] = &[
    NavGroup {
        label: "Overview",
        pages: &[Page::Dashboard],
    },
    NavGroup {
        label: "Research",
        pages: &[Page::People, Page::Projects, Page::Connections, Page::Files],
    },
    NavGroup {
        label: "Review",
        pages: &[Page::DoubleCheck, Page::Doubles, Page::ChangeLog],
    },
];
