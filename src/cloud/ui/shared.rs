//! The workspace of a company's server (docs/design/cloud-teams.md): in Settings › Sync, what it holds and who
//! opens it, for a member with 在这台电脑上打开; 成员与权限, each person's role and who opens each collection; and
//! what its own site says while the collections are on their way.

use super::*;
use crate::design::{Avatar, Button, ButtonSize, Item, Spinner, color, geo, icon};
use crate::design::rows::{caption, card_edges, group};
use fdl_core::remote::cloud::api::{ChangeAccess, Everyone, Level, Role, Workspace, WorkspaceMember};
use gpui::prelude::FluentBuilder;

/// Those of `w`'s folders not on this device yet.
pub fn missing(s: &CloudStatus, w: &Workspace) -> Vec<(String, String)> { s.elsewhere.iter().filter(|l| w.libraries.contains(&l.id)).map(|l| (l.id.clone(), l.name.clone())).collect() }

/// Said in place of 新建合集 on a server's own site to a member with no collection here while there are some to come.
pub fn waiting(s: &CloudStatus) -> Option<String> {
    if !(crate::platform::own_site() && s.member) { return None }
    if s.role() == Role::Viewer && s.collections.is_empty() && !s.workspaces.is_empty() { return Some(tr("能给你看的合集会出现在这里。", "Collections you can view show up here.").into()) }
    #[cfg(target_family = "wasm")]
    let told = crate::cloud::web::workspaces_told();
    #[cfg(not(target_family = "wasm"))]
    let told = true;
    (!told || s.workspaces.iter().any(|w| !w.libraries.is_empty())).then(|| tr("合集正在同步，马上就到。", "Your collections are on their way.").into())
}

/// The group; None on a server only its key opens.
pub fn group_of(s: &CloudStatus, on: &OnAct) -> Option<Div> {
    if s.workspaces.is_empty() { return None }
    let domains = s.server.as_ref().and_then(|s| s.info.as_ref()?.google.as_ref()).map(|g| g.domains.join(", "));
    let rows = s.workspaces.iter().map(|w| {
        let n = crate::localized_count!(w.libraries.len(), "{} 个文件夹", "{} folder", "{} folders", w.libraries.len());
        let desc = match &domains { Some(d) => format!("{n} · {}", crate::localized_format!("{} 的所有人", "Everyone at {}", d)), None => n };
        div().w_full().child(Item::new(w.name.clone()).description(Some(desc))
            .when(s.member && !missing(s, w).is_empty(), |i| i.child(div().relative().flex_none()
                .child(Button::outline(SharedString::from(format!("shared-open-{}", w.id))).sized(ButtonSize::Sm).label(if crate::platform::web_client() { tr("在这个浏览器中打开", "Open in this browser") } else { tr("在这台电脑上打开", "Open on This Computer") }).on_click(send(on, Act::OpenShared(w.id.clone()))))
                .children(crate::devtools::anchor_probe(format!("shared-open-{}", w.name)))))).into_any_element()
    }).chain([go("sync-go-people", tr("成员与权限", "People & access").into(), None, (false, true), Act::Go(Some(super::page::Sub::People)), on)]).collect();
    Some(group("sync-shared", Some(tr("共享工作区", "Shared Workspace")), rows))
}

// ---- 成员与权限

/// A row to another page: its name, with `desc` under it, and a chevron. `ends`: the card's first, its last.
fn go(id: impl Into<SharedString>, name: SharedString, desc: Option<&'static str>, ends: (bool, bool), act: Act, on: &OnAct) -> AnyElement {
    let (g, id) = (geo(), id.into());
    card_edges(div(), ends.0, ends.1).id(id.clone()).w_full().px(px(g.item_px)).py(px(g.item_py)).flex().items_center().gap(px(12.)).cursor_pointer()
        .hover(|d| d.bg(color::accent())).active(|d| d.bg(color::accent()))
        .child(words(name, desc.map(Into::into)))
        .child(icon("chevron-right", 16., color::muted_foreground()))
        .relative().children(crate::devtools::anchor_probe(id)).on_click(send(on, act)).into_any_element()
}

fn words(name: SharedString, desc: Option<SharedString>) -> Div {
    let g = geo();
    div().flex_1().min_w_0().flex().flex_col().gap(px(2.))
        .child(div().truncate().text_size(px(g.text)).line_height(px(g.text * 1.375)).text_color(color::foreground()).child(name))
        .children(desc.map(|d| div().truncate().text_size(px(g.text)).line_height(px(g.text * 1.5)).text_color(color::muted_foreground()).child(d)))
}

