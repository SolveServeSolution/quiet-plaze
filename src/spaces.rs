//! Workspaces (工作区, `fdl_core::spaces`) as the window draws them: the row at the sidebar's top naming
//! the one it shows, the menu that row opens (another in place, or in a window of its own), a folder's
//! menu of the workspaces holding it, and the dialog making or changing one. What they ask is the
//! window's to do (`Act`, `Ask`; `app/session/top_folders.rs`). See docs/design/spaces.md.

use crate::design::{Button, ButtonSize, Checkbox, Dialog, Field, Input, Label, MenuItem, MenuSeparator, Pointer, Popover, Swatch, chip, focus, scrim};
use crate::l10n::tr;
use crate::sidebar::{ROW_R, SB_X};
use crate::sidebar_tree::footer::Slots;
use crate::theme::{self, Theme};
use crate::ui::{TipExt, icon};
use gpui::{prelude::FluentBuilder, *};
use std::rc::Rc;

/// The switcher's slot in `more_bounds`.
pub(crate) const SLOT: &str = "space-switcher";

/// One as drawn.
#[derive(Clone)]
pub(crate) struct Row {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) color: usize,
    /// The one this window shows.
    pub(crate) here: bool,
    /// Holds the folder asked about, and is the only one that does.
    pub(crate) holds: bool,
    pub(crate) only: bool,
    /// The one of a server's own site (cloud-teams.md): its logo, where there is one; none to switch to.
    pub(crate) company: bool,
}
impl Row {
    pub(crate) fn of(s: &fdl_core::spaces::Space, here: &str) -> Self {
        Row { id: s.id.clone(), name: name(s), color: usize::from(s.color.unwrap_or(0)) % chip::ALL.len(), here: s.id == here, holds: false, only: false, company: false }
    }
    /// The server's one workspace, on its own site.
    pub(crate) fn server(name: String) -> Self { Row { id: String::new(), name, color: 0, here: true, holds: false, only: false, company: true } }
}

/// How many colours there are to pick.
pub(crate) fn chip_count() -> usize { chip::ALL.len() }

/// What a workspace is called; the first, until it is named: 个人.
pub(crate) fn name(s: &fdl_core::spaces::Space) -> String { if s.name.is_empty() { tr("个人", "Personal").into() } else { s.name.clone() } }

/// The menu open: the switcher's, or `folder`'s workspaces; it hangs at `pos` by `corner`.
pub(crate) struct Menu { pub(crate) folder: Option<String>, pub(crate) pos: Point<Pixels>, pub(crate) corner: Anchor }

/// A workspace shared on the server that isn't one here yet: its id there, and its name.
pub(crate) type Shared = (String, String);

/// What the row and the menus ask.
#[derive(Clone)]
pub(crate) enum Act {
    /// The switcher pressed: its menu, or shut.
    Toggle,
    Close,
    Go(String),
    Window(String),
    /// One shared on the server, opened here (`Shared`).
    Shared(String),
    /// A new one, with this folder picked.
    New(Option<String>),
    /// 编辑 the one shown.
    Edit,
    /// This folder into or out of workspace `space`.
    Hold { space: String, folder: String },
    /// From the menu on a server's own site (`server_menu`).
    Settings,
    SignOut,
}
pub(crate) type OnAct = Rc<dyn Fn(Act, &mut Window, &mut App)>;

fn ask(to: &OnAct, a: Act) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let to = to.clone();
    move |_, window, cx| { cx.stop_propagation(); to(a.clone(), window, cx) }
}

/// The company's logo, from its server's own site (`cloud::web`).
static LOGO: std::sync::OnceLock<std::sync::Arc<RenderImage>> = std::sync::OnceLock::new();
/// 40px: the mark's size on a 2x screen.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub(crate) fn set_logo(bytes: &[u8]) { if let Some(i) = crate::ui::shrunk(bytes, 40) { let _ = LOGO.set(i); } }

