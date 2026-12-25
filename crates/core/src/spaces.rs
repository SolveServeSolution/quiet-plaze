//! Workspaces (工作区): each a name and some of the top-level folders, in an order of its own, with the
//! tabs and the sidebar its window was left with (`spaces.json`, this computer's). They are views over
//! the one list of open folders (`top_folders`, `folders.json`): a folder may be in several, and
//! nothing inside a folder says which. See docs/design/spaces.md.
//!
//! A lone workspace holds every folder, whatever its list says, so a computer that never makes a
//! second one works as it did without them. With several, every open folder is in at least one.

use crate::vfs::PathExt as _;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Space {
    pub id: String,
    /// Empty: the first one, not named yet (the app calls it 个人 in the language shown).
    #[serde(default)]
    pub name: String,
    /// Its badge's colour (an index the app's palette takes); none, the palette's by its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u8>,
    /// Its top-level folders' keys, in its sidebar's order. A key no open folder has is passed over
    /// and kept: the folder may come back (撤销, a disk plugged in again).
    #[serde(default)]
    pub folders: Vec<String>,
    /// Its window's tabs and split panes, and its sidebar's folders, as the app writes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tabs: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_tree: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct List {
    v: u32,
    /// The one the main window shows (the last in front), and those with a window of their own at 退出.
    active: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    open: Vec<String>,
    spaces: Vec<Space>,
}

pub struct Spaces {
    /// None: nothing remembered (a test run, a phone, the web but for a server's own site: `follow`).
    file: Option<PathBuf>,
    list: List,
}

const VERSION: u32 = 1;

impl Spaces {
    /// `spaces.json` beside `folders.json`, or where `QUIET_MD_SPACES` says. A run on a library or a
    /// folder list of its own (`QUIET_MD_HOME`, `QUIET_MD_FOLDERS`) remembers none without it.
    fn file() -> Option<PathBuf> {
        if cfg!(target_family = "wasm") { return Some(Self::web_file()).filter(|f| f.fs_exists()) }
        if cfg!(mobile) { return None }
        if let Some(f) = std::env::var_os("QUIET_MD_SPACES") { return Some(PathBuf::from(f)) }
        if std::env::var_os("QUIET_MD_HOME").is_some() || std::env::var_os("QUIET_MD_FOLDERS").is_some() { return None }
        Some(crate::app_dirs::data_local()?.join("quiet-md").join("spaces.json"))
    }

    /// The browser's, there once a server's own site has written it (`follow`): with the settings, which it keeps.
    fn web_file() -> PathBuf { crate::app_settings::settings_dir().join("spaces.json") }

    /// One, holding everything, remembered nowhere.
    pub fn transient() -> Self { Self::read(None, &[], None, None) }

    /// As last left, over the open folders `folders`. The first time: one, with the window's `tabs`
    /// and `sidebar_tree` as builds before kept them (`Settings`).
    pub fn load(folders: &[String], tabs: Option<Value>, sidebar_tree: Option<Value>) -> Self { Self::read(Self::file(), folders, tabs, sidebar_tree) }

    fn read(file: Option<PathBuf>, folders: &[String], tabs: Option<Value>, sidebar_tree: Option<Value>) -> Self {
        let there = file.as_ref().is_some_and(|f| f.fs_exists());
        let read = file.as_ref().filter(|_| there).and_then(|f| serde_json::from_slice::<List>(&crate::vfs::read(f).ok()?).ok()).filter(|l| l.v == VERSION && !l.spaces.is_empty());
        let Some(list) = read else {
            let first = Space { id: new_id(), tabs, sidebar_tree, ..Default::default() };
            // One that is there but doesn't read (damaged, or a newer build's) is left as it is: nothing is written this run.
            return Spaces { file: file.filter(|_| !there), list: List { v: VERSION, active: first.id.clone(), open: vec![], spaces: vec![first] } };
        };
        let mut s = Spaces { file, list };
        if s.get(&s.list.active).is_none() { s.list.active = s.list.spaces[0].id.clone(); }
        s.adopt(folders);
        s
    }

    pub fn save(&self) -> Result<()> {
        let Some(path) = &self.file else { return Ok(()) };
        if let Some(dir) = path.parent() { crate::vfs::create_dir_all(dir)?; }
        crate::disk::write_atomic(path, &serde_json::to_vec_pretty(&self.list)?)
    }

    /// Whether they are remembered: only then does the app offer them.
    pub fn kept(&self) -> bool { self.file.is_some() }
    pub fn all(&self) -> &[Space] { &self.list.spaces }
    pub fn get(&self, id: &str) -> Option<&Space> { self.list.spaces.iter().find(|s| s.id == id) }
    fn get_mut(&mut self, id: &str) -> Option<&mut Space> { self.list.spaces.iter_mut().find(|s| s.id == id) }
    fn lone(&self) -> bool { self.list.spaces.len() == 1 }

