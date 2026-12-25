//! 共享工作区 on a server of one's own (docs/design/cloud-teams.md): in Settings › Sync the owner's, each with
//! 管理 and a row to make one, or a member's, each with 在这台电脑上打开; and the dialog that names one and
//! picks its folders and people.

use super::*;
use crate::design::{Button, ButtonSize, Checkbox, Dialog, Field, Input, Item, Label, Switch, Pointer as _, color, focus};
use crate::design::tooltip::TipExt as _;
use crate::input::TextFieldEvent;
use crate::shell::Ask;
use fdl_core::remote::cloud::api::{COMPANY, ChangeWorkspace, Workspace, WorkspaceMember};
use gpui::prelude::FluentBuilder;

/// Folders of the server's that this device knows by name: those here, then the cloud's others (library id, name).
fn known(s: &CloudStatus) -> Vec<(String, String)> {
    s.folders.iter().filter_map(|f| Some((f.library.clone().filter(|l| !l.is_empty())?, f.name.clone())))
        .chain(s.elsewhere.iter().filter(|l| !l.encrypted()).map(|l| (l.id.clone(), l.name.clone()))).collect()
}

/// Those of `w`'s folders not on this device yet.
pub fn missing(s: &CloudStatus, w: &Workspace) -> Vec<(String, String)> { s.elsewhere.iter().filter(|l| w.libraries.contains(&l.id)).map(|l| (l.id.clone(), l.name.clone())).collect() }

/// Who a workspace that is everyone's is for.
fn everyone(domains: &[String]) -> String { crate::localized_format!("{} 的所有人", "Everyone at {}", domains.join(", ")) }

fn ask_owner(s: &CloudStatus) -> String {
    let email = match &s.account { AccountState::SignedIn { email, .. } => email.as_str(), _ => "" };
    crate::localized_format!("请服务器的主人把 {} 加到一个共享工作区里。", "Ask the server’s owner to add {} to a shared workspace.", email)
}

/// On a server's own site: whether this person makes folders in workspace `space` (the owner anywhere, a member in
/// those they are in).
pub fn may_add(s: &CloudStatus, space: &str) -> bool { !s.member || s.workspaces.iter().any(|w| w.id == space) }

/// Said in place of 新建文件夹 on a server's own site to a member with no folder in `space`, the one in front: they are
/// coming, or there is no workspace to make one in.
pub fn waiting(s: &CloudStatus, space: &str) -> Option<String> {
    if !(crate::platform::web_client() && s.member) { return None }
    #[cfg(target_family = "wasm")]
    let told = crate::cloud::web::workspaces_told();
    #[cfg(not(target_family = "wasm"))]
    let told = true;
    if s.workspaces.iter().any(|w| w.id == space && w.libraries.is_empty()) { return None }
    Some(if told && s.workspaces.is_empty() { format!("{}\n{}", tr("还没有工作区和你共享", "Nothing is shared with you yet"), ask_owner(s)) }
        else { tr("你的文件夹会自动同步到这台设备，到了就出现在这里。", "Your folders sync to this device by themselves and show up here once they arrive.").into() })
}

