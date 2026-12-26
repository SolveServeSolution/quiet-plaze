//! The top-level folders from the library session's side: adding (the open panel, a drop, Open With),
//! removing, renaming and following them, and answering their rows (`folder_tops::Act`); the
//! feature draws them (`folder_tops`), `local_folders` picks folders. The workspaces they are
//! grouped in too, from the window's side (`crate::spaces` draws them).
use crate::app::{Workspace, Win}; use crate::shell::{RowMenu, View};
use crate::quick_note::Frame;
use crate::sidebar_tree::footer::FootAct;
use crate::spaces::{Act as SpaceAct, Ask, Edit, Menu as SpaceMenu, Pick, Row, SLOT, chip_count};
use crate::l10n::tr;
use crate::ui::ToastKind;
use fdl_core::top_folders::{AddError, RenameError};
use fdl_core::shown::Survey;
use gpui::*;
use std::path::PathBuf;
use std::rc::Rc;
use crate::local_folders::pick;

/// The dialog for a library that couldn't be made at `at` (#660).
pub(crate) fn library_failed(at: PathBuf, err: &anyhow::Error) -> crate::app::Confirm {
    let denied = err.chain().any(|e| e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied));
    crate::app::Confirm::LibraryFailed { at, why: crate::l10n::diagnostic(&format!("{err:#}")), denied }
}

/// Folder `key` left Quiet: its sync stops, the cloud's copy as it is.
pub(crate) fn stop_sync(key: &str, cx: &mut App) {
    if !crate::platform::web_client() && cx.try_global::<crate::cloud::Cloud>().is_some() && crate::cloud::Cloud::folder(key, cx).is_some_and(|f| f.library.is_some()) { crate::cloud::Cloud::set_folder(key, false, cx) }
}

/// The main window on workspace `space`, if one is open (not the window being updated).
fn main_on(space: &str, cx: &mut App) -> Option<Win> {
    crate::app::workspaces(cx).into_iter().find(|w| w.update(cx, |w, _, _| w.frame == Frame::Main && w.store.space() == space).unwrap_or(false))
}

/// After the first window at launch: the workspaces that had one of their own at the last 退出, each a
/// step down and right. shortcut: a window's own size and place aren't kept, add them to `Space` if asked for.
pub(crate) fn reopen(cx: &mut App) {
    let store = cx.global::<crate::shared_store::SharedStore>().clone();
    if !store.with_spaces(|s| s.any_open()) { return }
    let Ok(open) = store.change_spaces(|s| s.take_open()) else { return };
    let from = crate::quick_note::main_window_bounds(cx).1;
    for (i, id) in open.into_iter().enumerate() { crate::open_space_window(id, Some(stepped(from, i + 1)), cx); }
}

fn stepped(b: Bounds<Pixels>, n: usize) -> Bounds<Pixels> { b + point(px(28.), px(28.)) * n as f32 }

