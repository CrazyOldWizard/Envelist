//! Entry model, persistence and the mutations the UI is allowed to perform.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Todo,
    Note,
}

impl Kind {
    pub fn is_todo(self) -> bool {
        matches!(self, Kind::Todo)
    }
}

/// The fixed palette a row's dot cycles through. `None` on the entry means no
/// color, so the cycle is none → red → yellow → green → blue → none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tag {
    Red,
    Yellow,
    Green,
    Blue,
}

impl Tag {
    /// The next color after this one; the last color wraps back to no color.
    pub fn next(self) -> Option<Tag> {
        match self {
            Tag::Red => Some(Tag::Yellow),
            Tag::Yellow => Some(Tag::Green),
            Tag::Green => Some(Tag::Blue),
            Tag::Blue => None,
        }
    }
}

/// One entry is one block of plain text. Archiving is derived from `done`; it
/// is never stored separately.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub text: String,
    pub kind: Kind,
    pub done: bool,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub done_at: Option<DateTime<Utc>>,
    /// A user-chosen color dot; absent from files written before tags existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<Tag>,
}

impl Entry {
    pub fn is_open_todo(&self) -> bool {
        self.kind.is_todo() && !self.done
    }

    pub fn is_archived(&self) -> bool {
        self.kind.is_todo() && self.done
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Document {
    #[serde(default = "document_version")]
    version: u32,
    #[serde(default)]
    entries: Vec<Entry>,
}

fn document_version() -> u32 {
    1
}

impl Default for Document {
    fn default() -> Self {
        Self {
            version: document_version(),
            entries: Vec::new(),
        }
    }
}

pub struct Store {
    doc: Document,
    path: PathBuf,
    last_error: Option<String>,
}

/// What happened when the user pointed Envelist at another database folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchOutcome {
    /// The chosen folder already resolves to the file in use.
    SameFile,
    /// An existing Envelist database in the chosen folder was opened.
    OpenedExisting,
    /// The folder had no database, so the current entries were copied there.
    CreatedFromCurrent,
}

impl Store {
    /// Opens the database for `data_dir`, or the default location when `None`.
    pub fn load_for(data_dir: Option<&Path>) -> Self {
        Self::load_at(data_path_for(data_dir))
    }

    pub fn load_at(path: PathBuf) -> Self {
        let mut store = Self {
            doc: load_document(&path),
            path,
            last_error: None,
        };
        store.sort();
        store
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Changes which JSON file the store uses.
    ///
    /// If the destination already exists it is opened only when it looks like
    /// an Envelist database; the current entries and the existing file are
    /// left untouched on any failure. If it does not exist, the current
    /// entries are written there first, then the store switches to it. The old
    /// file is never deleted, so changing folders is reversible.
    pub fn switch_to(&mut self, new_path: PathBuf) -> Result<SwitchOutcome, String> {
        if new_path == self.path {
            return Ok(SwitchOutcome::SameFile);
        }

        match fs::read_to_string(&new_path) {
            Ok(raw) => {
                let mut doc = parse_existing_document(&raw).map_err(|reason| {
                    format!(
                        "{} cannot be used as the database: {reason}",
                        new_path.display()
                    )
                })?;
                sort_document(&mut doc);
                self.doc = doc;
                self.path = new_path;
                self.last_error = None;
                Ok(SwitchOutcome::OpenedExisting)
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                let mut doc = self.doc.clone();
                doc.version = document_version();
                write_document(&new_path, &doc).map_err(|err| {
                    format!(
                        "cannot create {}: {err}; the database is still at {}",
                        new_path.display(),
                        self.path.display()
                    )
                })?;
                self.doc = doc;
                self.path = new_path;
                self.last_error = None;
                Ok(SwitchOutcome::CreatedFromCurrent)
            }
            Err(err) => Err(format!(
                "cannot open {}: {err}; the database is still at {}",
                new_path.display(),
                self.path.display()
            )),
        }
    }

    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.doc.entries
    }

    pub fn add(&mut self, kind: Kind, text: &str) -> Option<String> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let entry = Entry {
            id: uuid::Uuid::new_v4().to_string(),
            text: text.to_owned(),
            kind,
            done: false,
            created_at: Utc::now(),
            done_at: None,
            tag: None,
        };
        let id = entry.id.clone();
        self.doc.entries.push(entry);
        self.sort();
        self.save();
        Some(id)
    }