/// A workspace's mark: its name's first letter on its colour (shadcn's TeamSwitcher has a logo on a square).
fn badge(name: &str, color: usize, company: bool) -> Div {
    if let Some(logo) = LOGO.get().filter(|_| company) { return div().size(px(20.)).flex_none().child(img(logo.clone()).size_full().rounded(px(crate::design::geo().menu_row_r))) }
    let (fill, ink) = chip::colors(color);
    let letter = name.trim().chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
    div().size(px(20.)).flex_none().flex().items_center().justify_center().rounded(px(crate::design::geo().menu_row_r)).bg(fill)
        .text_size(px(11.)).line_height(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(letter)
}

/// The row at the sidebar's top: the workspace shown, and a menu of them all (on a server's own site, `server_menu`).
pub(crate) fn switcher(at: &Row, open: bool, slots: &Slots, to: &OnAct) -> Div {
    let (record, press) = (slots.clone(), to.clone());
    div().px(px(SB_X)).pb(px(6.)).child(
        div().id(SLOT).relative().h(px(32.)).px(px(6.)).flex().items_center().gap(px(8.)).rounded(px(ROW_R)).cursor_default()
            .text_size(px(theme::ui_font())).line_height(px(theme::ui_font() + 7.)).text_color(Theme::sidebar_text())
            .hover(|s| s.bg(Theme::sidebar_hover())).when(open, |d| d.bg(Theme::sidebar_hover()))
            .children(crate::devtools::anchor_probe(SLOT))
            .child(badge(&at.name, at.color, at.company))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(at.name.clone()))
            .when(!at.company, |d| d.child(icon("chevrons-up-down", 16., Theme::icon()).flex_none())
                .tip(tr("切换工作区", "Switch Workspace"), Some(crate::shortcuts::hint("workspace::SwitchWorkspace", "⌘ + ⇧ + K"))))
            .child(canvas(move |b, _, _| { record.borrow_mut().insert(SLOT.into(), b); }, |_, _, _, _| {}).absolute().inset_0())
            .on_mouse_down(MouseButton::Left, move |_, window, cx| { cx.stop_propagation(); press(Act::Toggle, window, cx) }))
}

/// `m` drawn over the window, `rows` the workspaces, `shared` those of the server not here yet.
pub(crate) fn menu(m: &Menu, rows: &[Row], shared: &[Shared], to: &OnAct) -> AnyElement {
    let here = rows.iter().find(|r| r.here).map(|r| r.name.clone()).unwrap_or_default();
    let menu = popover(to).children(rows.iter().enumerate().map(|(i, r)| {
        let item = MenuItem::new(("space", i)).leading(badge(&r.name, r.color, r.company)).label(r.name.clone());
        match &m.folder {
            // the last one holding a folder keeps it: out of that one is out of the sidebar (从侧栏移除)
            Some(f) => item.checked(r.holds).disabled(r.only).on_click(ask(to, Act::Hold { space: r.id.clone(), folder: f.clone() })),
            None if r.here => item.checked(true).on_click(ask(to, Act::Close)),
            None => {
                let (go, id) = (to.clone(), r.id.clone());
                item.child(Button::ghost(("space-window", i)).sized(ButtonSize::Xs).icon("copy").relative().children(crate::devtools::anchor_probe(format!("space-window:{}", r.name))).tip(crate::l10n::text("在新窗口中打开"), None).on_click(ask(to, Act::Window(r.id.clone()))))
                    .on_click(move |ev, window, cx| go(if crate::shortcuts::secondary(&ev.modifiers()) { Act::Window(id.clone()) } else { Act::Go(id.clone()) }, window, cx))
            }
        }
    })).children(shared.iter().enumerate().map(|(i, (id, name))| MenuItem::new(("space-shared", i)).leading(badge(name, rows.len() + i, false)).label(name.clone())
            .description(tr("和你共享的工作区，点一下就在这台电脑上打开", "Shared with you. Click to open it on this computer.")).on_click(ask(to, Act::Shared(id.clone())))))
        .child(MenuSeparator::new())
        .child(MenuItem::new("space-new").icon("plus").label(tr("新建工作区…", "New Workspace…")).on_click(ask(to, Act::New(m.folder.clone()))))
        .when(m.folder.is_none(), |d| d.child(MenuItem::new("space-edit").icon("pen-line").label(crate::localized_format!("编辑「{}」…", "Edit “{}”…", here)).on_click(ask(to, Act::Edit))));
    hung(m, menu)
}

