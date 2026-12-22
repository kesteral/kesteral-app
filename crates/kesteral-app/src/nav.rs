//! The sidebar's pages and groups.

use crate::icons::IconName;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    People,
    UserSearch,
    Connections,
    Map,
    Files,
    DoubleCheck,
    Doubles,
    ChangeLog,
    Search,
    Settings,
}

pub struct NavGroup {
    pub label: &'static str,
    pub pages: &'static [Page],
}

pub const GROUPS: &[NavGroup] = &[
    NavGroup { label: "Overview", pages: &[Page::Dashboard] },
    NavGroup { label: "Research", pages: &[Page::People, Page::UserSearch, Page::Connections, Page::Map, Page::Files] },
    NavGroup { label: "Review", pages: &[Page::DoubleCheck, Page::Doubles, Page::ChangeLog] },
];

impl Page {
    pub const ALL: [Page; 11] = [
        Page::Dashboard, Page::People, Page::UserSearch, Page::Connections, Page::Map, Page::Files, Page::DoubleCheck,
        Page::Doubles, Page::ChangeLog, Page::Search, Page::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::Dashboard => "Dashboard",
            Page::People => "People",
            Page::UserSearch => "User search",
            Page::Connections => "Connections",
            Page::Map => "Map",
            Page::Files => "Files",
            Page::DoubleCheck => "Double-check these",
            Page::Doubles => "Find doubles",
            Page::ChangeLog => "Change log",
            Page::Search => "Search",
            Page::Settings => "Settings",
        }
    }

    pub fn href(self) -> &'static str {
        match self {
            Page::Dashboard => "/",
            Page::People => "/people",
            Page::UserSearch => "/user-search",
            Page::Connections => "/connections",
            Page::Map => "/map",
            Page::Files => "/files",
            Page::DoubleCheck => "/double-check",
            Page::Doubles => "/doubles",
            Page::ChangeLog => "/changes",
            Page::Search => "/search",
            Page::Settings => "/settings",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            Page::Dashboard => IconName::Dashboard,
            Page::People => IconName::People,
            Page::UserSearch => IconName::Globe,
            Page::Connections => IconName::Connections,
            Page::Map => IconName::Map,
            Page::Files => IconName::Folder,
            Page::DoubleCheck => IconName::Alert,
            Page::Doubles => IconName::Doubles,
            Page::ChangeLog => IconName::History,
            Page::Search => IconName::Search,
            Page::Settings => IconName::Settings,
        }
    }

    /// The page a path belongs to; a profile counts as People.
    pub fn from_path(path: &str) -> Page {
        let first = path.trim_start_matches('/').split('/').next().unwrap_or("");
        Page::ALL.into_iter().find(|p| p.href()[1..] == *first).unwrap_or(Page::Dashboard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_and_routes_match() {
        let routes = include_str!("main.rs");
        for p in Page::ALL {
            assert_eq!(Page::from_path(p.href()), p);
            assert!(routes.contains(&format!("path!(\"{}\")", p.href())), "{} has no page", p.href());
        }
        assert_eq!(Page::from_path("/people/12"), Page::People);
    }

    #[test]
    fn the_sidebar_lists_each_page_once() {
        let listed: Vec<Page> = GROUPS.iter().flat_map(|g| g.pages.iter().copied()).collect();
        for p in Page::ALL {
            // Search opens from the top bar and Settings sits at the bottom.
            let expected = usize::from(!matches!(p, Page::Search | Page::Settings));
            assert_eq!(listed.iter().filter(|x| **x == p).count(), expected, "{p:?}");
        }
    }
}