/// The group; None where there is nothing to share with (no Google sign-in on the server).
pub fn group_of(s: &CloudStatus, on: &OnAct) -> Option<Div> {
    let google = s.server.as_ref()?.info.as_ref().is_some_and(|i| i.google.is_some());
    if !s.member && !google && s.workspaces.is_empty() { return None }
    let mut rows: Vec<AnyElement> = s.workspaces.iter().map(|w| {
        let desc = format!("{} · {}", crate::localized_count!(w.libraries.len(), "{} 个文件夹", "{} folder", "{} folders", w.libraries.len()), if w.everyone { everyone(s.server.as_ref().and_then(|s| s.info.as_ref()?.google.as_ref()).map_or(&[], |g| &g.domains)) } else { crate::localized_count!(w.members.len(), "{} 名成员", "{} member", "{} members", w.members.len()) });
        let button = |id: &str, label: &'static str, act: Act| div().relative().flex_none().child(Button::outline(SharedString::from(format!("{id}-{}", w.id))).sized(ButtonSize::Sm).label(label).on_click(send(on, act)))
            .children(crate::devtools::anchor_probe(format!("{id}-{}", w.name)));
        div().w_full().child(Item::new(w.name.clone()).description(Some(desc))
            .when(!s.member, |i| i.child(button("shared-edit", tr("管理", "Manage"), Act::Share(Some(w.id.clone())))))
            .when(s.member && !missing(s, w).is_empty(), |i| i.child(button("shared-open", if crate::platform::web_client() { tr("在这个浏览器中打开", "Open in this browser") } else { tr("在这台电脑上打开", "Open on This Computer") }, Act::OpenShared(w.id.clone()))))).into_any_element()
    }).collect();
    if s.member && rows.is_empty() {
        rows.push(div().w_full().child(Item::new(tr("还没有工作区和你共享", "Nothing is shared with you yet").to_string()).description(Some(ask_owner(s)))).into_any_element());
    }
    if !s.member { rows.push(div().w_full().child(Item::new(tr("和同事共享文件夹", "Share folders with your team").to_string())
        .child(div().relative().flex_none().child(Button::outline("shared-new").sized(ButtonSize::Sm).icon("plus").label(tr("新建共享工作区…", "New Shared Workspace…")).on_click(send(on, Act::Share(None)))).children(crate::devtools::anchor_probe("shared-new")))).into_any_element()); }
    Some(crate::design::rows::group("sync-shared", Some(tr("共享工作区", "Shared Workspaces")), rows))
}

/// The addresses typed or pasted (commas, spaces, lines), each at one of `domains`; or the first that isn't.
fn addresses(text: &str, domains: &[String]) -> Result<Vec<String>, String> {
    text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '，' | '；' | '、')).filter(|a| !a.is_empty()).map(|a| {
        let a = a.trim_matches(['<', '>']).to_lowercase();
        if a.split_once('@').is_some_and(|(n, d)| !n.is_empty() && domains.iter().any(|x| x == d)) { Ok(a) } else { Err(a) }
    }).collect()
}

/// The dialog: a new one (`id` none) or one changed; a layer of its own over the window (`shell::Ask::Close` when done).
pub struct Edit {
    id: Option<String>,
    name: Entity<Input>,
    email: Entity<Input>,
    /// (library id, name, in it)
    folders: Vec<(String, String, bool)>,
    /// Whoever signs in with a company account is in it (a new one's start), rather than `members` alone.
    everyone: bool,
    members: Vec<WorkspaceMember>,
    domains: Vec<String>,
    busy: bool,
    error: Option<String>,
    /// The dialog's keys for the company's own, which has no box to type in.
    keys: FocusHandle,
}

impl EventEmitter<Ask> for Edit {}

impl Edit {
    pub fn new(id: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let s = Cloud::status(cx);
        let w = s.workspaces.iter().find(|w| Some(&w.id) == id.as_ref()).cloned().unwrap_or_default();
        let folders = known(s).into_iter().map(|(l, n)| { let on = w.libraries.contains(&l); (l, n, on) }).collect();
        let domains = s.server.as_ref().and_then(|s| s.info.as_ref()?.google.clone()).map(|g| g.domains).unwrap_or_default();
        let name = cx.new(|cx| { let mut f = Input::new(tr("工作区名称", "Workspace name"), window, cx); f.max_len = Some(100); f });
        name.update(cx, |f, cx| f.set_text(&w.name, cx));
        let hint = format!("name@{}", domains.first().map_or("example.com", String::as_str));
        let email = cx.new(|cx| { let mut f = Input::new(hint, window, cx); f.email = true; f });
        cx.subscribe_in(&name, window, |e, _, ev: &TextFieldEvent, window, cx| match ev { TextFieldEvent::Submit => e.save(window, cx), TextFieldEvent::Cancel => cx.emit(Ask::Close), _ => cx.notify() }).detach();
        cx.subscribe_in(&email, window, |e, _, ev: &TextFieldEvent, _, cx| match ev {
            TextFieldEvent::Submit => { e.add(cx); }
            TextFieldEvent::Cancel => cx.emit(Ask::Close),
            _ => { e.error = None; cx.notify() }
        }).detach();
        let keys = cx.focus_handle();
        let h = if id.as_deref() == Some(COMPANY) { keys.clone() } else { name.focus_handle(cx) };
        window.focus(&h, cx);
        Edit { everyone: id.is_none() || w.everyone, id, name, email, folders, members: w.members, domains, busy: false, error: None, keys }
    }