    /// Ticking never destroys anything: it only flips `done` and stamps `done_at`.
    pub fn tick(&mut self, id: &str) {
        if let Some(entry) = self.find_mut(id)
            && entry.kind.is_todo()
            && !entry.done
        {
            entry.done = true;
            entry.done_at = Some(Utc::now());
        }
        self.save();
    }

    /// Undo and restore are the same operation: clear `done` and `done_at`.
    pub fn untick(&mut self, id: &str) {
        if let Some(entry) = self.find_mut(id) {
            entry.done = false;
            entry.done_at = None;
        }
        self.save();
    }

    /// Replaces an entry's text. Blank text is rejected so editing can never
    /// silently empty an entry; the caller keeps the old text in that case.
    pub fn set_text(&mut self, id: &str, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        if let Some(entry) = self.find_mut(id) {
            if entry.text == text {
                return true;
            }
            entry.text = text.to_owned();
            self.save();
            return true;
        }
        false
    }

    /// Advances a row's color dot one step and reports the new color.
    pub fn cycle_tag(&mut self, id: &str) -> Option<Tag> {
        let mut next = None;
        if let Some(entry) = self.find_mut(id) {
            entry.tag = match entry.tag {
                Some(tag) => tag.next(),
                None => Some(Tag::Red),
            };
            next = entry.tag;
        }
        self.save();
        next
    }

    pub fn remove(&mut self, id: &str) {
        self.doc.entries.retain(|entry| entry.id != id);
        self.save();
    }

    fn find_mut(&mut self, id: &str) -> Option<&mut Entry> {
        self.doc.entries.iter_mut().find(|entry| entry.id == id)
    }

    fn sort(&mut self) {
        sort_document(&mut self.doc);
    }

    fn save(&mut self) {
        match self.write() {
            Ok(()) => self.last_error = None,
            Err(err) => {
                eprintln!("envelist: cannot save {}: {err}", self.path.display());
                self.last_error = Some(err.to_string());
            }
        }
    }

    fn write(&mut self) -> io::Result<()> {
        self.doc.version = document_version();
        write_document(&self.path, &self.doc)
    }
}

fn sort_document(doc: &mut Document) {
    doc.entries
        .sort_by_key(|entry| std::cmp::Reverse(entry.created_at));
}

fn write_document(path: &Path, doc: &Document) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(doc).map_err(io::Error::other)?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, json.as_bytes())?;
    fs::rename(&temp, path)
}

fn load_document(path: &Path) -> Document {
    match fs::read_to_string(path) {
        Ok(raw) => parse_document(&raw, path),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Document::default(),
        Err(err) => {
            eprintln!("envelist: cannot open {}: {err}", path.display());
            Document::default()
        }
    }
}

/// Checks that a file we are about to adopt really is an Envelist database.
/// The lenient startup loader accepts an object with no `entries`; a file
/// chosen in Preferences must have the entries list so a stray JSON file in a
/// synced folder is never mistaken for the database and then overwritten.
fn parse_existing_document(raw: &str) -> Result<Document, String> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|err| format!("not valid JSON ({err})"))?;
    let has_entries = value
        .as_object()
        .and_then(|object| object.get("entries"))
        .is_some_and(serde_json::Value::is_array);
    if !has_entries {
        return Err("the JSON has no \"entries\" list".to_owned());
    }
    serde_json::from_value::<Document>(value).map_err(|err| format!("invalid entry data ({err})"))
}

fn parse_document(raw: &str, path: &Path) -> Document {
    match serde_json::from_str::<Document>(raw) {
        Ok(doc) => doc,
        Err(err) => {
            eprintln!("envelist: cannot read {}: {err}", path.display());
            Document::default()
        }
    }
}

/// Name of the JSON file inside the chosen data folder.
pub const DATABASE_FILE: &str = "envelist.json";

/// The folder from `ENVELIST_DATA_DIR`, if set. It deliberately overrides the
/// preference so portable setups and tests keep their explicit location.
pub fn env_data_dir() -> Option<PathBuf> {
    std::env::var_os("ENVELIST_DATA_DIR").map(PathBuf::from)
}