fn said(s: &'static str) -> AnyElement { div().flex_none().text_size(px(geo().text)).line_height(px(geo().text * 1.5)).text_color(color::muted_foreground()).child(s).into_any_element() }

/// A person's row: their picture (else their initial), name, `desc` under it, and what they have at the right.
fn person(name: &str, picture: Option<String>, desc: String, control: AnyElement) -> AnyElement {
    line(Avatar::new(name).tinted(name).picture(picture).into_any_element(), name.to_string().into(), (!desc.is_empty()).then(|| desc.into()), control)
}

fn line(face: AnyElement, name: SharedString, desc: Option<SharedString>, control: AnyElement) -> AnyElement {
    let g = geo();
    div().w_full().px(px(g.item_px)).py(px(g.item_py)).flex().items_center().gap(px(12.)).child(face).child(words(name, desc)).child(control).into_any_element()
}

/// A row's choice, its chevron on the card's edge as the words above and below it are.
fn picker(id: String, label: &str, items: Vec<(String, Act)>, danger: bool, on: &OnAct) -> Div {
    super::space::picked(id, items, danger, on, |b| b.label(label.to_string()).muted()).mr(px(-8.))
}

fn called(m: &WorkspaceMember) -> &str { m.name.as_deref().filter(|n| !n.is_empty()).unwrap_or(&m.email) }

fn note(s: String) -> Div {
    let g = geo();
    div().w_full().mt(px(4. - g.section_gap)).px(px(4.)).text_size(px(g.text_xs)).line_height(px(g.text_xs * 1.5)).text_color(color::muted_foreground()).child(crate::ui::ui_para(s))
}

fn role_word(r: Role) -> &'static str {
    match r { Role::Owner => tr("所有者", "Owner"), Role::Admin => tr("管理员", "Admin"), Role::Member => tr("成员", "Member"), Role::Viewer => tr("只读成员", "Viewer"), Role::Suspended => tr("已停用", "Suspended") }
}
fn level_word(l: Level) -> &'static str { match l { Level::Manage => tr("管理", "Manage"), Level::Edit => tr("可编辑", "Can edit"), Level::View => tr("可查看", "Can view") } }
fn everyone_word(e: Everyone) -> &'static str { match e { Everyone::Edit => level_word(Level::Edit), Everyone::View => level_word(Level::View), Everyone::None => tr("不可见", "No access") } }

/// The address signed in here.
fn me(s: &CloudStatus) -> &str { if let AccountState::SignedIn { email, .. } = &s.account { email } else { "" } }

/// Everyone's role in the workspace, the owner's and the admins' to change, and the collections.
pub fn people(s: &CloudStatus, on: &OnAct) -> Vec<Div> {
    let Some(w) = s.workspaces.first() else { return vec![] };
    let (mine, me) = (s.role(), me(s));
    let owner = (mine == Role::Owner).then(|| match &s.account { AccountState::SignedIn { name, email, picture } => person(if name.is_empty() { email } else { name }, picture.clone(), email.clone(), said(role_word(Role::Owner))), _ => said("") });
    let rows = owner.into_iter().chain(w.members.iter().map(|m| {
        let control = if mine.manages() && !m.email.eq_ignore_ascii_case(me) {
            let to = |r: Role, label: &str| (label.to_string(), Act::SetRole(m.email.clone(), r));
            let mut items = [Role::Admin, Role::Member, Role::Viewer].into_iter().map(|r| to(r, role_word(r))).collect::<Vec<_>>();
            if m.role != Role::Suspended { items.push(to(Role::Suspended, tr("停用并退出登录", "Suspend and sign out"))) }
            picker(format!("role-{}", m.email), role_word(m.role), items, m.role != Role::Suspended, on).into_any_element()
        } else { said(role_word(m.role)) };
        person(called(m), m.picture.clone(), if m.name.is_none() { tr("还没有登录过", "Hasn’t signed in yet").into() } else if called(m) != m.email { m.email.clone() } else { String::new() }, control)
    })).collect();
    let mut out = vec![group("sync-people", Some(tr("成员", "People")), rows)];
    if mine.manages() { out.push(note(tr("管理员能打开所有合集，也能管理成员。只读成员在哪里都只能看。停用的人马上退出登录，之后也不能再登录。", "Admins can open every collection and manage people. Viewers can only read, everywhere. Someone suspended is signed out at once and can’t sign in again.").into())) }
    if !s.collections.is_empty() {
        let n = s.collections.len();
        out.push(group("sync-collections", Some(tr("合集", "Collections")), s.collections.iter().enumerate().map(|(i, c)| {
            let who = if c.private { tr("只有指定的人能打开", "Only people given access") } else { tr("所有成员", "All members") };
            if c.level == Level::Manage { go(format!("access-{}", c.id), c.name.clone().into(), Some(who), (i == 0, i + 1 == n), Act::ShowAccess(c.id.clone()), on) }
            else { div().w_full().child(Item::new(c.name.clone()).description(Some(who)).child(said(level_word(c.level)))).into_any_element() }
        }).collect()));
    }
    out
}

