//! The dialog that picks a top-level folder's own icon (on a server's site, a 合集's; `store::ICON_GLYPHS`),
//! from its row menu's 图标…; `search::mark` draws the icon.
use crate::design::{Button, ButtonSize, Dialog, Field, FieldSize, Input, Pointer, Swatch, color, geo, scrim};
use crate::editor::emoji::{self, CATEGORIES, Emoji, PER_LINE};
use crate::input::TextFieldEvent;
use crate::l10n::{text, tr};
use crate::search::ink;
use crate::theme::Theme;
use crate::ui::{TipExt, icon};
use fdl_core::store::{ICON_COLORS, ICON_GLYPHS, glyph_of};
use gpui::{prelude::FluentBuilder, *};

const CELL: f32 = 34.;

/// The dialog for folder `key`.
pub(crate) struct Picker {
    key: String,
    name: String,
    now: Option<String>,
    color: Option<usize>,
    search: Entity<Input>,
    keys: FocusHandle,
    scroll: UniformListScrollHandle,
    _sub: Subscription,
}

/// What the dialog asks; each ends it.
pub(crate) enum Ask { Close, Set { key: String, icon: Option<String> } }
impl EventEmitter<Ask> for Picker {}

impl Picker {
    pub(crate) fn new(key: String, name: String, now: Option<String>, keys: FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        emoji::detect(window);
        let search = cx.new(|cx| Input::new(text("搜索"), window, cx));
        let _sub = cx.subscribe(&search, |p, _, ev: &TextFieldEvent, cx| match ev {
            TextFieldEvent::Submit => if let Some(e) = emoji::search(p.query(cx).as_str()).first() { p.pick(e, cx) },
            TextFieldEvent::Cancel => cx.emit(Ask::Close),
            _ => { p.scroll.scroll_to_item(0, ScrollStrategy::Top); cx.notify() }
        });
        let color = now.as_deref().and_then(glyph_of).and_then(|g| g.1);
        Picker { key, name, now, color, search, keys, scroll: UniformListScrollHandle::new(), _sub }
    }
    fn query(&self, cx: &App) -> String { self.search.read(cx).text.trim().to_string() }
    fn set(&self, icon: Option<String>, cx: &mut Context<Self>) { cx.emit(Ask::Set { key: self.key.clone(), icon }); }
    fn pick(&self, e: &Emoji, cx: &mut Context<Self>) { emoji::add_frequent(e.id); self.set(Some(e.char.to_string()), cx); }
}

impl Render for Picker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let field = self.search.focus_handle(cx);
        crate::design::focus::autofocus(&field);
        let q = self.query(cx);
        // 最近, then every category; what was typed instead while searching
        let all: Vec<&'static Emoji> = if q.is_empty() { emoji::frequent().into_iter().chain((0..CATEGORIES.len()).flat_map(emoji::category)).collect() } else { emoji::search(&q) };
        let cell = |id: ElementId, on: bool| div().id(id).size(px(CELL)).flex_none().flex().items_center().justify_center().rounded(px(geo().menu_row_r)).cursor_control()
            .when(on, |d| d.bg(color::accent())).hover(|s| s.bg(color::accent()));
        let now = self.now.as_deref().and_then(glyph_of).map(|g| g.0);
        let glyphs = div().flex().justify_between().children(ICON_GLYPHS.into_iter().enumerate().map(|(i, g)| {
            let c = self.color;
            crate::design::focus::focusable(cell(("folder-glyph", i).into(), now == Some(g)), geo().menu_row_r).child(icon(g, 18., ink(c))).children(crate::devtools::anchor_probe(format!("folder-glyph:{g}")))
                .on_click(cx.listener(move |p, _, _, cx| p.set(Some(c.map_or_else(|| g.to_string(), |c| format!("{g}:{}", ICON_COLORS[c]))), cx)))
        }));
        let colors = div().flex().items_center().gap(px(8.))
            .child(Swatch::new("folder-color-none", Theme::icon()).selected(self.color.is_none()).on_click(cx.listener(|p, _, _, cx| { p.color = None; cx.notify(); })))
            .children((0..ICON_COLORS.len()).map(|i| Swatch::new(("folder-color", i), ink(Some(i))).selected(self.color == Some(i))
                .children(crate::devtools::anchor_probe(format!("folder-color:{}", ICON_COLORS[i])))
                .on_click(cx.listener(move |p, _, _, cx| { p.color = Some(i); cx.notify(); }))));
        let (rows, searching) = (all.len().div_ceil(PER_LINE), !q.is_empty());
        let grid = uniform_list("folder-emoji", rows, cx.processor(move |_, range: std::ops::Range<usize>, _, cx| range.map(|r| {
            div().w_full().flex().children(all.iter().enumerate().skip(r * PER_LINE).take(PER_LINE).map(|(i, e)| {
                let e: &'static Emoji = e;
                cell(("folder-emoji", i).into(), searching && i == 0).text_size(px(22.)).line_height(px(CELL)).tip(e.name, None).child(e.char)
                    .on_click(cx.listener(move |p, _, _, cx| p.pick(e, cx)))
            }))
        }).collect())).track_scroll(&self.scroll).h(px(CELL * 7.));
        let dialog = Dialog::new("folder-icon-dialog").w(px(CELL * PER_LINE as f32 + 48.))
            .keys_on(&self.keys, move |_, cx| { let _ = this.update(cx, |_, cx| cx.emit(Ask::Close)); }, None::<fn(&mut Window, &mut App)>)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .title(crate::localized_format!("「{}」的图标", "Icon for “{}”", self.name))
            .closable(cx.listener(|_, _, _, cx| cx.emit(Ask::Close)))
            .child(colors).child(glyphs)
            .child(Field::new("folder-icon-search").sized(FieldSize::Sm).focused(self.search.read(cx).is_focused(window)).child(div().flex_1().min_w_0().child(self.search.clone())))
            .child(grid)
            .when(self.now.is_some(), |d| d.child(div().flex().child(Button::ghost("folder-icon-remove").sized(ButtonSize::Sm).label(tr("移除图标", "Remove Icon")).on_click(cx.listener(|p, _, _, cx| p.set(None, cx))))));
        deferred(scrim().id("folder-icon-mask").on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(Ask::Close))).child(dialog)).with_priority(crate::design::layer::DIALOG)
    }
}