/// Resolves the database file: explicit environment override, then the saved
/// preference, then the default Documents folder.
pub fn data_path_for(preferred_dir: Option<&Path>) -> PathBuf {
    resolve_data_path(env_data_dir(), preferred_dir, default_data_path())
}

fn resolve_data_path(
    env_dir: Option<PathBuf>,
    preferred_dir: Option<&Path>,
    default_path: PathBuf,
) -> PathBuf {
    if let Some(dir) = env_dir {
        return dir.join(DATABASE_FILE);
    }
    if let Some(dir) = preferred_dir.filter(|dir| !dir.as_os_str().is_empty()) {
        return dir.join(DATABASE_FILE);
    }
    default_path
}

/// The default database file, ignoring both the preference and the environment.
pub fn default_data_path() -> PathBuf {
    store_dir(dirs::document_dir(), dirs::data_dir()).join(DATABASE_FILE)
}

/// Notes live in the user's Documents folder so they are easy to find and get
/// picked up by whatever backs that folder up. Fall back to the app-data dir
/// when a platform has no Documents folder, and to the working directory as a
/// last resort.
fn store_dir(documents: Option<PathBuf>, app_data: Option<PathBuf>) -> PathBuf {
    documents
        .or(app_data)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Envelist")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn store_at(path: &Path) -> Store {
        Store {
            doc: Document::default(),
            path: path.to_path_buf(),
            last_error: None,
        }
    }

    fn find<'a>(store: &'a Store, id: &str) -> &'a Entry {
        store
            .entries()
            .iter()
            .find(|entry| entry.id == id)
            .expect("entry exists")
    }

    fn scratch_path(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("envelist-test-{name}-{unique}.json"))
    }

    fn scratch_dir(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("envelist-test-{name}-{unique}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn env_override_wins_over_documents() {
        // SAFETY: single-threaded test that restores the variable immediately.
        unsafe { std::env::set_var("ENVELIST_DATA_DIR", "C:/tmp/envelist-test") };
        assert_eq!(
            data_path_for(None),
            PathBuf::from("C:/tmp/envelist-test").join("envelist.json")
        );
        unsafe { std::env::remove_var("ENVELIST_DATA_DIR") };
    }

    #[test]
    fn path_precedence_is_env_then_preference_then_default() {
        let default = PathBuf::from("C:/Users/x/Documents/Envelist/envelist.json");
        let preferred = PathBuf::from("C:/Users/x/Dropbox/Envelist");
        let env = PathBuf::from("C:/tmp/envelist-portable");

        assert_eq!(resolve_data_path(None, None, default.clone()), default);
        assert_eq!(
            resolve_data_path(None, Some(Path::new("")), default.clone()),
            default
        );
        assert_eq!(
            resolve_data_path(None, Some(&preferred), default.clone()),
            preferred.join(DATABASE_FILE)
        );
        assert_eq!(
            resolve_data_path(Some(env.clone()), Some(&preferred), default),
            env.join(DATABASE_FILE)
        );
    }

    #[test]
    fn store_prefers_documents_then_falls_back() {
        let docs = PathBuf::from("C:/Users/x/Documents");
        let data = PathBuf::from("C:/Users/x/AppData/Roaming");
        assert_eq!(
            store_dir(Some(docs.clone()), Some(data.clone())),
            docs.join("Envelist")
        );
        assert_eq!(store_dir(None, Some(data.clone())), data.join("Envelist"));
        assert_eq!(store_dir(None, None), PathBuf::from(".").join("Envelist"));
    }

    #[test]
    fn missing_or_corrupt_store_loads_empty() {
        let dir = scratch_dir("load");
        let path = dir.join("envelist.json");

        assert!(load_document(&path).entries.is_empty());

        fs::write(&path, "{not json").unwrap();
        assert!(load_document(&path).entries.is_empty());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn tick_sets_done_and_undo_clears_it() {
        let path = scratch_path("tick");
        let mut store = store_at(&path);
        let id = store.add(Kind::Todo, "Buy oat milk").unwrap();

        store.tick(&id);
        let entry = find(&store, &id);
        assert!(entry.done);
        assert!(entry.done_at.is_some());
        assert!(entry.is_archived());

        store.untick(&id);
        let entry = find(&store, &id);
        assert!(!entry.done);
        assert!(entry.done_at.is_none());
        assert!(entry.is_open_todo());

        let _ = fs::remove_file(path);
    }

    #[test]
    fn notes_are_never_ticked_or_archived() {
        let path = scratch_path("note");
        let mut store = store_at(&path);
        let id = store.add(Kind::Note, "A thought").unwrap();

        store.tick(&id);
        let entry = find(&store, &id);
        assert!(!entry.done);
        assert!(!entry.is_open_todo());
        assert!(!entry.is_archived());

        let _ = fs::remove_file(path);
    }

    #[test]
    fn tags_cycle_and_round_trip_through_disk() {
        let path = scratch_path("tag");
        let mut store = store_at(&path);
        let id = store.add(Kind::Todo, "Tag me").unwrap();
        assert_eq!(find(&store, &id).tag, None);

        for expected in [Tag::Red, Tag::Yellow, Tag::Green, Tag::Blue] {
            assert_eq!(store.cycle_tag(&id), Some(expected));
            assert_eq!(find(&store, &id).tag, Some(expected));
        }
        assert_eq!(store.cycle_tag(&id), None);
        assert_eq!(find(&store, &id).tag, None);

        store.cycle_tag(&id);
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains(r#""tag": "red""#));
        let doc: Document = serde_json::from_str(&raw).unwrap();
        assert_eq!(doc.entries[0].tag, Some(Tag::Red));

        let _ = fs::remove_file(path);
    }

    #[test]
    fn documents_without_a_tag_still_load_and_stay_unchanged() {
        let raw = r#"{
            "version": 1,
            "entries": [{
                "id": "a",
                "text": "old entry",
                "kind": "note",
                "done": false,
                "created_at": "2026-01-01T00:00:00Z",
                "done_at": null
            }]
        }"#;
        let doc: Document = serde_json::from_str(raw).unwrap();
        assert_eq!(doc.entries[0].tag, None);

        let entry = Entry {
            tag: None,
            ..doc.entries[0].clone()
        };
        assert!(!serde_json::to_string(&entry).unwrap().contains("tag"));
    }

    #[test]
    fn blank_entries_are_rejected() {
        let path = scratch_path("blank");
        let mut store = store_at(&path);
        assert!(store.add(Kind::Todo, "   ").is_none());
        assert!(store.entries().is_empty());
        let _ = fs::remove_file(path);
    }

    #[test]
    fn mutations_round_trip_through_disk() {
        let path = scratch_path("roundtrip");
        let mut store = store_at(&path);
        let keep = store.add(Kind::Todo, "keep me").unwrap();
        let drop = store.add(Kind::Note, "drop me").unwrap();
        store.tick(&keep);
        store.remove(&drop);

        let reloaded = Store {
            doc: serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap(),
            path: path.clone(),
            last_error: None,
        };
        assert_eq!(reloaded.entries().len(), 1);
        assert_eq!(find(&reloaded, &keep).text, "keep me");
        assert!(find(&reloaded, &keep).done);

        let _ = fs::remove_file(path);
    }

    #[test]
    fn switching_to_an_empty_folder_copies_the_current_entries() {
        let old_dir = scratch_dir("switch-old");
        let new_dir = scratch_dir("switch-new");
        let old_path = old_dir.join(DATABASE_FILE);
        let new_path = new_dir.join(DATABASE_FILE);
        let mut store = store_at(&old_path);
        let id = store.add(Kind::Todo, "Take me along").unwrap();
        let old_raw = fs::read_to_string(&old_path).unwrap();

        assert_eq!(
            store.switch_to(new_path.clone()).unwrap(),
            SwitchOutcome::CreatedFromCurrent
        );
        assert_eq!(store.path(), new_path);
        assert_eq!(store.entries().len(), 1);
        assert_eq!(find(&store, &id).text, "Take me along");
        assert!(new_path.is_file());
        // The old database stays behind as a backup.
        assert_eq!(fs::read_to_string(&old_path).unwrap(), old_raw);

        store.add(Kind::Note, "Saved in the new folder").unwrap();
        let old_raw = fs::read_to_string(&old_path).unwrap();
        let new_raw = fs::read_to_string(&new_path).unwrap();
        assert!(!old_raw.contains("Saved in the new folder"));
        assert!(new_raw.contains("Saved in the new folder"));
        assert!(new_raw.contains("Take me along"));

        let _ = fs::remove_dir_all(old_dir);
        let _ = fs::remove_dir_all(new_dir);
    }

    #[test]
    fn switching_to_an_existing_database_opens_it_without_touching_either_file() {
        let old_dir = scratch_dir("switch-existing-old");
        let new_dir = scratch_dir("switch-existing-new");
        let old_path = old_dir.join(DATABASE_FILE);
        let new_path = new_dir.join(DATABASE_FILE);

        let mut existing = store_at(&new_path);
        let kept = existing
            .add(Kind::Note, "Already in the sync folder")
            .unwrap();
        let new_raw = fs::read_to_string(&new_path).unwrap();

        let mut store = store_at(&old_path);
        let local = store.add(Kind::Todo, "Only in the current file").unwrap();
        let old_raw = fs::read_to_string(&old_path).unwrap();

        assert_eq!(
            store.switch_to(new_path.clone()).unwrap(),
            SwitchOutcome::OpenedExisting
        );
        assert_eq!(store.path(), new_path);
        assert_eq!(store.entries().len(), 1);
        assert_eq!(find(&store, &kept).text, "Already in the sync folder");
        assert!(store.entries().iter().all(|entry| entry.id != local));
        assert_eq!(fs::read_to_string(&old_path).unwrap(), old_raw);
        assert_eq!(fs::read_to_string(&new_path).unwrap(), new_raw);

        assert_eq!(
            store.switch_to(new_path.clone()).unwrap(),
            SwitchOutcome::SameFile
        );
        let _ = fs::remove_dir_all(old_dir);
        let _ = fs::remove_dir_all(new_dir);
    }

    #[test]
    fn switching_never_overwrites_a_file_that_is_not_an_envelist_database() {
        for contents in [
            r#"{"hello": "world"}"#,
            r#"{"entries": "not a list"}"#,
            "{not json",
        ] {
            let old_dir = scratch_dir("switch-invalid-old");
            let new_dir = scratch_dir("switch-invalid-new");
            let old_path = old_dir.join(DATABASE_FILE);
            let new_path = new_dir.join(DATABASE_FILE);
            let mut store = store_at(&old_path);
            let id = store.add(Kind::Todo, "Still here").unwrap();
            fs::write(&new_path, contents).unwrap();

            let err = store.switch_to(new_path.clone()).unwrap_err();
            assert!(err.contains("cannot be used as the database"), "{err}");
            assert_eq!(store.path(), old_path);
            assert_eq!(store.entries().len(), 1);
            assert_eq!(find(&store, &id).text, "Still here");
            assert_eq!(fs::read_to_string(&new_path).unwrap(), contents);
            assert!(
                fs::read_to_string(&old_path)
                    .unwrap()
                    .contains("Still here")
            );

            let _ = fs::remove_dir_all(old_dir);
            let _ = fs::remove_dir_all(new_dir);
        }
    }

    #[test]
    fn a_failed_switch_keeps_the_current_database() {
        let old_dir = scratch_dir("switch-fail-old");
        let new_dir = scratch_dir("switch-fail-new");
        let old_path = old_dir.join(DATABASE_FILE);
        let blocker = new_dir.join("not-a-folder");
        fs::write(&blocker, "blocker").unwrap();
        let new_path = blocker.join(DATABASE_FILE);

        let mut store = store_at(&old_path);
        let id = store.add(Kind::Note, "Safe where it is").unwrap();
        let err = store.switch_to(new_path).unwrap_err();
        assert!(err.contains("the database is still at"), "{err}");
        assert_eq!(store.path(), old_path);
        assert_eq!(find(&store, &id).text, "Safe where it is");
        assert!(
            fs::read_to_string(&old_path)
                .unwrap()
                .contains("Safe where it is")
        );

        let _ = fs::remove_dir_all(old_dir);
        let _ = fs::remove_dir_all(new_dir);
    }

    #[test]
    fn load_at_reads_the_file_it_is_given() {
        let dir = scratch_dir("load-at");
        let path = dir.join("custom-name.json");
        let mut store = store_at(&path);
        let id = store.add(Kind::Note, "From a custom folder").unwrap();

        let reloaded = Store::load_at(path);
        assert_eq!(reloaded.entries().len(), 1);
        assert_eq!(find(&reloaded, &id).text, "From a custom folder");

        let _ = fs::remove_dir_all(dir);
    }
}