/// Who opens one collection: 所有成员 and what they may do there, then each person who has it otherwise, in one
/// card; the others under it, to give it to.
pub fn access(s: &CloudStatus, on: &OnAct) -> Vec<Div> {
    let Some(v) = &s.access else { return vec![] };
    let name = s.collections.iter().find(|c| c.id == v.library).map(|c| c.name.clone()).unwrap_or_default();
    let card = |rows| div().w_full().flex().flex_col().gap(px(geo().label_gap)).child(caption(name.clone())).child(group("access", None, rows));
    let change = |label: &str, c: ChangeAccess| (label.to_string(), Act::SetAccess(v.library.clone(), c));
    let all = [Everyone::Edit, Everyone::View, Everyone::None].into_iter().map(|e| change(everyone_word(e), ChangeAccess { everyone: Some(e), ..Default::default() })).collect();
    let (bg, fg) = crate::design::chip::colors(6);
    let face = div().size(px(32.)).flex_none().rounded(px(crate::design::R)).bg(bg).flex().items_center().justify_center().child(icon("user", 16., fg)).into_any_element();
    let everyone = |control| line(face, tr("所有成员", "All members").into(), Some(tr("工作区里的每个人", "Everyone in the workspace").into()), control);
    let Some(a) = &v.access else { return vec![card(vec![everyone(Spinner::new(14.).id("access-wait").into_any_element())])] };
    let mut rows = vec![everyone(picker("access-all".into(), everyone_word(a.everyone), all, false, on).into_any_element())];
    let mut members: Vec<WorkspaceMember> = s.workspaces.first().map(|w| w.members.clone()).unwrap_or_default();
    members.extend(a.people.iter().filter(|p| !members.iter().any(|m| m.email == p.email)).map(|p| WorkspaceMember { email: p.email.clone(), name: None, picture: None, role: Role::Member }).collect::<Vec<_>>());
    // Admins open it all the same: their rows would say nothing.
    members.retain(|m| matches!(m.role, Role::Member | Role::Viewer));
    let mut others = vec![];
    for m in &members {
        let viewer = m.role == Role::Viewer;
        let own = a.people.iter().find(|p| p.email == m.email).map(|p| if viewer { Level::View } else { p.level });
        let word = own.map_or(tr("同所有成员", "Same as all members"), level_word);
        // a slip on one's own row would shut one out
        let control = if m.email.eq_ignore_ascii_case(me(s)) { said(word) } else {
            let to = |l: Option<Level>| ChangeAccess { people: [(m.email.clone(), l)].into(), ..Default::default() };
            let levels: &[Level] = if viewer { &[Level::View] } else { &[Level::Manage, Level::Edit, Level::View] };
            let items = levels.iter().map(|&l| change(level_word(l), to(Some(l)))).chain(own.map(|_| change(tr("同所有成员", "Same as all members"), to(None)))).collect();
            picker(format!("access-{}", m.email), word, items, false, on).into_any_element()
        };
        // two of one name are told apart by their addresses
        let twin = members.iter().filter(|o| called(o) == called(m)).count() > 1;
        let desc = [twin.then(|| m.email.clone()), viewer.then(|| role_word(Role::Viewer).to_string())].into_iter().flatten().collect::<Vec<_>>().join(" · ");
        (if own.is_some() { &mut rows } else { &mut others }).push(person(called(m), m.picture.clone(), desc, control));
    }
    let mut out = vec![card(rows)];
    if !others.is_empty() { out.push(group("access-others", Some(tr("其他成员", "Other members")), others)) }
    out.push(note(tr("所有者和管理员总能打开。能管理的人可以改名和调整这里的权限。", "The owner and admins can always open it. People who can manage it can rename it and change who opens it.").into()));
    out
}