    pub fn active(&self) -> &str { &self.list.active }
    pub fn set_active(&mut self, id: &str) { if self.get(id).is_some() { self.list.active = id.into(); } }
    /// Workspace `id` had a window as Quiet quit.
    pub fn note_open(&mut self, id: &str) { if self.get(id).is_some() && !self.list.open.iter().any(|o| o == id) { self.list.open.push(id.into()); } }
    pub fn any_open(&self) -> bool { !self.list.open.is_empty() }
    /// Those with one at the last 退出 besides the one in front, to open again; asked once.
    pub fn take_open(&mut self) -> Vec<String> { let open = std::mem::take(&mut self.list.open); open.into_iter().filter(|o| *o != self.list.active && self.get(o).is_some()).collect() }

    /// The folders workspace `id` shows; None: every one open (a lone workspace).
    pub fn folders(&self, id: &str) -> Option<&[String]> {
        if self.lone() { return None }
        Some(self.get(id).map_or(&[], |s| &s.folders))
    }
    /// The workspace to show something of folder `key` in: the one in front if it holds it, else the first that does.
    pub fn holding(&self, key: &str) -> Option<&str> {
        let holds = |s: &&Space| self.lone() || s.folders.iter().any(|k| k == key);
        self.get(self.active()).filter(holds).or_else(|| self.list.spaces.iter().find(holds)).map(|s| s.id.as_str())
    }

    /// Those of `folders` in no workspace go to the one in front (added by the command line, or while Quiet was closed).
    pub fn adopt(&mut self, folders: &[String]) {
        if self.lone() { return }
        let new = self.unheld(folders);
        let id = self.list.active.clone();
        if let Some(s) = self.get_mut(&id) { s.folders.extend(new); }
    }
    /// Those of `folders` no workspace lists.
    fn unheld(&self, folders: &[String]) -> Vec<String> { folders.iter().filter(|k| !self.list.spaces.iter().any(|s| s.folders.contains(k))).cloned().collect() }