/// The menu on a server's own site, whose one workspace it hangs under.
pub(crate) fn server_menu(m: &Menu, to: &OnAct) -> AnyElement {
    hung(m, popover(to).child(MenuItem::new("space-settings").label(tr("设置", "Settings")).on_click(ask(to, Act::Settings)))
        .child(MenuSeparator::new())
        .child(MenuItem::new("space-sign-out").label(tr("退出登录", "Log out")).on_click(ask(to, Act::SignOut))))
}

fn popover(to: &OnAct) -> Popover {
    let (out, keys) = (to.clone(), to.clone());
    Popover::new("space-menu").menu().w(px(crate::design::menu_w::SM))
        .on_mouse_down_out(move |_, window, cx| out(Act::Close, window, cx))
        .keyboard(move |window, cx| keys(Act::Close, window, cx))
}

fn hung(m: &Menu, menu: Popover) -> AnyElement {
    deferred(anchored().anchor(m.corner).position(m.pos).snap_to_window_with_margin(crate::design::menu::margin()).child(menu.fit(crate::design::room(m.pos, m.corner)))).with_priority(crate::design::layer::MENU).into_any_element()
}

/// A folder the dialog lists.
#[derive(Clone)]
pub(crate) struct Pick { pub(crate) key: String, pub(crate) name: String, pub(crate) on: bool, /** in no other workspace: it stays */ pub(crate) only: bool }

/// The dialog making a workspace (`id` none) or changing one.
pub(crate) struct Edit {
    id: Option<String>,
    name: Entity<Input>,
    color: usize,
    /// None: a lone workspace holds every folder, none to pick.
    folders: Option<Vec<Pick>>,
    /// 删除工作区 offered.
    removable: bool,
    keys: FocusHandle,
    _sub: Subscription,
}

/// What the dialog asks; each ends it.
pub(crate) enum Ask {
    Close,
    Save { id: Option<String>, name: String, color: u8, folders: Vec<String> },
    Delete(String),
}
impl EventEmitter<Ask> for Edit {}

impl Edit {
    pub(crate) fn new(of: Option<Row>, color: usize, folders: Option<Vec<Pick>>, removable: bool, keys: FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| Input::new(tr("工作区名称", "Workspace name"), window, cx));
        if let Some(r) = &of { field.update(cx, |f, cx| { f.set_text(&r.name, cx); f.select_all_text(cx); }); }
        let _sub = cx.subscribe(&field, |e, _, ev: &crate::input::TextFieldEvent, cx| match ev {
            crate::input::TextFieldEvent::Submit => e.save(cx),
            crate::input::TextFieldEvent::Cancel => cx.emit(Ask::Close),
            _ => cx.notify(),
        });
        Edit { id: of.map(|r| r.id), name: field, color, folders, removable, keys, _sub }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let name = self.name.read(cx).text.trim().to_string();
        if name.is_empty() { return }
        cx.emit(Ask::Save { id: self.id.clone(), name, color: self.color as u8, folders: self.folders.iter().flatten().filter(|f| f.on).map(|f| f.key.clone()).collect() });
    }
}