impl Workspace {
    /// 添加文件夹…: pick folders and add them to the sidebar where they are.
    pub fn open_folder_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.row_menu = None;
        if self.still_loading(cx) { return }
        // The web has no folders to pick: 新建文件夹, named in a dialog (`crate::cloud::web::new_folder`).
        if cfg!(target_family = "wasm") { return self.new_folder_dialog(window, cx) }
        let paths = pick(cx);
        cx.spawn_in(window, async move |this, cx| {
            let Some(paths) = paths.await else { return };
            let _ = this.update_in(cx, |w, window, cx| w.add_folders(&paths, window, cx));
        })
        .detach();
    }

    /// #660's 选择其他位置…: the library goes in the folder picked (in a `Quiet Notes` of its own there
    /// unless that folder is empty or a library already), gets the guides and is used from now on
    /// (`remember_dir`). Refused there too, the dialog says so again.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn pick_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = crate::devtools::take_pick();
        let prompt = picked.is_none().then(|| cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some(tr("在这里创建文档库", "Create Library Here").into()), extensions: None }));
        let chinese = crate::prefs::prefs().lang() == crate::l10n::Lang::Zh;
        cx.spawn_in(window, async move |this, cx| {
            let picked = match prompt { Some(p) => p.await.ok().and_then(Result::ok).flatten(), None => picked };
            let Some(dir) = picked.and_then(|d| d.into_iter().next()) else { return };
            let empty = std::fs::read_dir(&dir).map(|mut r| r.next().is_none()).unwrap_or(false);
            let lib = if empty || crate::store::Store::is_library(&dir) || dir.file_name().is_some_and(|n| n == crate::store::DEFAULT_NAME) { dir } else { dir.join(crate::store::DEFAULT_NAME) };
            let at = lib.clone();
            let made = cx.background_spawn(async move { crate::guides::initialize(&at, chinese).and_then(|_| crate::store::Store::remember_dir(at)) }).await;
            let _ = this.update_in(cx, |w, window, cx| match made {
                Ok(()) => w.add_folders(&[lib], window, cx),
                Err(err) => { w.confirm = Some(library_failed(lib, &err)); cx.notify(); }
            });
        })
        .detach();
    }
    #[cfg(target_family = "wasm")]
    pub(crate) fn pick_library(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    /// The web's 新建文件夹: its name asked for in the confirmation dialog (↩ makes it, Esc cancels).
    fn new_folder_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| crate::design::Input::new(if crate::platform::own_site() { tr("合集名称", "Collection name") } else { tr("文件夹名称", "Folder name") }, window, cx));
        cx.subscribe_in(&field, window, |w, _, ev: &crate::input::TextFieldEvent, window, cx| match ev {
            crate::input::TextFieldEvent::Submit => w.confirm_ok(window, cx),
            crate::input::TextFieldEvent::Cancel => w.dismiss_confirm(cx),
            _ => {}
        }).detach();
        self.confirm = Some(crate::app::Confirm::NewFolder(field));
        cx.notify();
    }

    /// The dialog's 新建: a folder in the cloud, or of this browser when signed out (the web only).
    pub(crate) fn make_top_folder(&mut self, name: &str) {
        #[cfg(target_family = "wasm")]
        crate::cloud::web::new_folder(name);
        #[cfg(not(target_family = "wasm"))]
        let _ = name;
    }

    /// Add `dirs` as top-level folders; the sidebar shows the last one. A folder
    /// added for the first time is looked at first, off the main thread: a very
    /// big one is added only once the user says so (`Confirm::AddFolder`).
    pub(crate) fn add_folders(&mut self, dirs: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        // A disk's top, the home folder or a system folder is refused before it is looked through (it would be asked about as a very big one).
        let mut refused = None;
        let dirs: Vec<PathBuf> = dirs.iter().filter(|d| match self.store.check_folder(d) { Err(e @ (AddError::TooBroad | AddError::System)) => { refused = Some(e); false } _ => true }).cloned().collect();
        if let Some(e) = refused { self.add_failed(e, cx); }
        let task = cx.background_executor().spawn(async move {
            dirs.into_iter().map(|d| { let s = if d.join(fdl_core::library_paths::INTERNAL).exists() { Survey::Plain } else { fdl_core::shown::survey(&d) }; (d, s) }).collect::<Vec<_>>()
        });
        cx.spawn_in(window, async move |this, cx| {
            let looked = task.await;
            let _ = this.update_in(cx, |w, window, cx| {
                let (plain, ask): (Vec<_>, Vec<_>) = looked.into_iter().partition(|(_, s)| *s == Survey::Plain);
                w.add_folders_now(&plain.into_iter().map(|(d, _)| d).collect::<Vec<_>>(), window, cx);
                if !ask.is_empty() { w.confirm = Some(crate::app::Confirm::AddFolder(ask)); cx.notify(); }
            });
        }).detach();
    }

    /// 添加 in `Confirm::AddFolder`: the first folder asked about is added, then the next is asked about.
    pub(crate) fn add_asked_folder(&mut self, mut ask: Vec<(PathBuf, Survey)>, window: &mut Window, cx: &mut Context<Self>) {
        if ask.is_empty() { return }
        let (dir, _) = ask.remove(0);
        self.add_folders_now(&[dir], window, cx);
        if !ask.is_empty() { self.confirm = Some(crate::app::Confirm::AddFolder(ask)); }
    }

    fn add_folders_now(&mut self, dirs: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        for d in dirs {
            match self.store.add_folder(d) {
                Ok(key) => {
                    self.folder_added(&key, window, cx);
                    // 打开 is not 导入: say that nothing was copied.
                    let msg = crate::localized_format!("已原位打开「{}」", "Opened “{}” in place", self.folder_name(&key));
                    self.show_toast(&msg, cx);
                }
                Err(e) => self.add_failed(e, cx),
            }
        }
    }

    /// A cloud folder being downloaded into `dir` (`Cloud::download`): added as it is, without
    /// the look-through (it is new and empty) or 已原位打开 (nothing was opened in place).
    pub(crate) fn add_download_folder(&mut self, dir: &std::path::Path, window: &mut Window, cx: &mut Context<Self>) {
        match self.store.add_folder(dir) {
            Ok(key) => self.folder_added(&key, window, cx),
            Err(e) => self.add_failed(e, cx),
        }
    }

    fn folder_added(&mut self, key: &str, _window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar.update(cx, |s, _| s.folded_tops.remove(key));
        if self.store.set_active_top(key) { cx.defer(crate::app::settings::top_switched); }
        // Listed off the main thread, as a big library is at launch (`loading`): here at
        // once when quick, else every window takes it in when done (`Workspace::loaded`).
        if let Some(entries) = crate::app::loading::begin_added(&mut self.store, key, cx) {
            self.entries.set(entries);
            self.sort(cx);
        }
        self.show_store_warnings_from(&self.store.take_warnings(), cx);
        cx.notify();
    }

    /// A folder that is already open: shown there instead, in this workspace too when it was only in another.
    fn add_failed(&mut self, e: AddError, cx: &mut Context<Self>) {
        match e {
            AddError::Open(key) => { if self.store.attach_folder(&key) { self.tops_changed(cx); } self.sidebar.update(cx, |s, _| s.folded_tops.remove(&key)); cx.notify(); }
            AddError::TooBroad => self.show_toast_kind(ToastKind::Error, tr("请分别添加文稿、桌面等文件夹", "Add Documents, Desktop and other folders one at a time"), cx),
            AddError::System => self.show_toast_kind(ToastKind::Error, tr("请添加存放笔记的文件夹", "Add the folder your notes are in"), cx),
            AddError::Other(e) => self.show_toast_with(crate::design::Toast::new(ToastKind::Error, tr("添加文件夹失败", "Adding the folder failed")).description(crate::l10n::diagnostic(&e)), cx),
        }
    }

    /// What this window shows from top-level folder `key` closes, the open document saved
    /// first; false while that save waits (`then` runs once it is done).
    fn leave_folder(&mut self, key: &str, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> bool {
        let inside = |w: &Self, id: &Option<String>| id.as_deref().is_some_and(|id| w.store.top_of(id).as_deref() == Some(key));
        if inside(self, &self.current) {
            if !self.save_before(cx, then) { return false; }
            self.current = None;
            self.editor = None;
            self.editor_sub = None;
            if self.view == View::Doc { self.view = View::Default; }
        }
        if inside(self, &self.folder_current) {
            self.folder_current = None;
            if self.view == View::Folder { self.view = View::Default; }
        }
        cx.notify();
        true
    }

    /// 从侧栏移除: the top-level folder leaves the sidebar; its folder stays as it is. One in another
    /// workspace too leaves this one alone (`SharedStore::remove_folder`).
    pub(crate) fn remove_folder(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let retry = key.to_string();
        if !self.leave_folder(key, cx, move |w, window, cx| w.remove_folder(&retry, window, cx)) { return; }
        let _ = window;
        // The windows that lose it too save what they show from it first, or it stays: this workspace's
        // (a page's own window goes on in the folder's other workspace, `left_tops`).
        let (space, elsewhere) = (self.store.space(), self.store.held_elsewhere(key));
        for peer in Self::other_workspaces(cx) {
            if !peer.update(cx, |w, cx| w.store.space() != space || (elsewhere && w.frame != crate::quick_note::Frame::Main) || w.leave_folder(key, cx, |_, _, _| {})) { return }
        }
        match self.store.remove_folder(key) {
            // Its sync goes with it, the cloud's copy as it is: the link left behind kept the cloud folder off
            // 云端的其他文件夹 (synced here already), and the folder added again went up as a second one (#613).
            Ok(()) => if !elsewhere { stop_sync(key, cx) },
            Err(e) => self.show_toast_kind(ToastKind::Error, &crate::l10n::diagnostic(&e.to_string()), cx),
        }
        self.tops_changed(cx);
    }

    /// 从云端删除 on a phone: only once everything in the folder is up (the cloud's copy is the one
    /// kept 30 days); otherwise it syncs now and a toast says to wait.
    pub(crate) fn remove_from_cloud(&mut self, key: &str, cx: &mut Context<Self>) {
        let synced = crate::cloud::Cloud::folder(key, cx).is_some_and(|f| matches!(f.state, fdl_core::remote::cloud::status::SyncState::Synced { .. }));
        if crate::cloud::sync_first() && !synced {
            crate::cloud::Cloud::sync_now(Some(key), cx);
            self.show_toast_kind(ToastKind::Error, tr("这个文件夹还有改动没同步完，等同步好了再删除", "This folder still has changes to sync; remove it once they’re up"), cx);
            return;
        }
        crate::cloud::Cloud::remove_from_cloud(key, cx);
    }

    /// A phone's folder whose library was just removed from the cloud: out of the sidebar, and its
    /// copy here deleted (only inside the app's own documents, where the phone keeps the cloud's).
    pub(crate) fn drop_removed_folder(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dir) = self.store.top_keys_dirs().into_iter().find(|(k, _)| k == key).map(|(_, d)| d) else { return };
        let retry = key.to_string();
        if !self.leave_folder(key, cx, move |w, window, cx| w.drop_removed_folder(&retry, window, cx)) { return; }
        let _ = window;
        if let Err(e) = self.store.remove_folder(key) { self.show_toast_kind(ToastKind::Error, &crate::l10n::diagnostic(&e.to_string()), cx); return; }
        if let Some(docs) = dirs::document_dir() && dir.starts_with(&docs) && dir != docs {
            cx.background_spawn(async move { let _ = std::fs::remove_dir_all(&dir); }).detach();
        }
        cx.defer(crate::app::settings::top_switched);
        self.entries.set(self.store.list());
        self.trash = self.store.list_trash();
        self.sort(cx);
        cx.notify();
    }

    /// The rows again after top-level folders came or went outside this window.
    fn folders_relisted(&mut self, entries: crate::shared_store::Rows, cx: &mut Context<Self>) {
        self.entries.set(self.store.mine(entries));
        self.trash = self.store.list_trash();
        self.sort(cx);
        cx.notify();
    }

    /// 重命名 a top-level folder: its folder on disk takes `name` (2.11). The open
    /// document is saved first; ids stay, so it stays open. That is one rename
    /// of one folder, made here: nothing inside is rewritten, and the library
    /// must not be reached at the old path meanwhile. Its rows take the name
    /// at once (paths inside are as they were); listing it again is left to
    /// the background. On failure the name stays as it was, a toast says why
    /// and the row is back in its field with what was typed.
    pub(crate) fn rename_folder_top(&mut self, key: &str, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (k, n) = (key.to_string(), name.to_string());
        if !self.save_before(cx, move |w, window, cx| w.rename_folder_top(&k, &n, window, cx)) { return; }
        self.flush_view_state();
        // Queued moves and renames name pages by id, but are written under the folder's path.
        self.settle_tree_writes(cx);
        for peer in Self::other_workspaces(cx) { peer.update(cx, |w, cx| w.settle_tree_writes(cx)); }
        match self.store.rename_folder_top(key, name) {
            Ok(path) => {
                // A synced folder syncs on at its new place (its threads watched the old one).
                crate::cloud::Cloud::moved(key, &path, cx);
                self.top_renamed(key, cx);
                // Every window shows the top-level folder by its new name.
                let me = window.window_handle().window_id();
                for h in cx.windows().into_iter().filter(|w| w.window_id() != me).filter_map(|w| crate::app::Win::of(w, cx)).collect::<Vec<_>>().into_iter() {
                    let _ = h.update(cx, |ws, _, cx| ws.top_renamed(key, cx));
                }
            }
            Err(e) => {
                let msg = match e {
                    RenameError::Taken(n) => crate::localized_format!("已经有一个叫「{}」的文件夹", "There is already a folder named “{}”", n),
                    RenameError::Empty => tr("请输入文件夹名", "Enter a folder name").to_string(),
                    RenameError::Denied => tr("改名需要这个文件夹的写入权限", "Renaming needs write access to this folder").to_string(),
                    RenameError::Unavailable | RenameError::Fixed => tr("这个文件夹的名字是固定的", "This folder's name is fixed").to_string(),
                    RenameError::Other(e) => crate::localized_format!("文件夹改名失败：{}", "Renaming the folder failed: {}", crate::l10n::diagnostic(&e)),
                };
                self.show_toast_kind(ToastKind::Error, &msg, cx);
                let row = crate::shared_store::top_row(key);
                if self.rename.is_none() && self.entries.iter().any(|e| e.id == row) {
                    self.start_rename(&row, window, cx);
                    if let Some(field) = self.rename.as_ref().map(|r| r.field.clone()) { field.update(cx, |f, cx| { f.set_text(name, cx); f.select_all_text(cx); }); }
                }
            }
        }
        cx.notify();
    }

    /// Top-level folder `key` has a new name on disk: its row says so now.
    /// Top-level folders taken off the sidebar or put back with a folder of another (deleted
    /// through the one holding them, 撤销): every window's rows again; one showing a page or
    /// folder of a top-level folder no longer open leaves it.
    pub(crate) fn tops_changed(&mut self, cx: &mut Context<Self>) {
        self.left_tops(cx);
        for peer in Self::other_workspaces(cx) { peer.update(cx, |w, cx| w.left_tops(cx)); }
        cx.defer(crate::app::settings::top_switched);
    }

    pub(crate) fn left_tops(&mut self, cx: &mut Context<Self>) {
        // a page's own window goes on in another workspace that holds the page's folder
        if self.frame != crate::quick_note::Frame::Main && let Some(id) = self.current.as_deref().or(self.folder_current.as_deref())
            && let Some(k) = self.store.top_of(id).filter(|k| !self.store.holds(k)) && let Some(s) = self.store.space_holding(&k) { self.store.set_space(&s); }
        let gone = |w: &Self, id: &Option<String>| id.as_deref().is_some_and(|id| w.store.top_of(id).is_none_or(|k| !w.store.holds(&k)));
        if gone(self, &self.current) { self.current = None; self.editor = None; self.editor_sub = None; self.unsaved = false; self.save_task = None; if self.view == View::Doc { self.view = View::Default; } }
        if gone(self, &self.folder_current) { self.folder_current = None; if self.view == View::Folder { self.view = View::Default; } }
        self.entries.set(self.store.listed_rows());
        self.trash = self.store.list_trash();
        self.sort(cx);
        cx.notify();
    }

    /// Top-level folders whose own folder was renamed or moved through the one holding them
    /// (`SharedStore::follow`): every window shows them by their new name.
    pub(crate) fn tops_moved(&mut self, cx: &mut Context<Self>) {
        for k in self.store.take_moved() {
            self.top_renamed(&k, cx);
            for peer in Self::other_workspaces(cx) { peer.update(cx, |w, cx| w.top_renamed(&k, cx)); }
        }
    }

    pub(crate) fn top_renamed(&mut self, key: &str, cx: &mut Context<Self>) {
        let row = crate::shared_store::top_row(key);
        if let Some(name) = self.store.top_folders().into_iter().find(|r| r.0 == key).map(|r| r.1) && let Some(e) = self.entries.edit().iter_mut().find(|e| e.id == row) {
            e.meta.folder = Some(name.clone());
            e.title = name;
        }
        self.sort(cx);
        if !self.store.file_task_busy() && !self.store.loading() { self.relist(vec![key.to_string()], cx); }
        cx.notify();
    }

    /// The "…" menu of a top-level folder's row (two or more top-level folders).
    pub(crate) fn top_row_menu(&self, key: &str, m: RowMenu, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let open = self.store.top_folders().into_iter().find(|r| r.0 == key);
        let (name, path, missing) = open.map(|r| (r.1, r.2, r.3.is_some())).unwrap_or_default();
        // from its page's header "…": 批量管理 over that page, as its header's own button did
        let page = m.from.as_deref() == Some(crate::folder_page::header::TB_MORE);
        let sub = crate::app::session::row_sort_sub();
        // cloud sync: on, off (the files stay), or the cloud's copy removed (asked first)
        let mut cloud = vec![];
        if let Some(synced) = cx.try_global::<crate::cloud::Cloud>().map(|_| crate::cloud::Cloud::folder(key, cx).is_some()) {
            use crate::cloud::ui::Act;
            let row = |id: &'static str, glyph: &'static str, label: &'static str| crate::design::MenuItem::new(id).icon(glyph).label(label);
            let (k, n) = (key.to_string(), name.clone());
            let on = crate::cloud::ui::act::on();
            let s = crate::cloud::Cloud::status(cx);
            // a company's collection: who opens it, for those who manage it; deleting it is the owner's and the admins'
            let shared = s.folders.iter().find(|f| f.key == key).and_then(|f| f.library.as_deref()).and_then(|l| s.collections.iter().find(|c| c.id == l));
            let remove = s.role().manages();
            if let Some(c) = shared.filter(|c| c.level == fdl_core::remote::cloud::api::Level::Manage) {
                cloud.push(row("rr-access", "user", tr("谁能打开…", "Who Can Open It…")).on_click(crate::cloud::ui::send(&on, Act::ShowAccess(c.id.clone()))));
            }
            if synced && !remove {
                if !crate::cloud::sync_first() { cloud.push(row("rr-sync-off", "cloud-slash", tr("停止同步（本机文件保留）", "Stop syncing (files stay on this computer)")).on_click(crate::cloud::ui::send(&on, Act::Toggle(k, false)))) }
            } else if synced && crate::cloud::sync_first() {
                // A phone keeps every folder of the account: removing one removes it from the cloud, for every device.
                cloud.push(row("rr-sync-remove", "bin", tr("从云端删除…", "Remove from the cloud…")).destructive(true).on_click(crate::cloud::ui::send(&on, Act::RemoveFromCloud(k, n))));
            } else if synced {
                cloud.push(row("rr-sync-off", "cloud-slash", tr("停止同步（本机文件保留）", "Stop syncing (files stay on this computer)")).on_click(crate::cloud::ui::send(&on, Act::Toggle(k.clone(), false))));
                cloud.push(row("rr-sync-remove", "bin", tr("从云端删除…", "Remove from the cloud…")).destructive(true).on_click(crate::cloud::ui::send(&on, Act::RemoveFromCloud(k, n))));
            } else {
                cloud.push(row("rr-sync-on", "cloud", tr("同步到云端", "Sync to the cloud")).on_click(crate::cloud::ui::send(&on, Act::Toggle(k, true))));
            }
        }
        // on a server's own site the name is the collection's; on a computer, the folder's here
        let level = cx.try_global::<crate::cloud::Cloud>().and_then(|_| crate::cloud::Cloud::folder(key, cx)?.library.clone()).map_or(fdl_core::remote::cloud::api::Level::Manage, |l| crate::cloud::Cloud::status(cx).level(&l));
        let shown = crate::folder_tops::Menu {
            key: key.to_string(), id: m.id.clone(), name, path, missing, create: m.from.is_none(), page,
            // 全部折叠 (#760): anything open inside it
            open_inside: self.entries.iter().any(|e| e.top == key && e.id != m.id && self.sidebar.read(cx).expanded.contains(&e.id)),
            history: crate::app::versions::folder_history_offered(key, cx),
            can_rename: self.store.can_rename_folder_top(key) && !(crate::platform::own_site() && level < fdl_core::remote::cloud::api::Level::Manage), keeps_name: self.store.folder_top_keeps_name(key),
            icon: level >= fdl_core::remote::cloud::api::Level::Manage,
            sort_row: (!page && !missing).then(|| self.folder_sort_row("rr-sort", crate::l10n::text("排序"), m.sub, sub.clone(), cx)),
            copy: if missing { vec![] } else { crate::copy_path::items(&m.id, false, self.closes_row_menu(cx)) },
            lock: crate::lock_ui::lock_row("rr-lock", &m.id, &self.store, self.window),
            cloud,
            spaces: self.store.keeps_spaces(), elsewhere: self.store.held_elsewhere(key),
            rule: !missing && cx.try_global::<crate::cloud::Cloud>().is_some(),
            held: crate::cloud::sync_first() && cx.try_global::<crate::cloud::Cloud>().is_some_and(|_| crate::cloud::Cloud::folder(key, cx).is_some()),
            pos: m.pos, corner: m.corner,
        };
        let mut out = vec![crate::folder_tops::menu(shown, self.sort_sub_shut(sub.clone(), cx), &self.tops_to(cx))];
        out.extend(self.folder_sort_sub(&m.id, m.sub && !missing, sub, cx));
        out
    }

    /// The sidebar with no top-level folder open (`folder_tops::empty_sidebar`).
    pub(crate) fn empty_sidebar(&self, cx: &mut Context<Self>) -> Div {
        let cloud = crate::cloud::sync_first().then(|| {
            // None anywhere (the account answered, nothing in the cloud either): make the first one here.
            let s = crate::cloud::Cloud::status(cx);
            if s.usage.is_some() && s.elsewhere.is_empty() { tr("新建一个文件夹开始写。它会同步到云端，在电脑上的 Quiet 里也能打开。", "Make a folder to start writing. It syncs to the cloud, and opens in Quiet on your computer too.") }
            else { tr("你的文件夹会自动同步到这台设备，到了就出现在这里。", "Your folders sync to this device by themselves and show up here once they arrive.") }
        });
        crate::folder_tops::empty_sidebar(cloud, crate::cloud::ui::shared::waiting(crate::cloud::Cloud::status(cx)), &self.tops_to(cx))
    }

    /// The main area with no top-level folder open (`folder_tops::empty_main`).
    pub(crate) fn empty_main(&self, cx: &mut Context<Self>) -> Div { crate::folder_tops::empty_main(crate::cloud::ui::shared::waiting(crate::cloud::Cloud::status(cx)), &self.tops_to(cx)) }

    /// Where the top-level folders' rows ask (`folder_tops::Act`).
    fn tops_to(&self, cx: &Context<Self>) -> crate::folder_tops::OnAct {
        let ws = cx.entity().downgrade();
        Rc::new(move |a, window, cx| { let _ = ws.update(cx, |w, cx| w.tops_act(a, window, cx)); })
    }

    /// What a top-level folder's row asked.
    fn tops_act(&mut self, a: crate::folder_tops::Act, window: &mut Window, cx: &mut Context<Self>) {
        use crate::folder_tops::Act;
        let close = |w: &mut Self| w.row_menu = None;
        match a {
            Act::Close => { close(self); cx.notify(); }
            Act::Retry(k) => {
                close(self);
                self.store.retry_folder(&k);
                self.entries.set(self.store.list());
                self.sort(cx);
                cx.notify();
            }
            Act::NewDoc(doc) => { close(self); let md = self.quick_markdown(Some(&doc)); self.create_doc(md, Some(doc), window, cx); }
            Act::NewFolder(f) => { close(self); self.new_folder(Some(f), window, cx); }
            Act::Batch { row, top } => {
                close(self);
                self.folder_page.update(cx, |p, _| p.view_menu = false);
                let page = top.is_none();
                window.focus(&self.focus, cx);
                self.batch.update(cx, |b, _| { b.tree_focus = !page; (b.ids, b.top) = (Some(Default::default()), top); });
                if !page { self.sidebar.update(cx, |s, _| { s.cursor = Some(row.clone()); s.expanded.insert(row); }); }
                cx.notify();
            }
            Act::CollapseAll { key, row } => {
                close(self);
                let inside: Vec<String> = self.entries.iter().filter(|e| e.top == key && e.id != row).map(|e| e.id.clone()).collect();
                for id in inside { self.sidebar.update(cx, |s, _| s.expanded.remove(&id)); }
                cx.notify();
            }
            Act::Open(id, crate::shell::OpenIn::Window) => { self.open_in(&id, crate::shell::OpenIn::Window, window, cx); }
            Act::Open(id, how) => { close(self); self.open_in(&id, how, window, cx); }
            Act::Comments(id) => self.open_comments_page(Some(id), window, cx),
            Act::Assets(k) => self.open_assets_page(k, window, cx),
            Act::History(k) => { close(self); self.folder_history(&k, window, cx) }
            Act::Rename(id) => { close(self); self.start_rename(&id, window, cx); }
            Act::Icon(k) => {
                close(self);
                let view = cx.new(|cx| crate::folder_tops::icon::Picker::new(k.clone(), self.folder_name(&k), self.store.top_icon(&k), self.dialog_focus.handle.clone(), window, cx));
                self.icon_pick = Some(self.layer_on(view, |w| &mut w.icon_pick, Self::icon_ask, window, cx));
                cx.notify();
            }
            Act::Reveal(path) => { close(self); cx.reveal_path(&path); cx.notify(); }
            Act::Zip(dir) => { close(self); cx.notify(); crate::folder_zip::export(&self.store, dir, window, cx) }
            Act::Spaces(k) => {
                if let Some(m) = self.row_menu.take() { self.space_menu = Some(crate::spaces::Menu { folder: Some(k), pos: m.pos, corner: m.corner }); }
                cx.notify();
            }
            Act::Remove(k, _) if self.store.held_elsewhere(&k) => { close(self); self.remove_folder(&k, window, cx) }
            Act::Remove(k, name) => {
                close(self);
                self.confirm = Some(crate::app::Confirm::RemoveFolder(k, name));
                cx.notify();
            }
            Act::AddFolder => self.open_folder_dialog(window, cx),
            Act::CloudNewFolder => { self.sidebar_open = false; crate::cloud::ui::mobile::new_folder(cx); }
        }
    }

    fn icon_ask(&mut self, a: &crate::folder_tops::icon::Ask, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let crate::folder_tops::icon::Ask::Set { key, icon } = a else { return };
        if let Err(e) = self.store.set_top_icon(key, icon.as_deref()) {
            let msg = crate::lock_ui::message(&e).unwrap_or_else(|| crate::l10n::diagnostic(&format!("{e:#}")));
            return self.show_toast_kind(ToastKind::Error, &msg, cx);
        }
        self.icon_changed(key, cx);
        for peer in Self::other_workspaces(cx) { peer.update(cx, |w, cx| w.icon_changed(key, cx)); }
    }

    /// Top-level folder `key` has another icon: its row says so now.
    fn icon_changed(&mut self, key: &str, cx: &mut Context<Self>) {
        let (row, icon) = (crate::shared_store::top_row(key), self.store.top_icon(key));
        if let Some(e) = self.entries.edit().iter_mut().find(|e| e.id == row) { e.icon = icon; }
        cx.notify();
    }

    /// What the top of the tree is called where nothing names a top-level folder: the
    /// one top-level folder's folder name, else the top-level folder in front's.
    pub(crate) fn front_top_name(&self) -> String {
        let tops = self.store.top_folders();
        let key = if tops.len() == 1 { Some(tops[0].0.clone()) } else { self.store.active_top() };
        key.and_then(|k| tops.into_iter().find(|r| r.0 == k)).map(|r| r.1).unwrap_or_else(|| tr("我的文档", "My documents").to_string())
    }

    /// What top-level folder `key` is called: its folder's name.
    pub(crate) fn folder_name(&self, key: &str) -> String {
        self.store.top_folders().into_iter().find(|r| r.0 == key).map(|r| r.1).unwrap_or_default()
    }


    // Workspaces: going to another in place or in a window of its own, making, changing and deleting
    // them, and showing a page in the one its folder is in.

    fn space_rows(&self) -> Vec<Row> { let here = self.store.space(); self.store.spaces().iter().map(|s| Row::of(s, &here)).collect() }

    /// The workspace this window shows.
    fn space_row(&self) -> Row { let s = self.store.session(); Row::of(&s, &s.id) }

    /// The sidebar's top row: that one, or on a server's own site the server's (none on one that only its key opens).
    pub(crate) fn top_space(&self, cx: &App) -> Option<Row> {
        if crate::platform::own_site() { return crate::cloud::Cloud::status(cx).server.as_ref()?.info.as_ref()?.workspace.clone().map(Row::server) }
        self.store.keeps_spaces().then(|| self.space_row())
    }

    pub(crate) fn spaces_to(&self, cx: &Context<Self>) -> crate::spaces::OnAct {
        let ws = cx.entity().downgrade();
        Rc::new(move |a, window, cx| { let _ = ws.update(cx, |w, cx| w.spaces_act(a, window, cx)); })
    }

    pub(crate) fn render_space_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let m = self.space_menu.as_ref()?;
        if crate::platform::own_site() { return Some(crate::spaces::server_menu(m, &self.spaces_to(cx))) }
        let mut rows = self.space_rows();
        if let Some(f) = &m.folder {
            let spaces = self.store.spaces();
            let lone = spaces.len() == 1;
            for (r, s) in rows.iter_mut().zip(&spaces) { r.holds = lone || s.folders.contains(f); }
            let n = rows.iter().filter(|r| r.holds).count();
            for r in &mut rows { r.only = r.holds && n == 1; }
        }
        // A server's shared one not opened here yet is listed too (by name, as `open_shared` finds it).
        let status = crate::cloud::Cloud::status(cx);
        let shared: Vec<_> = if m.folder.is_some() { vec![] } else { status.workspaces.iter().filter(|w| !rows.iter().any(|r| r.name == w.name)).map(|w| (w.id.clone(), w.name.clone())).collect() };
        Some(crate::spaces::menu(m, &rows, &shared, &self.spaces_to(cx)))
    }

    /// 切换工作区: the menu under the sidebar's row, or by the window's corner with the sidebar shut.
    pub(crate) fn open_space_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.space_menu.take().is_some() || self.top_space(cx).is_none() || self.layer_open(window) { return cx.notify() }
        crate::design::menu::set_viewport(window);
        let row = self.more_bounds.borrow().get(SLOT).copied().filter(|_| self.sidebar_open && !self.sidebar_auto_hidden && !self.focus_mode.on());
        let (pos, corner) = crate::design::hang(row.unwrap_or(Bounds::new(point(px(14.), px(44.)), size(px(0.), px(0.)))), crate::design::Align::Start, None);
        self.space_menu = Some(SpaceMenu { folder: None, pos, corner });
        cx.notify();
    }

    /// 上一个 / 下一个工作区, round.
    pub(crate) fn step_space(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.layer_open(window) { return }
        let (all, here) = (self.store.spaces(), self.store.space());
        let Some(i) = all.iter().position(|s| s.id == here) else { return };
        let to = all[(i + if on { 1 } else { all.len() - 1 }) % all.len()].id.clone();
        self.switch_space(&to, window, cx);
    }

    pub(crate) fn spaces_act(&mut self, a: SpaceAct, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        match a {
            SpaceAct::Toggle => self.open_space_menu(window, cx),
            SpaceAct::Close => self.space_menu = None,
            SpaceAct::Go(id) => { self.space_menu = None; self.switch_space(&id, window, cx) }
            SpaceAct::Window(id) => { self.space_menu = None; self.show_space_window(id, window, cx) }
            SpaceAct::Shared(id) => { self.space_menu = None; crate::cloud::ui::act::act(crate::cloud::ui::Act::OpenShared(id), window, cx) }
            SpaceAct::Settings => { self.space_menu = None; self.foot_act(FootAct::MenuSettings, cx) }
            SpaceAct::SignOut => { self.space_menu = None; self.foot_act(FootAct::SignOut, cx) }
            SpaceAct::New(folder) => self.edit_space(None, folder, window, cx),
            SpaceAct::Edit => { let at = self.space_row(); self.edit_space(Some(at), None, window, cx) }
            // out of the one shown here: what is open from it is saved and closed first
            SpaceAct::Hold { space, folder } if space == self.store.space() && self.store.holds(&folder) => self.remove_folder(&folder, window, cx),
            SpaceAct::Hold { space, folder } => {
                let r = self.store.change_spaces(|s| if !s.attach(&space, &folder) { s.detach(&space, &folder); });
                self.spaces_said(r, cx);
                self.tops_changed(cx);
            }
        }
    }

    fn spaces_said<R>(&mut self, r: anyhow::Result<R>, cx: &mut Context<Self>) -> Option<R> {
        r.map_err(|e| self.show_toast_kind(crate::ui::ToastKind::Error, &crate::l10n::diagnostic(&format!("{e:#}")), cx)).ok()
    }

    /// The dialog: a new one (`folder` picked), or `of` changed.
    fn edit_space(&mut self, of: Option<Row>, folder: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.space_menu = None;
        if !self.store.keeps_spaces() || self.still_loading(cx) { return }
        let spaces = self.store.spaces();
        let folders = (of.is_none() || spaces.len() > 1).then(|| self.store.whole().top_folders().into_iter().map(|(key, name, ..)| {
            let on = match &of { Some(_) => self.store.holds(&key), None => folder.as_ref() == Some(&key) };
            Pick { only: of.is_some() && on && !self.store.held_elsewhere(&key), key, name, on }
        }).collect());
        let color = of.as_ref().map_or_else(|| spaces.len() % chip_count(), |r| r.color);
        let keys = self.dialog_focus.handle.clone();
        let removable = of.is_some() && spaces.len() > 1;
        let view = cx.new(|cx| Edit::new(of, color, folders, removable, keys, window, cx));
        self.space_edit = Some(self.layer_on(view, |w| &mut w.space_edit, Self::space_ask, window, cx));
        cx.notify();
    }

    /// A workspace shared on a server of one's own (cloud-teams.md) as one here by its name, made the first
    /// time: its folders on this computer join it, the others come down into it.
    pub(crate) fn open_shared(&mut self, name: String, here: Vec<String>, missing: Vec<(String, String)>, window: &mut Window, cx: &mut Context<Self>) {
        if self.still_loading(cx) { return }
        if self.store.keeps_spaces() {
            let again = (name.clone(), here.clone(), missing.clone());
            if !self.save_before(cx, move |w, window, cx| w.open_shared(again.0, again.1, again.2, window, cx)) { return }
            let (spaces, open) = (self.store.spaces(), self.store.open_keys());
            let r = self.store.change_spaces(|s| match spaces.iter().find(|x| x.name == name) {
                Some(x) => { for k in &here { s.attach(&x.id, k); } x.id.clone() }
                None => s.add(&name, Some((spaces.len() % chip_count()) as u8), here.clone(), &open),
            });
            let Some(id) = self.spaces_said(r, cx) else { return };
            self.tops_changed(cx);
            self.switch_space(&id, window, cx);
        }
        for (lib, name) in missing { let into = crate::cloud::default_place(&name, cx); crate::cloud::Cloud::download(&lib, into, cx) }
    }

    /// What the dialog asks.
    fn space_ask(&mut self, a: &Ask, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            Ask::Close => {}
            Ask::Delete(id) => {
                let open = self.store.open_keys();
                let n = self.store.with_spaces(|s| s.only_in(id, &open).len());
                self.confirm = Some(crate::app::Confirm::DeleteWorkspace(id.clone(), self.space_row().name, n));
            }
            Ask::Save { id: None, name, color, folders } => {
                let open = self.store.open_keys();
                let r = self.store.change_spaces(|s| s.add(name, Some(*color), folders.clone(), &open));
                if let Some(id) = self.spaces_said(r, cx) { self.switch_space(&id, window, cx) }
            }
            Ask::Save { id: Some(id), name, color, folders } => {
                let r = self.store.change_spaces(|s| { s.rename(id, name, Some(*color)); if s.all().len() > 1 { for k in folders { s.attach(id, k); } } });
                self.spaces_said(r, cx);
                if self.store.spaces().len() > 1 {
                    for (key, ..) in self.store.top_folders().into_iter().filter(|t| !folders.contains(&t.0)) { self.remove_folder(&key, window, cx); }
                    self.tops_changed(cx);
                }
                // the other windows' menus and rows by the new name
                for peer in Self::other_workspaces(cx) { peer.update(cx, |_, cx| cx.notify()); }
            }
        }
        cx.notify();
    }

    /// 删除工作区, the one shown here: this window goes to another first; the folders no other holds leave Quiet, their files as they are.
    pub(crate) fn delete_space(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let again = id.to_string();
        if !self.save_before(cx, move |w, window, cx| w.delete_space(&again, window, cx)) { return }
        // One no window shows yet, else the first.
        let others: Vec<String> = self.store.spaces().into_iter().map(|s| s.id).filter(|s| s != id).collect();
        let Some(to) = others.iter().find(|s| main_on(s, cx).is_none()).or(others.first()).cloned() else { return };
        // A page's own window on it saves what it shows; one that can't keeps the workspace.
        for peer in Self::other_workspaces(cx) { if !peer.update(cx, |w, cx| w.store.space() != id || w.save_before(cx, |_, _, _| {})) { return } }
        self.leave_space(window, cx);
        let open = self.store.open_keys();
        let r = self.store.change_spaces(|s| s.remove(id, &open));
        let Some(gone) = self.spaces_said(r, cx) else { return self.show_space(None, window, cx) };
        for key in &gone {
            if let Err(e) = self.store.whole().remove_folder(key) { self.show_toast_kind(crate::ui::ToastKind::Error, &crate::l10n::diagnostic(&e.to_string()), cx); }
            if self.store.top_path(key).is_none() { stop_sync(key, cx) }
        }
        for peer in Self::other_workspaces(cx) { peer.update(cx, |w, cx| { if w.store.space() == id { w.store.set_space(&to); } w.left_tops(cx) }); }
        // every other one has its window: this one is not needed
        if let Some(w) = main_on(&to, cx) {
            let _ = w.update(cx, |_, window, cx| crate::local_files::bring_forward(window, cx));
            self.tabs.window_closed = true;
            return window.remove_window()
        }
        self.show_space(Some(&to), window, cx);
    }

    /// Workspace `id` in this window: what it shows is saved and written down with the one it leaves,
    /// then the other comes back as it was left. Open in another main window, that one comes forward;
    /// a page's own window opens one.
    pub(crate) fn switch_space(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.store.space() == id || self.still_loading(cx) { return }
        if self.frame != Frame::Main || main_on(id, cx).is_some() { return self.show_space_window(id.into(), window, cx) }
        let to = id.to_string();
        if !self.save_before(cx, move |w, window, cx| w.switch_space(&to, window, cx)) { return }
        self.save_tabs();
        self.save_place(cx);
        self.leave_space(window, cx);
        self.show_space(Some(id), window, cx);
    }

    /// Every page and menu here goes, saved before (`save_before`).
    fn leave_space(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_tree_writes(cx);
        self.close_menus();
        (self.space_menu, self.crumb_menu, self.account_menu, self.rename, self.confirm) = (None, None, None, None, None);
        self.shut_create_menu(cx);
        if self.search_open { self.close_search(window, cx); }
        self.batch.update(cx, |b, _| b.ids = None);
        let mut shown = self.tabs.close();
        shown.extend(self.current.clone());
        let blank = Box::new(crate::tabs::TabState::new(None, cx));
        drop(self.install(blank, cx));
        self.tabs = Default::default();
        for id in shown { if self.document_peers(&id, window, cx).is_empty() { self.store.forget_loaded(&id); } }
        (self.view, self.place_seen, self.notes.folder) = (View::Default, None, None);
        self.file_history = Default::default();
    }

    /// Workspace `to` (none: the one it is on) in this window, as its window was left.
    fn show_space(&mut self, to: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = to { self.store.set_space(id); self.store.space_in_front(); }
        self.entries.set(self.store.listed_rows());
        self.trash = vec![];
        self.sort(cx);
        self.sidebar.update(cx, |s, _| { s.expanded.clear(); s.folded_tops.clear(); (s.folded, s.cursor) = (Default::default(), None); });
        let tree = self.restore_tree(cx);
        // a new one's folders start unfolded
        if !tree { let tops: Vec<String> = self.store.top_folders().iter().map(|t| crate::shared_store::top_row(&t.0)).collect(); self.sidebar.update(cx, |s, _| s.expanded.extend(tops)); }
        self.open_as_left(tree, window, cx);
        self.focus_page(window, cx);
        cx.defer(crate::app::settings::top_switched);
        cx.notify();
    }

    /// Workspace `id` in a window of its own: the one it has, else a new one a step down and right of this.
    fn show_space_window(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.frame == Frame::Main && self.store.space() == id { return }
        let at = stepped(window.bounds(), 1);
        cx.defer(move |cx| match main_on(&id, cx) {
            Some(w) => { let _ = w.update(cx, |_, window, cx| crate::local_files::bring_forward(window, cx)); }
            None => crate::open_space_window(id, Some(at), cx),
        });
    }

    /// Something in top-level folder `key` is asked for here: when only another workspace holds it, `f`
    /// runs in the main window showing that one (this window goes to it when none does) and true comes
    /// back. A page's own window looks through that workspace from then on.
    pub(crate) fn in_its_space(&mut self, key: Option<String>, window: &mut Window, cx: &mut Context<Self>, f: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> bool {
        let Some(space) = key.filter(|k| !self.store.holds(k)).and_then(|k| self.store.space_holding(&k)).filter(|s| *s != self.store.space()) else { return false };
        if self.frame != Frame::Main {
            self.store.set_space(&space);
            self.entries.set(self.store.listed_rows());
            self.sort(cx);
            return false
        }
        if let Some(w) = main_on(&space, cx) {
            cx.defer(move |cx| { let _ = w.update(cx, |w, window, cx| { crate::local_files::bring_forward(window, cx); f(w, window, cx) }); });
            return true
        }
        self.switch_space(&space, window, cx);
        // (not there when the page here couldn't be saved: its dialog asks first)
        if self.store.space() == space { f(self, window, cx) }
        true
    }
}

