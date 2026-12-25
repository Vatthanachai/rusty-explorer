//! File tags (Files' "Tags"): colored labels assigned to paths, persisted as JSON.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TagDef {
    pub id: u32,
    pub name: String,
    /// 0xRRGGBB
    pub color: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Tagged {
    /// Original-case path (keys are lower-cased for case-insensitive lookup).
    pub path: PathBuf,
    pub tags: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TagStore {
    pub defs: Vec<TagDef>,
    /// Key: lower-cased absolute path.
    pub items: BTreeMap<String, Tagged>,
    pub next_id: u32,
}

/// The built-in tags' names, English keys the app shows in the user's language, with the Turkish names they were stored under
/// before (a file written by an older version has those; [`TagStore::load`] renames them).
pub const BUILT_IN_NAMES: [(&str, &str); 7] =
    [("Red", "Kırmızı"), ("Orange", "Turuncu"), ("Yellow", "Sarı"), ("Green", "Yeşil"), ("Blue", "Mavi"), ("Purple", "Mor"), ("Gray", "Gri")];

impl Default for TagStore {
    fn default() -> Self {
        let colors = [0xFF453A, 0xFF9F0A, 0xFFD60A, 0x30D158, 0x0A84FF, 0xBF5AF2, 0x8E8E93];
        Self {
            defs: BUILT_IN_NAMES
                .iter()
                .zip(colors)
                .enumerate()
                .map(|(i, ((n, _), c))| TagDef { id: i as u32 + 1, name: n.to_string(), color: c })
                .collect(),
            items: BTreeMap::new(),
            next_id: BUILT_IN_NAMES.len() as u32 + 1,
        }
    }
}

fn key(p: &Path) -> String {
    let s = p.to_string_lossy().to_lowercase();
    if s.len() > 3 { s.trim_end_matches(['\\', '/']).to_string() } else { s }
}

/// What the keys of everything in and below `dir` begin with: its own key and the separator of its system, told by the path itself (a
/// Linux or Mac path begins with "/", and "\" may be in a name there). It was always "\", so on Linux no folder held a tagged item.
pub fn below(dir: &Path) -> String {
    let mut k = key(dir);
    let sep = if k.starts_with('/') { '/' } else { '\\' };
    if !k.ends_with(sep) {
        k.push(sep);
    }
    k
}

/// Whether `rest` (a key after what [`below`] gave) lies deeper than directly in that folder.
pub fn deeper(prefix: &str, rest: &str) -> bool {
    prefix.chars().next_back().is_some_and(|sep| rest.contains(sep))
}

impl TagStore {
    pub fn def(&self, id: u32) -> Option<&TagDef> {
        self.defs.iter().find(|d| d.id == id)
    }

    /// Creates a tag; returns its id.
    pub fn add(&mut self, name: &str, color: u32) -> u32 {
        let id = self.next_id.max(self.defs.iter().map(|d| d.id + 1).max().unwrap_or(1));
        self.next_id = id + 1;
        self.defs.push(TagDef { id, name: name.trim().to_string(), color });
        id
    }

    pub fn rename(&mut self, id: u32, name: &str) {
        if let Some(d) = self.defs.iter_mut().find(|d| d.id == id) {
            d.name = name.trim().to_string();
        }
    }

    pub fn recolor(&mut self, id: u32, color: u32) {
        if let Some(d) = self.defs.iter_mut().find(|d| d.id == id) {
            d.color = color;
        }
    }

    /// Deletes a tag and takes it off every item.
    pub fn remove(&mut self, id: u32) {
        self.defs.retain(|d| d.id != id);
        for v in self.items.values_mut() {
            v.tags.retain(|t| *t != id);
        }
        self.items.retain(|_, v| !v.tags.is_empty());
    }

    pub fn tags_of(&self, p: &Path) -> &[u32] {
        self.items.get(&key(p)).map(|v| v.tags.as_slice()).unwrap_or(&[])
    }

    pub fn has(&self, p: &Path, id: u32) -> bool {
        self.tags_of(p).contains(&id)
    }

    /// Color (`0xRRGGBB`) of the first defined tag assigned to `p`, if any.
    pub fn first_color(&self, p: &Path) -> Option<u32> {
        if self.items.is_empty() {
            return None;
        }
        self.tags_of(p).iter().find_map(|id| self.def(*id)).map(|d| d.color)
    }

    /// Adds `id` to all paths, or removes it from all when every path already has it.
    pub fn toggle(&mut self, paths: &[PathBuf], id: u32) {
        let all = !paths.is_empty() && paths.iter().all(|p| self.has(p, id));
        for p in paths {
            let k = key(p);
            let v = self.items.entry(k.clone()).or_insert_with(|| Tagged { path: p.clone(), tags: Vec::new() });
            if all {
                v.tags.retain(|t| *t != id);
            } else if !v.tags.contains(&id) {
                v.tags.push(id);
            }
            if v.tags.is_empty() {
                self.items.remove(&k);
            }
        }
    }

    /// The tagged items that lie directly in `dir` (not deeper), without looking at the others: for a list that wants to know what
    /// its tag column will show. `dir` in any letter case, with or without a trailing separator.
    pub fn tagged_in(&self, dir: &Path) -> impl Iterator<Item = &Tagged> + '_ {
        let prefix = below(dir);
        self.items.range(prefix.clone()..).map_while(move |(k, v)| k.strip_prefix(prefix.as_str()).map(|rest| (deeper(&prefix, rest), v))).filter(|(deep, _)| !deep).map(|(_, v)| v)
    }

    pub fn paths_with(&self, id: u32) -> Vec<PathBuf> {
        self.items.values().filter(|v| v.tags.contains(&id)).map(|v| v.path.clone()).collect()
    }

    /// Whether `p` itself or anything under it carries a tag (any letter case).
    pub fn holds(&self, p: &Path) -> bool {
        let k = key(p);
        let under = below(p);
        self.items.contains_key(&k) || self.items.range(under.clone()..).next().is_some_and(|(key, _)| key.starts_with(&under))
    }

    /// Forgets `paths` and everything tagged under them: items that were deleted. The caller makes sure they are gone (a folder on
    /// a drive that is only unplugged keeps its tags). Issue 1722: Home counted tagged items rustyfiles itself had deleted.
    pub fn forget(&mut self, paths: &[PathBuf]) {
        for p in paths {
            let k = key(p);
            let under = below(p);
            self.items.remove(&k);
            let inside: Vec<String> = self.items.range(under.clone()..).take_while(|(key, _)| key.starts_with(&under)).map(|(key, _)| key.clone()).collect();
            for key in inside {
                self.items.remove(&key);
            }
        }
    }

    /// Keep tags when a file is renamed/moved inside the app.
    pub fn moved(&mut self, from: &Path, to: &Path) {
        if let Some(mut v) = self.items.remove(&key(from)) {
            v.path = to.to_path_buf();
            self.items.insert(key(to), v);
        }
    }

    pub fn load(path: &Path) -> Self {
        let text = match crate::read_config(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Self::default(),
            Err(_) => {
                crate::backup_corrupt(path);
                return Self::default();
            }
        };
        match serde_json::from_str::<Self>(text.trim_start_matches('\u{feff}')) {
            Ok(mut store) => {
                store.english_built_in_names();
                store
            }
            Err(_) => {
                // Unreadable: keep it aside instead of letting the next save overwrite the
                // user's tags with an empty store.
                crate::backup_corrupt(path);
                Self::default()
            }
        }
    }

    /// A tag still called by a built-in tag's Turkish name gets its English key, which the app shows in the user's language (so
    /// a Turkish user still reads "Kırmızı"). Only the name changes: the items keep their tags, which they hold by id. A tag of
    /// the user's own with exactly that name was shown translated already, as the built-in one was.
    fn english_built_in_names(&mut self) {
        for d in &mut self.defs {
            if let Some((en, _)) = BUILT_IN_NAMES.iter().find(|(_, tr)| *tr == d.name) {
                d.name = en.to_string();
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        static LOCK: parking_lot::Mutex<u64> = parking_lot::Mutex::new(0);
        let mut n = LOCK.lock();
        *n += 1;
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension(format!("json.{}.{}.tmp", std::process::id(), *n));
        // never replace the real file with an empty one if serialization fails
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Linux and the Mac: the folder's own items, what is under it, and "\\" as a letter of a name.
    #[test]
    fn a_folder_of_a_path_with_slashes_holds_its_tagged_items() {
        let mut s = TagStore::default();
        let paths = ["/home/a/Work/a.txt", "/home/a/Work/b\\c.txt", "/home/a/Work/Sub/deep.txt", "/home/a/Workshop/d.txt", "/top.txt"].map(PathBuf::from);
        s.toggle(&paths, 1);
        let names = |dir: &str| -> Vec<String> { s.tagged_in(Path::new(dir)).map(|t| t.path.to_string_lossy().rsplit('/').next().unwrap().to_string()).collect() };
        assert_eq!(names("/home/a/Work"), ["a.txt", "b\\c.txt"]);
        assert_eq!(names("/home/a/Work/"), ["a.txt", "b\\c.txt"]);
        assert_eq!(names("/home/a/Work/Sub"), ["deep.txt"]);
        assert_eq!(names("/"), ["top.txt"]);
        assert!(s.holds(Path::new("/home/a")) && !s.holds(Path::new("/home/a/Wor")) && !s.holds(Path::new("/home/b")));
        s.forget(&[PathBuf::from("/home/a/Work")]);
        let left: Vec<PathBuf> = s.paths_with(1);
        assert_eq!(left, [PathBuf::from("/home/a/Workshop/d.txt"), PathBuf::from("/top.txt")]);
    }

    #[test]
    #[cfg_attr(not(windows), ignore = "Windows paths and APIs; a Unix test comes when the Mac port uses this")]
    fn a_deleted_folder_forgets_its_own_tag_and_those_under_it_only() {
        let mut t = TagStore::default();
        let paths = [r"C:\A", r"C:\A\b.txt", r"C:\A\sub\c.txt", r"C:\AB\d.txt", r"C:\X\e.txt"].map(PathBuf::from);
        t.toggle(&paths, 5);
        assert!(t.holds(Path::new(r"c:\a\SUB")) && t.holds(Path::new(r"C:\X")) && !t.holds(Path::new(r"C:\Y")) && !t.holds(Path::new(r"C:\A\sub\c")));
        t.forget(&[PathBuf::from(r"c:\a\")]);
        let mut left: Vec<String> = t.paths_with(5).iter().map(|p| p.to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, [r"C:\AB\d.txt", r"C:\X\e.txt"]);
    }

    #[test]

    #[cfg_attr(not(windows), ignore = "Windows paths and APIs; a Unix test comes when the Mac port uses this")]
    fn the_tagged_items_of_one_folder() {
        let mut s = TagStore::default();
        let p = |x: &str| PathBuf::from(x);
        s.toggle(&[p(r"C:\Work\a.txt"), p(r"C:\Work\Sub\deep.txt"), p(r"C:\Workshop\b.txt"), p(r"C:\work\Z.txt"), p(r"D:\Work\a.txt")], 1);
        s.toggle(&[p(r"C:\Work\a.txt")], 3);
        let names = |dir: &str| -> Vec<String> { s.tagged_in(Path::new(dir)).map(|t| t.path.file_name().unwrap().to_string_lossy().into_owned()).collect() };
        assert_eq!(names(r"C:\Work"), ["a.txt", "Z.txt"], "its own items, not a subfolder's and not a folder's whose name only begins the same");
        assert_eq!(names(r"c:\WORK\"), ["a.txt", "Z.txt"], "any letter case, a trailing separator");
        assert_eq!(s.tagged_in(Path::new(r"C:\Work")).next().unwrap().tags, [1, 3]);
        assert_eq!(names(r"C:\Work\Sub"), ["deep.txt"]);
        assert!(names(r"C:\Nothing").is_empty() && names(r"E:\").is_empty());
    }

    /// A file an older version wrote: the built-in tags have their Turkish names. They are read with their English keys, the
    /// items keep their tags, and a name of the user's own stays as it is.
    #[test]
    fn the_built_in_tags_turkish_names_are_read_as_their_english_keys() {
        let dir = std::env::temp_dir().join(format!("rf_tags_names_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tags.json");
        std::fs::write(
            &file,
            r#"{"defs":[{"id":1,"name":"Kırmızı","color":1},{"id":5,"name":"Mavi","color":2},{"id":8,"name":"Proje","color":3}],
               "items":{"c:\\a.txt":{"path":"C:\\a.txt","tags":[1,8]}},"next_id":9}"#,
        )
        .unwrap();
        let s = TagStore::load(&file);
        let names: Vec<&str> = s.defs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Red", "Blue", "Proje"]);
        assert_eq!(s.tags_of(Path::new(r"C:\a.txt")), [1, 8]);
        assert_eq!(s.next_id, 9);
        let _ = std::fs::remove_dir_all(&dir);
        // a new store starts with the English keys
        assert_eq!(TagStore::default().defs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Red", "Orange", "Yellow", "Green", "Blue", "Purple", "Gray"]);
    }

    #[test]
    fn toggle_and_query() {
        let mut s = TagStore::default();
        let a = PathBuf::from(r"C:\A.txt");
        let b = PathBuf::from(r"C:\b.txt");
        s.toggle(&[a.clone()], 1);
        assert!(s.has(Path::new(r"c:\a.TXT"), 1));
        s.toggle(&[a.clone(), b.clone()], 1); // b lacks it → add to both
        assert!(s.has(&b, 1));
        s.toggle(&[a.clone(), b.clone()], 1); // all have → remove
        assert!(!s.has(&a, 1) && !s.has(&b, 1));
        assert!(s.items.is_empty());
        s.toggle(&[a.clone()], 2);
        s.moved(&a, Path::new(r"C:\x.txt"));
        assert_eq!(s.paths_with(2), vec![PathBuf::from(r"C:\x.txt")]);
        let json = serde_json::to_string(&s).unwrap();
        let back: TagStore = serde_json::from_str(&json).unwrap();
        assert_eq!(back.defs.len(), 7);
    }

    #[test]
    fn folder_first_color_and_trailing_slash() {
        let mut s = TagStore::default();
        let folder = PathBuf::from(r"C:\Work\Sub");
        assert_eq!(s.first_color(&folder), None);

        s.toggle(&[folder.clone()], 3);
        assert_eq!(s.first_color(&folder), Some(0xFFD60A));
        assert_eq!(s.first_color(Path::new(r"c:\work\sub\")), Some(0xFFD60A));

        s.toggle(&[folder.clone()], 5);
        assert_eq!(s.first_color(&folder), Some(0xFFD60A));

        s.toggle(&[folder.clone()], 3);
        assert_eq!(s.first_color(&folder), Some(0x0A84FF));
    }
}
