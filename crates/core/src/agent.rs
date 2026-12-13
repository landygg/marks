//! What an agent may do with one profile: search, read and list tags. Read-only, full text only:
//! no network, model or keychain.

use crate::msg::{Msg, MsgExt};
use crate::profiles;
use crate::store::{Bookmark, Status};
use anyhow::Result;
use serde::Serialize;
use std::path::PathBuf;

pub const DEFAULT_RESULTS: usize = 10;
pub const MAX_RESULTS: usize = 50;
pub const MAX_SUMMARY_CHARS: usize = 300;
/// Characters per page of `Reader::read`: below what agents' clients accept in one answer.
pub const PAGE_CHARS: usize = 20_000;
pub const MAX_TAGS: usize = 500;

/// Reads one profile. Each call opens the database and closes it, so an agent's long-lived server
/// never keeps reading a file that was replaced, migrated or deleted.
pub struct Reader {
    /// Path of the primary database.
    pub primary: PathBuf,
    /// Name of the profile; `None` is the first one.
    pub profile: Option<String>,
    pub notes_heading: String,
}

#[derive(Serialize)]
pub struct SearchResults {
    pub profile: String,
    pub results: Vec<SearchResult>,
}

#[derive(Serialize)]
pub struct SearchResult {
    pub id: i64,
    pub url: String,
    pub title: String,
    /// The summary or, without one, the page's description; at most `MAX_SUMMARY_CHARS`.
    pub summary: Option<String>,
    pub tags: Vec<String>,
    pub status: Status,
}

#[derive(Serialize)]
pub struct BookmarkPage {
    pub profile: String,
    pub id: i64,
    pub url: String,
    pub title: String,
    pub status: Status,
    /// If it changes between two pages, so did the text.
    pub updated_at: String,
    /// Up to `PAGE_CHARS` characters of `Bookmark::to_markdown`.
    pub markdown: String,
    pub total_chars: usize,
    /// Where the next page starts; `None` on the last one.
    pub next_offset: Option<usize>,
}

#[derive(Serialize)]
pub struct TagList {
    pub profile: String,
    /// How many tags there are, listed or not.
    pub total: usize,
    pub tags: Vec<TagCount>,
}

#[derive(Serialize)]
pub struct TagCount {
    pub tag: String,
    pub bookmarks: usize,
}

impl Reader {
    /// Full-text search, best matches first. `limit` is brought into `1..=MAX_RESULTS`.
    pub fn search(&self, query: &str, limit: usize) -> Result<SearchResults> {
        let (profile, store) = profiles::open_read_only(&self.primary, self.profile.as_deref())?;
        let found = store.search(query, limit.clamp(1, MAX_RESULTS))?;
        Ok(SearchResults {
            profile: profile.name,
            results: found.into_iter().map(search_result).collect(),
        })
    }

    /// The bookmark as Markdown, notes included, from character `offset` on.
    pub fn read(&self, id: i64, offset: usize) -> Result<BookmarkPage> {
        let (profile, store) = profiles::open_read_only(&self.primary, self.profile.as_deref())?;
        let b = store.get(id)?.msg(Msg::BookmarkNotFound)?;
        let text = b.to_markdown(&self.notes_heading);
        let total_chars = text.chars().count();
        let end = offset.saturating_add(PAGE_CHARS);
        Ok(BookmarkPage {
            profile: profile.name,
            id: b.id,
            url: b.url,
            title: b.title,
            status: b.status,
            updated_at: b.updated_at,
            markdown: text.chars().skip(offset).take(PAGE_CHARS).collect(),
            total_chars,
            next_offset: (end < total_chars).then_some(end),
        })
    }

    /// The `MAX_TAGS` most used tags.
    pub fn tags(&self) -> Result<TagList> {
        let (profile, store) = profiles::open_read_only(&self.primary, self.profile.as_deref())?;
        let counts = store.tag_counts()?;
        Ok(TagList {
            profile: profile.name,
            total: counts.len(),
            tags: counts
                .into_iter()
                .take(MAX_TAGS)
                .map(|(tag, bookmarks)| TagCount { tag, bookmarks })
                .collect(),
        })
    }
}