impl Render for Edit {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field = self.name.focus_handle(cx);
        focus::autofocus(&field);
        let new = self.id.is_none();
        let empty = self.name.read(cx).text.trim().is_empty();
        let (this, enter) = (cx.entity().downgrade(), cx.entity().downgrade());
        let colors = div().flex().gap(px(8.)).children((0..chip::ALL.len()).map(|i| Swatch::new(("space-color", i), chip::colors(i).0).selected(self.color == i)
            .on_click(cx.listener(move |e, _, _, cx| { e.color = i; cx.notify(); }))));
        let folders = self.folders.as_ref().map(|f| div().flex().flex_col().gap(px(8.))
            .child(Label::new(tr("文件夹", "Folders")))
            .when(f.is_empty(), |d| d.child(Label::new(tr("还没有打开任何文件夹", "No folder is open yet")).muted()))
            .when(!f.is_empty(), |d| d.child(crate::design::scroll::make_room(crate::table::style::inset_list("space-folders").max_h(px(220.)).overflow_y_scroll().track_scroll(&crate::design::scroll::handle("space-folders")), "space-folders", crate::design::menu::PAD)
                .children(f.iter().enumerate().map(|(i, f)| focus::focusable(div().id(("space-folder", i)).mx(px(4.)).px(px(8.)).h(px(32.)).flex_none().flex().items_center().gap(px(8.)).cursor_control()
                    .relative().children(crate::devtools::anchor_probe(format!("space-folder:{}", f.name)))
                    .child(Checkbox::new(f.on).disabled(f.only)).child(div().flex_1().min_w_0().truncate().child(f.name.clone()))
                    .when(f.only, |d| d.tip(tr("它只在这个工作区里；要移除它，在侧栏里右键点它", "It is only in this workspace; right-click it in the sidebar to remove it"), None)), crate::design::geo().menu_row_r)
                    .space_only().kind(focus::Kind::Check { on: f.on, partial: false }).disabled(f.only)
                    .when(!f.only, |d| d.on_click(cx.listener(move |e, _, _, cx| { if let Some(f) = e.folders.as_mut().and_then(|f| f.get_mut(i)) { f.on = !f.on; } cx.notify(); })))))
                .child(crate::design::scroll::bar("space-folders", &crate::design::scroll::handle("space-folders"), crate::design::geo().menu_r)))));
        let delete = self.id.clone().filter(|_| self.removable).map(|id| Button::ghost("space-delete").relative().children(crate::devtools::anchor_probe("space-delete")).label(tr("删除工作区…", "Delete Workspace…")).on_click(cx.listener(move |_, _, _, cx| cx.emit(Ask::Delete(id.clone())))));
        let buttons = crate::design::dialog::footer_buttons(window, false, [
            Button::outline("space-cancel").label(crate::l10n::text("取消")).on_click(cx.listener(|_, _, _, cx| cx.emit(Ask::Close))).into_any_element(),
            Button::primary("space-save").label(if new { tr("新建", "Create") } else { tr("保存", "Save") }).disabled(empty).on_click(cx.listener(|e, _, _, cx| e.save(cx))).into_any_element(),
        ]);
        let dialog = Dialog::new("space-edit-dialog")
            .keys_on(&self.keys, move |_, cx| { let _ = this.update(cx, |_, cx| cx.emit(Ask::Close)); }, Some(move |_: &mut Window, cx: &mut App| { let _ = enter.update(cx, |e, cx| e.save(cx)); }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .title(if new { tr("新建工作区", "New Workspace") } else { tr("编辑工作区", "Edit Workspace") })
            .when(new, |d| d.description(tr("工作区是一组文件夹，有自己的标签页和侧栏。文件留在原处，一个文件夹可以在几个工作区里。", "A workspace is a set of folders with its own tabs and sidebar. Files stay where they are, and a folder can be in several workspaces.")))
            .closable(cx.listener(|_, _, _, cx| cx.emit(Ask::Close)))
            .child(Field::new("space-name").focused(self.name.read(cx).is_focused(window)).child(div().flex_1().min_w_0().child(self.name.clone())))
            .child(colors)
            .children(folders)
            .footer(div().flex().items_center().children(delete).child(div().flex_1().child(buttons)));
        deferred(scrim().id("space-edit-mask").on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(Ask::Close))).child(dialog))
            .with_priority(crate::design::layer::DIALOG)
    }
}