    /// What the address box holds goes in the list; false (said under it) when one can't sign in here.
    fn add(&mut self, cx: &mut Context<Self>) -> bool {
        cx.notify();
        match addresses(&self.email.read(cx).text.clone(), &self.domains) {
            Ok(new) => {
                for email in new { if !self.members.iter().any(|m| m.email == email) { self.members.push(WorkspaceMember { email, name: None }) } }
                self.email.update(cx, |f, cx| f.set_text("", cx));
                true
            }
            Err(a) => { self.error = Some(crate::localized_format!("不能添加 {}：只有 {} 的 Google 账号能登录这台服务器。", "Can’t add {}: only Google accounts at {} can sign in to this server.", a, self.domains.join(", "))); false }
        }
    }

    /// 保存: an address still in its box counts too. The dialog stays, and says why, when the server didn't take it.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).text.trim().to_string();
        if self.busy || name.is_empty() || !self.add(cx) { return }
        self.busy = true;
        self.error = None;
        let c = ChangeWorkspace { name, everyone: self.everyone, libraries: self.folders.iter().filter(|f| f.2).map(|f| f.0.clone()).collect(), members: self.members.iter().map(|m| m.email.clone()).collect() };
        let task = Cloud::share(self.id.clone(), c, cx);
        cx.spawn_in(window, async move |this, cx| {
            let r = task.await;
            let _ = this.update(cx, |e, cx| { e.busy = false; match r { Ok(()) => cx.emit(Ask::Close), Err(m) => e.error = Some(m) } cx.notify() });
        }).detach();
    }
}