/// The sidebar follows `folders.json`: a top-level folder another program (`quiet folders
/// add` / `remove`) put on the list or took off it comes into every window or leaves it
/// within a couple of seconds, as if added or removed here. The list is read off the main
/// thread; a test run's fixed list (`QUIET_MD_HOME`) follows nothing.
pub(crate) fn follow_folder_list(cx: &mut App) {
    if cfg!(target_family = "wasm") && !fdl_core::top_folders::web_listed() { return }
    // #497: read when the system says its folder changed (`disk_watch`); where it can't say, every
    // couple of seconds as before. A look put off (a write on its way) is retried as soon.
    let mut watch = crate::disk_watch::Watch::default();
    let mut retry = false;
    cx.spawn(async move |cx| loop {
        if let Some(dir) = fdl_core::top_folders::TopFolders::list_file().parent() { watch.follow(vec![crate::disk_watch::Target { path: dir.to_path_buf(), deep: false }]); }
        watch.wait((retry || !watch.covers()).then_some(std::time::Duration::from_secs(2)), cx.background_executor()).await;
        retry = false;
        let Some(now) = cx.background_executor().spawn(async { fdl_core::top_folders::TopFolders::listed_now() }).await else { continue };
        cx.update(|cx| {
            let _s = crate::devtools::span("folders-json");
            let mut store = cx.global::<crate::shared_store::SharedStore>().clone();
            if store.file_task_busy() || store.loading() { retry = true; return }
            let (added, removed) = store.changed_elsewhere(&now);
            if added.is_empty() && removed.is_empty() { return }
            let windows: Vec<crate::app::Win> = crate::app::workspaces(cx).into_iter().collect();
            crate::logging::write(&format!("folders.json changed elsewhere: {} added, {} removed", added.len(), removed.len()));
            // Added first: taking one off writes the list, which must still hold them.
            let added = store.adopt_folders(added);
            let mut gone = false;
            for k in &removed {
                // Every window lets go of what it shows from there (saved first; the next look retries meanwhile).
                let left: Vec<bool> = windows.iter().map(|h| h.update(cx, |w, _, cx| w.leave_folder(k, cx, |_, _, _| {})).unwrap_or(true)).collect();
                if !left.iter().all(|l| *l) { crate::logging::write(&format!("folders.json: {k} waits for a window ({left:?})")); retry = true; continue }
                if let Err(e) = store.remove_folder(k) { crate::logging::write(&format!("folders.json: could not remove {k}: {e:#}")); }
                gone = true;
            }
            if gone {
                let entries = store.list();
                for h in &windows { let _ = h.update(cx, |w, _, cx| w.folders_relisted(entries.clone(), cx)); }
            }
            // Listed as a folder added here is: at once when quick, else every window takes it when done.
            for k in added {
                if let Some(entries) = crate::app::loading::begin_added(&mut store, &k, cx) {
                    for h in &windows { let _ = h.update(cx, |w, _, cx| w.folders_relisted(entries.clone(), cx)); }
                }
            }
            crate::app::settings::top_switched(cx);
        });
    }).detach();
}