    /// A new one, last; `open`: every open folder, which were the first one's while it was alone. Its id.
    pub fn add(&mut self, name: &str, color: Option<u8>, folders: Vec<String>, open: &[String]) -> String {
        if self.lone() { self.list.spaces[0].folders = open.to_vec(); }
        let id = new_id();
        self.list.spaces.push(Space { id: id.clone(), name: name.into(), color, folders, ..Default::default() });
        id
    }
    pub fn rename(&mut self, id: &str, name: &str, color: Option<u8>) { if let Some(s) = self.get_mut(id) { (s.name, s.color) = (name.into(), color); } }
    /// Folder `key` into workspace `id`, last; false when it is there already.
    pub fn attach(&mut self, id: &str, key: &str) -> bool {
        if self.lone() { return false }
        let Some(s) = self.get_mut(id).filter(|s| !s.folders.iter().any(|k| k == key)) else { return false };
        s.folders.push(key.into());
        true
    }
    /// Folder `key` out of workspace `id`; true when no other holds it (it leaves Quiet).
    pub fn detach(&mut self, id: &str, key: &str) -> bool {
        if self.lone() { return true }
        if let Some(s) = self.get_mut(id) { s.folders.retain(|k| k != key); }
        self.holding(key).is_none()
    }
    /// The folders of workspace `id` in the order of `keys`.
    pub fn arrange(&mut self, id: &str, keys: &[String]) {
        if let Some(s) = self.get_mut(id) { s.folders.sort_by_key(|k| keys.iter().position(|x| x == k).unwrap_or(keys.len())); }
    }
    /// Workspace `id` gone; the last one stays. Those of `open` it alone held, which leave Quiet with it.
    pub fn remove(&mut self, id: &str, open: &[String]) -> Vec<String> {
        if self.lone() || self.get(id).is_none() { return vec![] }
        self.list.spaces.retain(|s| s.id != id);
        self.list.open.retain(|o| o != id);
        if self.list.active == id { self.list.active = self.list.spaces[0].id.clone(); }
        self.unheld(open)
    }
    /// What `remove` would answer, nothing changed.
    pub fn only_in(&self, id: &str, open: &[String]) -> Vec<String> {
        if self.lone() { return vec![] }
        open.iter().filter(|k| self.list.spaces.iter().filter(|s| s.folders.contains(k)).all(|s| s.id == id)).cloned().collect()
    }
    /// On the site of a server of one's own (cloud-teams.md) the workspaces are that server's: each of `shared`
    /// (its id there, name and folders), and 个人 with the folders of `open` in none of them: first when `personal`
    /// (the owner makes folders of their own), else last and only when there are any. The order, tabs and sidebar each had stay.
    fn following(&self, shared: &[(String, String, Vec<String>)], personal: bool, open: &[String]) -> List {
        let had = &self.list.spaces;
        let fill = |s: &mut Space, now: Vec<String>| { s.folders.retain(|k| now.contains(k)); let new: Vec<String> = now.into_iter().filter(|k| !s.folders.contains(k)).collect(); s.folders.extend(new); };
        let rest: Vec<String> = open.iter().filter(|k| !shared.iter().any(|x| x.2.contains(k))).cloned().collect();
        let own = (personal || !rest.is_empty() || shared.is_empty()).then(|| {
            let mut own = had.iter().find(|s| s.name.is_empty()).cloned().unwrap_or_else(|| Space { id: new_id(), ..Default::default() });
            fill(&mut own, rest);
            own
        });
        let (first, last) = if personal { (own, None) } else { (None, own) };
        let mut spaces: Vec<Space> = first.into_iter().collect();
        for (id, name, folders) in shared {
            let mut s = had.iter().find(|s| s.id == *id).cloned().unwrap_or_else(|| Space { id: id.clone(), color: Some(spaces.len() as u8), ..Default::default() });
            s.name = name.clone();
            fill(&mut s, folders.clone());
            spaces.push(s);
        }
        spaces.extend(last);
        let active = spaces.iter().find(|s| s.id == self.list.active).unwrap_or(&spaces[0]).id.clone();
        List { v: VERSION, active, open: vec![], spaces }
    }
    /// Whether `follow` with these would change nothing.
    pub fn follows(&self, shared: &[(String, String, Vec<String>)], personal: bool, open: &[String]) -> bool { self.kept() && self.following(shared, personal, open) == self.list }
    /// The workspaces are the server's from here on, remembered in this browser.
    pub fn follow(&mut self, shared: &[(String, String, Vec<String>)], personal: bool, open: &[String]) {
        self.list = self.following(shared, personal, open);
        if cfg!(target_family = "wasm") { self.file = Some(Self::web_file()); }
    }
    /// The window's tabs or sidebar of workspace `id` written down; false when nothing changed.
    pub fn keep(&mut self, id: &str, f: impl FnOnce(&mut Space)) -> bool {
        let Some(s) = self.get_mut(id) else { return false };
        let was = (s.tabs.clone(), s.sidebar_tree.clone());
        f(s);
        was != (s.tabs.clone(), s.sidebar_tree.clone())
    }
}

