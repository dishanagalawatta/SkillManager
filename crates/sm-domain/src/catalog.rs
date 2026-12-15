//! Built-in curated catalog of ready-to-install skill packages.
//!
//! Ported from the legacy Python catalog (`skill_packages/catalog.py`):
//! seven git collections offered as one-click installs in the Packages
//! section. Entries are suggestions only — nothing auto-installs.
//! The legacy eighth entry ("Skills Installer (npx)") is omitted: the
//! Rust package installer clones git repositories only.

/// One curated package offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogPackage {
    /// Stable slug, unique within the catalog.
    pub id: &'static str,
    pub display_name: &'static str,
    pub description: &'static str,
    pub author: &'static str,
    pub tags: &'static [&'static str],
    /// Git clone URL.
    pub url: &'static str,
    pub featured: bool,
}

/// Built-in catalog. Featured entries render first in the UI.
pub const BUILTIN_CATALOG: &[CatalogPackage] = &[
    CatalogPackage {
        id: "vercel-skills",
        display_name: "Vercel Skills",
        description: "The official skills collection from Vercel \u{2014} web design, UI review and deployment helpers for coding agents.",
        author: "Vercel",
        tags: &["frontend", "design", "deployment", "react"],
        url: "https://github.com/vercel-labs/skills.git",
        featured: true,
    },
    CatalogPackage {
        id: "anthropic-skills",
        display_name: "Anthropic Skills",
        description: "Reference skills published by Anthropic \u{2014} documents, slides, spreadsheets and PDFs.",
        author: "Anthropic",
        tags: &["documents", "slides", "pdf", "spreadsheets"],
        url: "https://github.com/anthropics/skills.git",
        featured: true,
    },
    CatalogPackage {
        id: "agentic-awesome-skills",
        display_name: "Agentic Awesome Skills",
        description: "A large community collection of agent skills covering development, testing and automation. (Large repository \u{2014} clone is ~560 MB.)",
        author: "sickn33",
        tags: &["community", "automation", "testing"],
        url: "https://github.com/sickn33/agentic-awesome-skills.git",
        featured: true,
    },
    CatalogPackage {
        id: "superpowers",
        display_name: "Superpowers",
        description: "A complete agent workflow: brainstorming, planning, implementation and verification skills.",
        author: "obra",
        tags: &["workflow", "planning", "review"],
        url: "https://github.com/obra/superpowers.git",
        featured: false,
    },
    CatalogPackage {
        id: "marketingskills",
        display_name: "Marketing Skills",
        description: "Marketing, copywriting and growth skills for content and campaign work.",
        author: "coreyhaines31",
        tags: &["marketing", "copywriting", "seo"],
        url: "https://github.com/coreyhaines31/marketingskills.git",
        featured: false,
    },
    CatalogPackage {
        id: "stitch-skills",
        display_name: "Stitch Skills",
        description: "Design-to-code skills for turning mockups and screenshots into production UI.",
        author: "Google Labs",
        tags: &["design", "ui", "figma"],
        url: "https://github.com/google-labs-code/stitch-skills.git",
        featured: false,
    },
    CatalogPackage {
        id: "devmarketing-skills",
        display_name: "DevMarketing Skills",
        description: "Developer-marketing skills for launch notes, changelogs and technical content.",
        author: "jonathimer",
        tags: &["marketing", "launch", "content"],
        url: "https://github.com/jonathimer/devmarketing-skills.git",
        featured: false,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_ids_and_urls_are_unique() {
        let mut ids = HashSet::new();
        let mut urls = HashSet::new();
        for entry in BUILTIN_CATALOG {
            assert!(ids.insert(entry.id), "duplicate id {}", entry.id);
            assert!(urls.insert(entry.url), "duplicate url {}", entry.url);
            assert!(entry.url.starts_with("https://github.com/"));
            assert!(!entry.display_name.is_empty());
        }
        assert_eq!(BUILTIN_CATALOG.len(), 7);
    }

    #[test]
    fn three_entries_are_featured() {
        assert_eq!(BUILTIN_CATALOG.iter().filter(|e| e.featured).count(), 3);
    }
}