impl Render for Edit {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vw = f32::from(window.viewport_size().width);
        let empty = self.name.read(cx).text.trim().is_empty();
        let section = |label: &'static str| div().w_full().flex().flex_col().gap(px(8.)).child(Label::new(label));
        let list = |id: &'static str| crate::design::scroll::make_room(crate::table::style::inset_list(id).max_h(px(168.)).overflow_y_scroll().track_scroll(&crate::design::scroll::handle(id)), id, crate::design::menu::PAD);
        let bar = |id: &'static str| crate::design::scroll::bar(id, &crate::design::scroll::handle(id), crate::design::geo().menu_r);
        let row = || div().mx(px(4.)).px(px(8.)).h(px(32.)).flex_none().flex().items_center().gap(px(8.));
        let folders = section(tr("文件夹", "Folders")).map(|d| if self.folders.is_empty() { d.child(Label::new(tr("只有和这台服务器同步的文件夹才能共享。", "Only folders that sync with this server can be shared.")).muted()) } else {
            d.child(list("shared-folders").children(self.folders.iter().enumerate().map(|(i, (_, name, on))| focus::focusable(row().id(("shared-folder", i)).cursor_control()
                .relative().children(crate::devtools::anchor_probe(format!("shared-folder:{name}")))
                .child(Checkbox::new(*on)).child(div().flex_1().min_w_0().truncate().child(name.clone())), crate::design::geo().menu_row_r)
                .space_only().kind(focus::Kind::Check { on: *on, partial: false })
                .on_click(cx.listener(move |e, _, _, cx| { if let Some(f) = e.folders.get_mut(i) { f.2 = !f.2 } cx.notify() })))).child(bar("shared-folders")))
        });
        let all = div().w_full().flex().items_center().gap(px(12.))
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(Label::new(everyone(&self.domains)))
                .child(div().text_size(px(13.)).line_height(px(18.)).text_color(color::muted_foreground()).child(crate::ui::ui_para(SharedString::from(tr("用公司的 Google 账号登录，就自动进入这个工作区。", "They’re in this workspace as soon as they sign in with their company Google account."))))))
            .child(div().relative().flex_none().child(focus::focusable(div().id("shared-everyone").cursor_control().child(Switch::new("shared-everyone-switch", self.everyone)), crate::design::geo().menu_row_r)
                .space_only().kind(focus::Kind::Check { on: self.everyone, partial: false })
                .on_click(cx.listener(|e, _, _, cx| { e.everyone = !e.everyone; cx.notify() }))).children(crate::devtools::anchor_probe("shared-everyone")));
        let people = section(tr("成员", "Members"))
            .child(div().w_full().flex().items_center().gap(px(8.))
                .child(div().relative().flex_1().min_w_0().child(Field::new("shared-email").focused(self.email.read(cx).is_focused(window)).invalid(self.error.is_some()).child(div().flex_1().min_w_0().child(self.email.clone()))).children(crate::devtools::anchor_probe("shared-email")))
                .child(Button::outline("shared-add").label(tr("添加", "Add")).on_click(cx.listener(|e, _, _, cx| { e.add(cx); }))))
            .when(!self.members.is_empty(), |d| d.child(list("shared-people").children(self.members.iter().enumerate().map(|(i, m)| row()
                .child(div().flex_1().min_w_0().truncate().child(m.name.clone().filter(|n| !n.is_empty()).map_or(m.email.clone(), |n| format!("{n} · {}", m.email))))
                .child(div().relative().child(Button::ghost(("shared-remove", i)).sized(ButtonSize::Xs).icon("x").tip(tr("移除", "Remove"), None).on_click(cx.listener(move |e, _, _, cx| { if i < e.members.len() { e.members.remove(i); } cx.notify() })))
                    .children(crate::devtools::anchor_probe(format!("shared-remove:{}", m.email)))))).child(bar("shared-people"))));
        let error = self.error.clone().map(|e| div().text_size(px(13.)).line_height(px(18.)).text_color(color::destructive()).child(crate::ui::ui_para(SharedString::from(e))));
        // The company's own: its name and that it is everyone's are the server's settings, and it can't be ended.
        let company = self.id.as_deref() == Some(COMPANY);
        let (this, enter) = (cx.entity().downgrade(), cx.entity().downgrade());
        let stop = self.id.clone().filter(|_| !company).map(|id| { let name = self.name.read(cx).text.clone(); div().relative().child(Button::ghost("shared-stop").label(tr("停止共享…", "Stop Sharing…"))
            .on_click(cx.listener(move |_, _, window, cx| { cx.emit(Ask::Close); act::act(Act::Unshare(id.clone(), name.clone()), window, cx) }))).children(crate::devtools::anchor_probe("shared-stop")) });
        let new = self.id.is_none();
        let dialog = Dialog::new("shared-edit").w(px((vw - 32.).min(460.)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .closable(cx.listener(|_, _, _, cx| cx.emit(Ask::Close)))
            .title(if new { tr("新建共享工作区", "New Shared Workspace") } else { tr("管理共享工作区", "Manage Shared Workspace") })
            .description(tr("成员用公司的 Google 账号登录这台服务器，就能打开和编辑这些文件夹。", "Members sign in to this server with their company Google account, and can open and edit these folders."))
            .when(company, |d| d.keys_on(&self.keys, move |_, cx| { let _ = this.update(cx, |_, cx| cx.emit(Ask::Close)); }, Some(move |w: &mut Window, cx: &mut App| { let _ = enter.update(cx, |e, cx| e.save(w, cx)); })))
            .when(!company, |d| d.child(Field::new("shared-name").focused(self.name.read(cx).is_focused(window)).child(div().flex_1().min_w_0().child(self.name.clone()))))
            .child(folders).when(!company, |d| d.child(all)).when(!self.everyone, |d| d.child(people)).children(error)
            .footer(div().w_full().flex().items_center().gap(px(8.)).children(stop).child(div().flex_1())
                .children(self.busy.then(|| crate::design::Spinner::new(16.).id("shared-busy")))
                .child(Button::outline("shared-cancel").label(tr("取消", "Cancel")).on_click(cx.listener(|_, _, _, cx| cx.emit(Ask::Close))))
                .child(div().relative().child(Button::primary("shared-save").label(if new { tr("新建", "Create") } else { tr("保存", "Save") }).disabled(empty || self.busy).on_click(cx.listener(|e, _, window, cx| e.save(window, cx)))).children(crate::devtools::anchor_probe("shared-save"))));
        crate::design::scrim().child(dialog)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn addresses_are_the_companys() {
        let d = ["corp.test".to_string()];
        assert_eq!(super::addresses(" Ann@Corp.test, <bea@corp.test>\ncal@corp.test；", &d).unwrap(), ["ann@corp.test", "bea@corp.test", "cal@corp.test"]);
        assert_eq!(super::addresses("", &d).unwrap(), Vec::<String>::new());
        for bad in ["ann", "@corp.test", "ann@corp.test.evil.test", "ann@evil.test", "a@b@corp.test"] { assert_eq!(super::addresses(&format!("ok@corp.test {bad}"), &d).unwrap_err(), bad); }
    }
}