fn new_id() -> String { uuid::Uuid::new_v4().to_string() }

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn keys(s: &[&str]) -> Vec<String> { s.iter().map(|k| k.to_string()).collect() }
    fn at(dir: &crate::vfs::TestDir, open: &[&str]) -> Spaces { Spaces::read(Some(dir.join("spaces.json")), &keys(open), Some(json!("tabs")), Some(json!("tree"))) }

    #[test]
    fn first_launch_takes_the_window_as_it_was_and_holds_everything() {
        let dir = crate::vfs::TestDir::new("quiet-spaces");
        let s = at(&dir, &["a", "b"]);
        assert_eq!(s.all().len(), 1);
        assert_eq!((s.all()[0].tabs.clone(), s.all()[0].sidebar_tree.clone()), (Some(json!("tabs")), Some(json!("tree"))));
        // every folder, those added later too
        assert_eq!(s.folders(s.active()), None);
        assert_eq!(s.holding("later"), Some(s.active()));
        assert!(!dir.join("spaces.json").fs_exists(), "nothing is written until something changes");
    }

    #[test]
    fn a_second_one_splits_the_folders_and_comes_back_as_left() {
        let dir = crate::vfs::TestDir::new("quiet-spaces");
        let mut s = at(&dir, &["a", "b"]);
        let first = s.active().to_string();
        let work = s.add("Work", Some(3), keys(&["b"]), &keys(&["a", "b"]));
        assert_eq!(s.folders(&first), Some(&keys(&["a", "b"])[..]));
        assert_eq!(s.folders(&work), Some(&keys(&["b"])[..]));
        assert!(s.keep(&work, |w| w.tabs = Some(json!([1]))) && !s.keep(&work, |w| w.tabs = Some(json!([1]))));
        s.set_active(&work);
        s.save().unwrap();
        // "c" was added by another program meanwhile: it goes to the one in front, and only there
        let s = at(&dir, &["a", "b", "c"]);
        assert_eq!((s.active(), s.get(&work).unwrap().tabs.clone()), (work.as_str(), Some(json!([1]))));
        assert_eq!(s.folders(&work), Some(&keys(&["b", "c"])[..]));
        assert_eq!(s.folders(&first), Some(&keys(&["a", "b"])[..]));
        assert_eq!((s.holding("b"), s.holding("a"), s.holding("x")), (Some(work.as_str()), Some(first.as_str()), None));
    }

    #[test]
    fn a_folder_leaves_with_the_last_workspace_holding_it() {
        let mut s = Spaces::transient();
        let first = s.active().to_string();
        assert!(s.detach(&first, "a"), "a lone one's folder leaves Quiet");
        let work = s.add("Work", None, keys(&["b", "c"]), &keys(&["a", "b"]));
        assert!(!s.detach(&first, "b") && s.detach(&first, "a"));
        assert!(s.attach(&first, "b") && !s.attach(&first, "b"));
        s.arrange(&work, &keys(&["c", "b"]));
        assert_eq!(s.folders(&work), Some(&keys(&["c", "b"])[..]));
        let open = keys(&["b", "c"]);
        s.set_active(&work);
        assert_eq!(s.only_in(&work, &open), keys(&["c"]));
        assert_eq!(s.remove(&work, &open), keys(&["c"]));
        assert_eq!(s.active(), first);
        // the last one stays
        assert!(s.remove(&first, &open).is_empty() && s.all().len() == 1);
    }

    #[test]
    fn a_servers_own_site_shows_the_servers_workspaces() {
        let dir = crate::vfs::TestDir::new("quiet-spaces");
        let team = |folders: &[&str]| ("w_team".to_string(), "Team".to_string(), keys(folders));
        let (open, ids) = (keys(&["a", "b", "c"]), |s: &Spaces| s.all().iter().map(|x| x.id.clone()).collect::<Vec<_>>());
        // the owner: their own folders apart from the shared ones, and in front
        let mut s = at(&dir, &["a", "b", "c"]);
        let own = s.active().to_string();
        s.follow(&[team(&["b"])], true, &open);
        assert!(s.follows(&[team(&["b"])], true, &open) && !s.follows(&[team(&["b", "c"])], true, &open));
        assert_eq!((ids(&s), s.active()), (vec![own.clone(), "w_team".into()], own.as_str()));
        assert_eq!((s.folders(&own), s.folders("w_team")), (Some(&keys(&["a", "c"])[..]), Some(&keys(&["b"])[..])));
        // tabs and the order made here outlast a change there; a folder shared leaves 个人
        s.set_active("w_team");
        s.keep("w_team", |w| w.tabs = Some(json!([1])));
        s.follow(&[team(&["c", "b"])], true, &open);
        assert_eq!((s.folders("w_team"), s.folders(&own)), (Some(&keys(&["b", "c"])[..]), Some(&keys(&["a"])[..])));
        assert_eq!((s.active(), s.get("w_team").unwrap().tabs.clone()), ("w_team", Some(json!([1]))));
        // no longer shared: back to the one of their own, all of it
        s.follow(&[], true, &open);
        assert_eq!((ids(&s), s.active(), s.folders(&own)), (vec![own.clone()], own.as_str(), None));
        // a member has no folders of their own, and so no 个人, until one is shared no more and its copy is left
        let mut m = at(&dir, &["b"]);
        m.follow(&[team(&["b"])], false, &keys(&["b"]));
        assert_eq!((ids(&m), m.active()), (vec!["w_team".to_string()], "w_team"));
        m.follow(&[team(&[])], false, &keys(&["b"]));
        assert_eq!((m.all().len(), m.all()[1].folders.clone(), m.active()), (2, keys(&["b"]), "w_team"));
        // it comes after the server's, one of which is in front to begin with
        assert_eq!(ids(&m)[0], "w_team");
        let mut n = at(&dir, &["b"]);
        n.follow(&[team(&[])], false, &[]);
        assert_eq!((ids(&n), n.active()), (vec!["w_team".to_string()], "w_team"));
    }

    #[test]
    fn a_file_that_does_not_read_is_left_alone() {
        let dir = crate::vfs::TestDir::new("quiet-spaces");
        for text in ["not json", r#"{"v":2,"active":"x","spaces":[{"id":"x"}]}"#] {
            crate::vfs::write(dir.join("spaces.json"), text).unwrap();
            let mut s = at(&dir, &["a"]);
            assert!(!s.kept());
            s.add("Work", None, vec![], &keys(&["a"]));
            s.save().unwrap();
            assert_eq!(crate::vfs::read(dir.join("spaces.json")).unwrap(), text.as_bytes());
        }
    }
}