fn search_result(b: Bookmark) -> SearchResult {
    SearchResult {
        id: b.id,
        url: b.url,
        title: b.title,
        summary: b
            .summary
            .or(b.meta.description)
            .map(|s| s.chars().take(MAX_SUMMARY_CHARS).collect()),
        tags: b.tags,
        status: b.status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::PageMeta;
    use crate::msg::failure_msg;
    use crate::profiles::{Library, ProfileSeed};
    use crate::store::{BookmarkPatch, NewBookmark, lock};
    use std::path::Path;

    const NOTES_HEADING: &str = "## Notes";

    /// A library in its own folder, deleted on drop, and a reader of its first profile.
    struct Fixture {
        library: Library,
        reader: Reader,
        dir: PathBuf,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("marks-agent-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let primary = dir.join("marks.db");
            let seed = ProfileSeed {
                name: "Personal",
                initials: "PE",
            };
            Self {
                library: Library::open(&primary, &seed).unwrap(),
                reader: Reader {
                    primary,
                    profile: None,
                    notes_heading: NOTES_HEADING.into(),
                },
                dir,
            }
        }

        fn add(&self, n: usize, new: NewBookmark) -> i64 {
            let store = self.library.store(1).unwrap();
            let store = lock(&store).unwrap();
            store
                .add(NewBookmark {
                    url: format!("https://example.com/{n}"),
                    ..new
                })
                .unwrap()
                .id
        }

        fn markdown(&self, id: i64) -> String {
            let store = self.library.store(1).unwrap();
            let bookmark = lock(&store).unwrap().get(id).unwrap().unwrap();
            bookmark.to_markdown(NOTES_HEADING)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn with_content(content: &str) -> NewBookmark {
        NewBookmark {
            content: Some(content.into()),
            ..Default::default()
        }
    }

    fn with_tags(tags: &[&str]) -> NewBookmark {
        NewBookmark {
            tags: tags.iter().map(|t| t.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn search_caps_results_and_summaries() {
        let f = Fixture::new("search");
        for n in 0..60 {
            f.add(n, with_content("rust"));
        }
        for (limit, expected) in [(500, MAX_RESULTS), (0, 1), (DEFAULT_RESULTS, 10)] {
            let found = f.reader.search("rust", limit).unwrap();
            assert_eq!(found.results.len(), expected);
            assert_eq!(found.profile, "Personal");
        }

        let long = f.add(60, with_content("largo"));
        let described = f.add(
            61,
            NewBookmark {
                meta: PageMeta {
                    description: Some("descrita".into()),
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let bare = f.add(62, with_content("pelada"));
        {
            let store = f.library.store(1).unwrap();
            lock(&store)
                .unwrap()
                .conn
                .execute(
                    "UPDATE bookmarks SET summary = ?1 WHERE id = ?2",
                    rusqlite::params!["ñ".repeat(MAX_SUMMARY_CHARS + 1), long],
                )
                .unwrap();
        }
        for (query, id, summary) in [
            ("largo", long, Some("ñ".repeat(MAX_SUMMARY_CHARS))),
            ("descrita", described, Some("descrita".to_string())),
            ("pelada", bare, None),
        ] {
            let found = f.reader.search(query, 10).unwrap().results;
            assert_eq!(found.len(), 1, "{query}");
            assert_eq!((found[0].id, &found[0].summary), (id, &summary));
        }
    }

    #[test]
    fn odd_queries_are_not_errors() {
        let f = Fixture::new("odd");
        f.add(1, with_content("c++ tags:x OR nothing"));
        for query in ["", "   "] {
            assert!(f.reader.search(query, 10).unwrap().results.is_empty());
        }
        for query in ["\"", "---", "c++", "tags:x OR", "*"] {
            assert!(f.reader.search(query, 10).is_ok(), "{query}");
        }
    }

    #[test]
    fn pages_join_into_the_whole_text() {
        let f = Fixture::new("pages");
        let id = f.add(1, with_content(&"añ😀\n".repeat(15_000)));
        let whole = f.markdown(id);
        let (mut joined, mut offset) = (String::new(), Some(0));
        while let Some(at) = offset {
            let page = f.reader.read(id, at).unwrap();
            assert!(page.markdown.chars().count() <= PAGE_CHARS);
            assert_eq!(page.total_chars, whole.chars().count());
            joined.push_str(&page.markdown);
            offset = page.next_offset;
        }
        assert!(joined == whole, "the pages do not add up to the text");
        let past = f.reader.read(id, usize::MAX).unwrap();
        assert_eq!((past.markdown.as_str(), past.next_offset), ("", None));
    }

    #[test]
    fn a_text_of_exactly_one_page_has_no_next() {
        let f = Fixture::new("exact");
        let id = f.add(1, with_content(""));
        let room = PAGE_CHARS - f.markdown(id).chars().count();
        for (extra, next) in [(0, None), (1, Some(PAGE_CHARS))] {
            let store = f.library.store(1).unwrap();
            lock(&store)
                .unwrap()
                .set_content(id, &"x".repeat(room + extra))
                .unwrap();
            let page = f.reader.read(id, 0).unwrap();
            assert_eq!(page.total_chars, PAGE_CHARS + extra);
            assert_eq!(page.next_offset, next);
        }
    }

    #[test]
    fn read_includes_notes_and_status() {
        let f = Fixture::new("notes");
        let id = f.add(
            1,
            NewBookmark {
                notes: "mi nota".into(),
                ..Default::default()
            },
        );
        let page = f.reader.read(id, 0).unwrap();
        assert!(page.markdown.contains("mi nota"), "{}", page.markdown);
        assert_eq!(page.status, Status::Pending);
    }

    #[test]
    fn missing_bookmark_is_an_error() {
        let f = Fixture::new("missing");
        let err = f.reader.read(99, 0).err().unwrap();
        assert_eq!(failure_msg(&err), Some(&Msg::BookmarkNotFound));
    }

    #[test]
    fn tags_are_the_most_used_and_capped() {
        let f = Fixture::new("tags");
        f.add(1, with_tags(&["c", "b"]));
        f.add(2, with_tags(&["a", "b"]));
        let list = f.reader.tags().unwrap();
        let got: Vec<(&str, usize)> = list
            .tags
            .iter()
            .map(|t| (t.tag.as_str(), t.bookmarks))
            .collect();
        assert_eq!(got, [("b", 2), ("a", 1), ("c", 1)]);
        assert_eq!(list.total, 3);

        let many: Vec<String> = (0..MAX_TAGS - 2).map(|n| format!("t{n}")).collect();
        f.add(
            3,
            with_tags(&many.iter().map(String::as_str).collect::<Vec<_>>()),
        );
        let list = f.reader.tags().unwrap();
        assert_eq!((list.total, list.tags.len()), (MAX_TAGS + 1, MAX_TAGS));
    }

    #[test]
    fn responses_carry_no_secrets() {
        let f = Fixture::new("secrets");
        let id = f.add(1, with_tags(&["rust"]));
        let store = f.library.store(1).unwrap();
        let patch = BookmarkPatch {
            title: Some("rust".into()),
            notes: None,
            tags: None,
        };
        lock(&store).unwrap().update(id, patch).unwrap();
        let token = f.library.token(1).unwrap();
        for json in [
            serde_json::to_string(&f.reader.search("rust", 10).unwrap()).unwrap(),
            serde_json::to_string(&f.reader.read(id, 0).unwrap()).unwrap(),
            serde_json::to_string(&f.reader.tags().unwrap()).unwrap(),
        ] {
            assert!(json.contains("rust") && !json.contains(&token), "{json}");
        }
    }

    #[test]
    fn leaves_the_database_untouched() {
        let f = Fixture::new("untouched");
        let id = f.add(1, with_tags(&["rust"]));
        let digest = |path: &Path| std::fs::read(path).unwrap();
        let before = digest(&f.reader.primary);
        f.reader.search("rust", 10).unwrap();
        f.reader.read(id, 0).unwrap();
        f.reader.tags().unwrap();
        assert!(digest(&f.reader.primary) == before, "the file changed");
    }
}
