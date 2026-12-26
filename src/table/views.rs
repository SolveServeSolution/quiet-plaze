//! A table's other ways to be seen, and the menus that change between them: 看板 (a column for each
//! choice of a 单选 / 人员 field, cards dragged from one to another) and 时间线 (a bar for each record
//! from its start day to its end day, dragged to move or stretch it). Which field does what, and what a
//! drag writes, is the engine's (`fdl_core::table::query`: `stack_field`, `span`, `dragged_cells`).

use super::style::*;
use super::*;
use crate::ui::ui_text;
use query::BarPart;

use crate::devtools::anchor_probe;

fn label(s: &str) -> String { crate::l10n::label(s) }

/// Kinds with a look of their own; the rest (a file's old 日历 or 表单) show as a 表格.
pub(crate) fn is_grid(k: ViewKind) -> bool { !matches!(k, ViewKind::Kanban | ViewKind::Gantt) }

fn kind_glyph(k: ViewKind) -> &'static str { match k { ViewKind::Kanban => "view-masonry", ViewKind::Gantt => "ft-date", _ => "view-grid" } }
fn kind_name(k: ViewKind) -> &'static str { if k == ViewKind::Gantt { "时间线视图" } else { k.label() } }

impl TableView {
    pub(crate) fn show_view(&mut self, id: ViewId, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_edit(true, window, cx);
        self.clear_selection();
        (self.view, self.scroll, self.find) = (id, point(0., 0.), None);
        // a file says nothing of the view it was left on: this session remembers
        if self.standalone { let path = self.state.read(cx).path.clone(); cx.default_global::<Hub>().1.insert(path, id); }
        cx.emit(TableEvent::Shown);
        cx.notify();
    }

    /// A record made in a 看板 column or on the 时间线, its panel opened to fill it in.
    fn add_card(&mut self, extra: Vec<(FieldId, Value)>, window: &mut Window, cx: &mut Context<Self>) {
        let tid = self.table;
        let Some(mut with) = ({ let st = self.state.read(cx); st.doc.base.table(tid).and_then(|t| Some(query::defaults_for(t, t.view(self.view)?, None))) }) else { return };
        with.retain(|(f, _)| !extra.iter().any(|(e, _)| e == f));
        with.extend(extra);
        let made = self.edit(cx, |d| d.add_records(tid, None, 1, &with));
        // a 文件夹表's new row is a page: it opens as any does, once it is written
        if let Some(id) = made.first() && self.state.read(cx).folder.is_none() { record::open(self, *id, window, cx); }
    }

    /// 添加记录 in a view that is no grid; on the 时间线 it starts today, so it shows there.
    pub(crate) fn add_to_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let start = { let st = self.state.read(cx); st.doc.base.table(self.table).and_then(|t| t.view(self.view).filter(|v| v.kind == ViewKind::Gantt).and_then(|v| query::span_fields(t, v).0)).map(|f| f.id) };
        self.add_card(start.map(|f| (f, Value::Date(field::today()))).into_iter().collect(), window, cx);
    }
}

// ---- the menus ----

/// The button naming the view shown, its menu the others; and, for a 看板 or 时间线, what it goes by.
pub(crate) fn switcher(v: &TableView, view: &View, cx: &Context<TableView>) -> Div {
    let hang = |id: &'static str, b: crate::design::Button, open: fn() -> Popup| {
        let was = v.popup_open_from(id);
        b.has_popup().relative().child(v.anchor(id)).children(anchor_probe(id)).on_click(cx.listener(move |v, _, window, cx| if was { v.close_popup(window, cx) } else { v.hang_popup(id, crate::design::Align::Start, |v, pos| v.open_popup(pos, open(), cx)) }))
    };
    div().flex_none().flex().items_center().gap(px(4.))
        .child(if matches!(v.rename, Some(Rename::View(id)) if id == view.id) { menus::rename_box(v, cx).into_any_element() }
            else { hang("tb-views", crate::design::Button::ghost("tb-views").icon(kind_glyph(view.kind)).label(label(&view.name)), || Popup::Views).into_any_element() })
        .when(!is_grid(view.kind), |d| d.child(hang("tb-setup", crate::design::Button::ghost("tb-setup").icon("settings-gear").label(label("视图配置")), || Popup::Setup)))
}

pub(crate) fn views_menu(v: &TableView, t: &Table, view: &View, cx: &Context<TableView>) -> AnyElement {
    let (tid, vid) = (t.id, view.id);
    let mut m = menus::shell("tb-views-menu", crate::design::menu_w::SM, v.popup_room(), cx);
    for (i, o) in t.views.iter().enumerate() {
        let id = o.id;
        m = m.child(menu_item(("tb-view", i), kind_glyph(o.kind), label(&o.name), false).relative().children(anchor_probe(format!("tb-view:{}", label(&o.name)))).checked(id == vid).on_click(cx.listener(move |v, _, window, cx| { v.close_popup(window, cx); v.show_view(id, window, cx); })));
    }
    m = m.child(menu_rule()).child(menu_title(label("新建视图")));
    for (id, kind) in [("tb-new-grid", ViewKind::Grid), ("tb-new-board", ViewKind::Kanban), ("tb-new-line", ViewKind::Gantt)] {
        m = m.child(menu_item(id, kind_glyph(kind), label(kind_name(kind)), false).relative().children(anchor_probe(id)).on_click(cx.listener(move |v, _, window, cx| {
            v.close_popup(window, cx);
            if let Some(id) = v.edit(cx, |d| d.add_view(tid, kind, &label(kind_name(kind)))) && v.state.read(cx).doc.base.table(tid).is_some_and(|t| t.view(id).is_some()) { v.show_view(id, window, cx); }
        })));
    }
    m.child(menu_rule())
        .child(menu_item("tb-view-rename", "pen-line", label("重命名"), false).on_click(cx.listener(move |v, _, window, cx| v.begin_rename(Rename::View(vid), window, cx))))
        .child(menu_item("tb-view-del", "bin", label("删除视图"), true).disabled(t.views.len() < 2).on_click(cx.listener(move |v, _, window, cx| {
            v.close_popup(window, cx);
            v.edit(cx, |d| d.run_in(tid, vec![fdl_core::table::Op::RemoveView(vid)]));
            v.clear_selection();
        })))
        .into_any_element()
}

/// 视图配置: the field a 看板's columns come from; a 时间线's start and end, and its scale.
pub(crate) fn setup_menu(v: &TableView, t: &Table, view: &View, cx: &Context<TableView>) -> AnyElement {
    type Set = Rc<dyn Fn(&mut ViewOpts)>;
    let pick = |id: String, glyph: &'static str, name: String, on: bool, set: Set| menu_item(SharedString::from(id), glyph, name, false).checked(on).on_click(cx.listener(move |v, _, _, cx| { let set = set.clone(); v.edit_view(cx, |view| set(&mut view.opts)); }));
    let mut m = menus::shell("tb-setup-menu", crate::design::menu_w::SM, v.popup_room(), cx);
    if view.kind == ViewKind::Kanban {
        let on = query::stack_field(t, view).map(|f| f.id);
        m = m.child(menu_title(label("分组依据")));
        for f in t.fields.iter().filter(|f| matches!(f.ty, FieldType::SingleSelect | FieldType::Person)) {
            let id = f.id;
            m = m.child(pick(format!("tb-stack-{id}"), field_glyph(f.ty), f.name.clone(), on == Some(id), Rc::new(move |o| o.stack = Some(id))));
        }
        return m.into_any_element();
    }
    let (start, end) = query::span_fields(t, view);
    let (start, end) = (start.map(|f| f.id), end.map(|f| f.id));
    let dates = || t.fields.iter().filter(|f| f.ty == FieldType::Date);
    m = m.child(menu_title(label("开始日期")));
    for f in dates() {
        // the end's own field taken as the start: the two change places
        let (id, other) = (f.id, if end == Some(f.id) { start } else { end });
        m = m.child(pick(format!("tb-start-{id}"), field_glyph(f.ty), f.name.clone(), start == Some(id), Rc::new(move |o| (o.date, o.end) = (Some(id), other))));
    }
    m = m.child(menu_rule()).child(menu_title(label("结束日期")));
    for f in dates().filter(|f| start != Some(f.id)) {
        let id = f.id;
        m = m.child(pick(format!("tb-end-{id}"), field_glyph(f.ty), f.name.clone(), end == Some(id), Rc::new(move |o| (o.date, o.end) = (start, Some(id)))));
    }
    m = m.child(pick("tb-end-none".into(), "minus", label("不设结束日期"), end.is_none(), Rc::new(move |o| (o.date, o.end) = (start, None))));
    m = m.child(menu_rule()).child(menu_title(label("时间刻度")));
    for (id, name, scale) in [("tb-scale-day", "按天", Scale::Day), ("tb-scale-week", "按周", Scale::Week), ("tb-scale-month", "按月", Scale::Month)] {
        let was = day_w(view.opts.scale);
        // the day at the left stays there
        m = m.child(menu_item(id, "ft-date", label(name), false).checked(view.opts.scale == scale).on_click(cx.listener(move |v, _, _, cx| { v.scroll.x *= day_w(scale) / was; v.edit_view(cx, |view| view.opts.scale = scale); })));
    }
    m.into_any_element()
}

/// Nothing to go by yet: why, and a button that makes the fields.
fn missing(id: &'static str, why: &str, make: &str, act: fn(&mut Doc, TableId), v: &TableView, cx: &Context<TableView>) -> AnyElement {
    let read_only = v.state.read(cx).read_only;
    div().flex_1().flex().flex_col().items_center().justify_center().gap(px(12.)).text_color(Theme::text_caption()).child(label(why))
        .when(!read_only, |d| d.child(plain_btn(id, label(make)).relative().children(anchor_probe(id)).on_click(cx.listener(move |v, _, _, cx| { let tid = v.table; v.edit(cx, |d| act(d, tid)); }))))
        .into_any_element()
}

// ---- 看板 ----

const COL_W: f32 = 272.;
/// Fields shown on a card under its title: the first of those the view shows. Every card is as tall, so a column draws only the ones in sight.
const CARD_FIELDS: usize = 3;
const FIELD_H: f32 = 26.;
const CARD_GAP: f32 = 8.;

#[derive(Clone)]
struct CardDrag { rec: RecId, title: SharedString }
impl Render for CardDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(COL_W - 32.)).px(px(12.)).py(px(10.)).rounded(px(crate::design::geo().card_r)).bg(crate::theme::raised(Theme::bg_body())).shadow(crate::design::shadow::toast()).opacity(0.96)
            .font_family(crate::theme::ui_family()).text_size(px(text_sm())).text_color(Theme::text()).overflow_hidden().whitespace_nowrap().text_ellipsis().child(ui_text(self.title.clone()))
    }
}

pub(crate) fn title_of(t: &Table, r: &Record) -> String { let s = t.title(r); if s.trim().is_empty() { label("未命名记录") } else { cell::one_line(&s) } }

pub(crate) fn board(v: &TableView, t: &Table, view: &View, cx: &Context<TableView>) -> AnyElement {
    let Some(f) = query::stack_field(t, view) else {
        return missing("tb-make-status", "看板需要按单选字段分组，请先添加一个单选字段", "添加状态字段", |d, tid| {
            let options = [("待办", 9), ("进行中", 0), ("已完成", 1)].map(|(n, color)| fdl_core::table::SelectOption { id: d.base.new_id(), name: label(n), color }).to_vec();
            d.add_field(tid, None, &label("状态"), FieldType::SingleSelect, fdl_core::table::FieldOpts { options, ..Default::default() });
        }, v, cx);
    };
    let shown: Rc<Vec<FieldId>> = Rc::new(t.visible_fields(view).iter().map(|x| x.id).filter(|id| *id != f.id && t.primary().is_none_or(|p| p.id != *id)).take(CARD_FIELDS).collect());
    let handle = crate::design::scroll::handle("tb-board");
    let mut row = div().id("tb-board").size_full().overflow_x_scroll().track_scroll(&handle).flex().gap(px(12.)).p(px(12.));
    for (opt, records) in query::stacked(t, Some(f), &v.result.records) {
        // 未分类 is there only while something is in it
        if opt.is_none() && records.is_empty() { continue }
        row = row.child(column(f, opt, records, shown.clone(), cx));
    }
    div().relative().flex_1().min_h_0().child(row).child(crate::design::scroll::bar("tb-board", &handle, SHEET_R)).into_any_element()
}

fn column(f: &Field, opt: Option<OptId>, records: Vec<usize>, shown: Rc<Vec<FieldId>>, cx: &Context<TableView>) -> AnyElement {
    let (fid, key, n) = (f.id, opt.unwrap_or(0), records.len());
    let name = match opt.and_then(|o| f.option(o)) {
        Some(o) if f.ty == FieldType::Person => person(&o.name, o.color).into_any_element(),
        Some(o) => tag(&o.name, o.color).into_any_element(),
        None => div().text_color(Theme::text_caption()).child(label("未分类")).into_any_element(),
    };
    let cards = uniform_list(SharedString::from(format!("tb-cards-{key}")), n, cx.processor(move |v, range: std::ops::Range<usize>, _, cx| {
        let state = v.state.clone();
        let base = &state.read(cx).doc.base;
        let Some(t) = base.table(v.table) else { return vec![] };
        range.filter_map(|i| t.records.get(*records.get(i)?)).map(|r| card(base, t, r, &shown, (fid, opt), cx)).collect()
    }));
    let probe = anchor_probe(format!("tb-col:{}", opt.and_then(|o| f.option(o)).map_or("", |o| &o.name)));
    div().id(SharedString::from(format!("tb-col-{key}"))).relative().children(probe).flex_none().w(px(COL_W)).h_full().flex().flex_col().rounded(px(crate::design::geo().card_r)).bg(header_bg())
        .drag_over::<CardDrag>(|s, _, _, _| s.bg(crate::design::color::muted()))
        .on_drop(cx.listener(move |v, d: &CardDrag, _, cx| drop_card(v, d.rec, (fid, opt), None, cx)))
        .child(div().flex_none().h(px(40.)).pl(px(12.)).pr(px(8.)).flex().items_center().gap(px(8.)).child(name)
            .child(div().flex_1().text_size(px(text_xs())).text_color(Theme::text_caption()).child(n.to_string()))
            .child(mini_btn(SharedString::from(format!("tb-col-add-{key}")), "plus").on_click(cx.listener(move |v, _, window, cx| v.add_card(opt.map(|o| (fid, Value::Select(vec![o]))).into_iter().collect(), window, cx)))))
        .child(cards.flex_1().min_h_0())
        .into_any_element()
}

fn card(base: &Base, t: &Table, r: &Record, shown: &[FieldId], at: (FieldId, Option<OptId>), cx: &Context<TableView>) -> AnyElement {
    let (rec, title) = (r.id, SharedString::from(title_of(t, r)));
    let lines = shown.iter().filter_map(|id| t.field(*id)).map(|f| div().h(px(FIELD_H)).w_full().flex().items_center().overflow_hidden().text_size(px(text_xs())).child(match r.get(f.id) {
        // a number or a tick stands at a cell's right or middle; on a card it says what it is
        val @ (Value::Bool(_) | Value::Number(_)) if !matches!(f.ty, FieldType::Rating | FieldType::Progress) => div().w_full().flex().items_center().gap(px(6.)).text_color(Theme::text_caption())
            .child(ui_text(f.name.clone())).child(match val { Value::Bool(on) => checkbox(*on).into_any_element(), _ => ui_text(field::display_in(base, f, val)).into_any_element() }).into_any_element(),
        val => cell::value_view(base, f, val, false),
    }));
    // where a card dropped on this one goes: before it, the line over it says
    div().w_full().px(px(8.)).pb(px(CARD_GAP - 2.)).border_t_2().border_color(transparent_black())
        .drag_over::<CardDrag>(|s, _, _, _| s.border_color(ring()))
        .on_drop(cx.listener(move |v, d: &CardDrag, _, cx| drop_card(v, d.rec, at, Some(rec), cx)))
        .child(div().id(("tb-card", rec as usize)).relative().children(anchor_probe(format!("tb-card:{title}"))).w_full().px(px(12.)).py(px(8.)).rounded(px(crate::design::geo().card_r - 2.)).bg(Theme::bg_body()).shadow(crate::design::shadow::frame()).cursor_control().hover(|s| s.bg(Theme::fill_hover()))
            .child(div().h(px(24.)).flex().items_center().font_weight(FontWeight::MEDIUM).child(div().w_full().overflow_hidden().whitespace_nowrap().text_ellipsis().child(ui_text(title.clone()))))
            .children(lines)
            .on_click(cx.listener(move |v, _, window, cx| record::open(v, rec, window, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |v, ev: &MouseDownEvent, _, cx| { cx.stop_propagation(); v.open_popup(ev.position, Popup::CellMenu(rec), cx); }))
            .on_drag(CardDrag { rec, title }, |d, _, _, cx| cx.new(|_| d.clone())))
        .into_any_element()
}

/// A card let go in column `to`, on the card `before` or on the column: one undo step.
fn drop_card(v: &mut TableView, rec: RecId, (fid, to): (FieldId, Option<OptId>), before: Option<RecId>, cx: &mut Context<TableView>) {
    let tid = v.table;
    let vid = v.view;
    v.edit(cx, |d| {
        let Some((old, from, at)) = d.base.table(tid).and_then(|t| {
            let (f, r, view) = (t.field(fid)?, t.record(rec)?, t.view(vid)?);
            let from = match r.get(fid) { Value::Select(ids) => ids.first().copied().filter(|o| f.option(*o).is_some()), _ => None };
            // sorted, the order is the sort's
            Some((r.get(fid).clone(), from, before.filter(|b| *b != rec && view.opts.sorts.is_empty()).and_then(|b| t.index_of(b))))
        }) else { return };
        let moved = from != to && d.set_cells(tid, vec![(rec, fid, query::restacked(&old, to))]);
        match at { Some(at) if moved => { d.move_records_joined(tid, &[rec], at); } Some(at) => { d.move_records(tid, &[rec], at); } None => {} }
    });
}

// ---- 时间线 ----

const TITLE_W: f32 = 220.;
const LINE_H: f32 = 36.;
const HEAD_H: f32 = 48.;
/// Days shown before today when nothing is scrolled.
const BEFORE: f32 = 160.;

fn day_w(s: Scale) -> f32 { match s { Scale::Day => 40., Scale::Week => 18., Scale::Month => 5. } }

/// A block's height in a page: a board's columns scroll inside theirs, a 时间线 grows with its rows as a 表格 does.
pub(crate) fn block_h(v: &TableView, k: ViewKind) -> f32 { if k == ViewKind::Kanban { 480. } else { (HEAD_H + v.result.rows.len().max(4) as f32 * LINE_H).min(INLINE_MAX_ROWS_H) } }

pub(crate) fn timeline(v: &TableView, base: &Base, t: &Table, view: &View, cx: &Context<TableView>) -> AnyElement {
    let (Some(start), end) = query::span_fields(t, view) else {
        return missing("tb-make-dates", "时间线需要日期字段，请先添加开始和结束日期", "添加日期字段", |d, tid| for n in ["开始日期", "结束日期"] {
            d.add_field(tid, None, &label(n), FieldType::Date, field::default_opts(FieldType::Date));
        }, v, cx);
    };
    let (start, end) = (start.id, end.map(|f| f.id));
    let dw = day_w(view.opts.scale);
    let now = field::today();
    let today = now.div_euclid(field::DAY);
    let b = v.body.get();
    let (w, h) = (f32::from(b.size.width).max(1.), f32::from(b.size.height).max(LINE_H));
    let max_y = (v.result.rows.len() as f32 * LINE_H - h).max(0.);
    let (sx, sy) = (v.scroll.x, v.scroll.y.clamp(0., max_y));
    let x_of = move |day: i64| (day - today) as f32 * dw + BEFORE - sx;
    let from = today + ((sx - BEFORE) / dw).floor() as i64;
    let to = from + (w / dw).ceil() as i64 + 1;
    let parts = |day: i64| field::date_parts(day * field::DAY);
    // 1970-01-01 was a Thursday; 0 is Monday
    let weekday = |day: i64| (day + 3).rem_euclid(7);

    let mut months = div().absolute().inset_0().overflow_hidden();
    let mut marks = div().absolute().inset_0().overflow_hidden();
    let mut day = from - parts(from).2 as i64 + 1;
    while day <= to {
        let (y, m, ..) = parts(day);
        let next = fdl_core::time::days_from_civil(if m == 12 { y + 1 } else { y }, m % 12 + 1, 1);
        // the month under the left edge keeps its name in sight, until the next one pushes it out
        let (x, room) = (x_of(day), x_of(next));
        months = months.child(div().absolute().top_0().h(px(24.)).left(px(x.max(0.).min(room - 110.).max(x))).w(px((room - x).min(110.))).px(px(8.)).flex().items_center().whitespace_nowrap().overflow_hidden().text_size(px(text_xs())).text_color(Theme::text()).child(crate::design::calendar::month_title(y, m)));
        marks = marks.child(div().absolute().top_0().bottom_0().left(px(x)).w(px(1.)).bg(line()));
        day = next;
    }
    for day in from..=to {
        let (x, wd) = (x_of(day), weekday(day));
        if dw >= 18. && wd >= 5 { marks = marks.child(div().absolute().top_0().bottom_0().left(px(x)).w(px(dw)).bg(header_bg())); }
        if (dw >= 40. || dw >= 18. && wd == 0) && day != today {
            months = months.child(div().absolute().top(px(24.)).h(px(24.)).left(px(x)).w(px(dw)).flex().items_center().justify_center().text_size(px(text_xs())).text_color(Theme::text_caption()).child(parts(day).2.to_string()));
        }
    }
    let now_x = x_of(today) + dw / 2.;
    months = months.child(div().absolute().top(px(24.)).h(px(24.)).left(px(now_x - 14.)).w(px(28.)).flex().items_center().justify_center()
        .child(div().h(px(18.)).min_w(px(18.)).px(px(4.)).rounded(px(9.)).flex().items_center().justify_center().bg(ring()).text_color(gpui::white()).text_size(px(text_xs())).child(parts(today).2.to_string())));
    marks = marks.child(div().absolute().top_0().bottom_0().left(px(now_x - 0.5)).w(px(1.)).bg(ring()));

    let (mut names, mut bars) = (div().absolute().inset_0().overflow_hidden(), div().absolute().inset_0().overflow_hidden());
    let first = (sy / LINE_H) as usize;
    let paint = query::stack_field(t, view);
    for (i, row) in v.result.rows.iter().enumerate().skip(first).take((h / LINE_H).ceil() as usize + 1) {
        let top = i as f32 * LINE_H - sy;
        let r = match row {
            query::Row::Group(g) => { names = names.child(group_line(t, g, top, cx)); continue }
            query::Row::Record(r) => &t.records[*r],
        };
        let (rec, title) = (r.id, title_of(t, r));
        names = names.child(div().id(("tb-line", rec as usize)).absolute().left_0().right_0().top(px(top)).h(px(LINE_H)).px(px(12.)).flex().items_center().border_b_1().border_color(line()).cursor_control().hover(|s| s.bg(Theme::fill_hover()))
            .child(div().w_full().overflow_hidden().whitespace_nowrap().text_ellipsis().child(ui_text(title.clone())))
            .on_click(cx.listener(move |v, _, window, cx| record::open(v, rec, window, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |v, ev: &MouseDownEvent, _, cx| { cx.stop_propagation(); v.open_popup(ev.position, Popup::CellMenu(rec), cx); })));
        let Some(mut span) = query::span(r, start, end) else { continue };
        if let Some(Drag::Bar { rec: d, part, days, .. }) = v.drag && d == rec { span = query::dragged(span, part, days); }
        let (x, bw) = (x_of(span.0), (span.1 - span.0 + 1) as f32 * dw);
        // out of sight to one side: an arrow there brings it back
        if x + bw < 0. || x > w {
            let left = x + bw < 0.;
            bars = bars.child(div().absolute().top(px(top + 6.)).map(|d| if left { d.left(px(4.)) } else { d.right(px(4.)) })
                .child(mini_btn(("tb-bar-to", rec as usize), if left { "chevron-left" } else { "chevron-right" }).on_click(cx.listener(move |v, _, _, cx| { v.scroll.x = (span.0 - today) as f32 * dw; cx.notify(); }))));
            continue;
        }
        // 填色's colour, else its 单选's
        let slot = query::row_color(base, t, r, view, now).or_else(|| match (paint, paint.map(|f| r.get(f.id))) { (Some(f), Some(Value::Select(ids))) => ids.first().and_then(|o| f.option(*o)).map(|o| o.color), _ => None });
        let (fill, ink) = tag_colors(slot.unwrap_or(0));
        let press = move |part: BarPart| cx.listener(move |v: &mut TableView, ev: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            v.drag = Some(Drag::Bar { rec, part, x0: f32::from(ev.position.x), per: dw, days: 0, moved: false });
            cx.notify();
        });
        let probe = anchor_probe(format!("tb-bar:{title}"));
        let edge = |name: &'static str, part: BarPart| div().id((name, rec as usize)).absolute().top_0().bottom_0().w(px(6.)).cursor_ew_resize().on_mouse_down(MouseButton::Left, press(part));
        bars = bars.child(div().id(("tb-bar", rec as usize)).absolute().top(px(top + 5.)).h(px(LINE_H - 10.)).left(px(x + 1.)).w(px((bw - 2.).max(4.))).rounded(px(6.)).bg(fill).text_color(ink).text_size(px(text_xs())).flex().items_center().cursor_control()
            .children(probe)
            .child(div().w_full().px(px(8.)).overflow_hidden().whitespace_nowrap().text_ellipsis().when(bw >= 48., |d| d.child(ui_text(title))))
            .on_mouse_down(MouseButton::Left, press(BarPart::Move))
            .when(end.is_some(), |d| d.child(edge("tb-bar-start", BarPart::Start).left_0()).child(edge("tb-bar-end", BarPart::End).right_0())));
    }
    let set = v.body.clone();
    let frame = !v.full;
    div().id("tb-timeline").flex_1().min_h_0().flex().flex_col().when(frame, |d| d.rounded(px(frame_r())).overflow_hidden().border_1().border_color(line()))
        .child(div().flex_none().h(px(HEAD_H)).flex().border_b_1().border_color(line())
            .child(div().flex_none().w(px(TITLE_W)).h_full().px(px(8.)).flex().items_center().border_r_1().border_color(line())
                .child(ghost_btn("tb-today", "ft-date", label("今天")).on_click(cx.listener(|v, _, _, cx| { v.scroll.x = 0.; cx.notify(); }))))
            .child(div().relative().flex_1().min_w_0().h_full().child(months)))
        .child(div().flex_1().min_h_0().flex()
            .child(div().relative().flex_none().w(px(TITLE_W)).h_full().border_r_1().border_color(line()).child(names))
            .child(div().relative().flex_1().min_w_0().h_full()
                .child(canvas(move |b, window, _| if set.replace(b).size != b.size { window.refresh() }, |_, _, _, _| {}).absolute().inset_0())
                .child(marks).child(bars)
                .when(v.result.records.is_empty(), |d| d.child(div().absolute().left_0().right_0().top(px(48.)).flex().justify_center().text_color(Theme::text_placeholder()).child(label("没有符合筛选条件的记录"))))))
        .on_scroll(cx.listener(move |v, ev: &ScrollEvent, _, cx| {
            let d = ev.delta.pixel_delta(px(20.));
            let (mut dx, mut dy) = (f32::from(d.x), f32::from(d.y));
            if ev.modifiers.shift && dx == 0. { (dx, dy) = (dy, 0.); }
            // time has no end to scroll to; past the last row, the page takes the wheel
            let at = point(v.scroll.x - dx, (v.scroll.y.min(max_y) - dy).clamp(0., max_y));
            if at == v.scroll { return }
            v.scroll = at;
            cx.stop_propagation();
            cx.notify();
        }))
        .into_any_element()
}

fn group_line(t: &Table, g: &query::Group, top: f32, cx: &Context<TableView>) -> AnyElement {
    let key = g.key.clone();
    div().id(SharedString::from(format!("tb-line-group-{}", g.key))).absolute().left_0().right_0().top(px(top)).h(px(LINE_H)).pl(px(12. + g.level as f32 * GROUP_INDENT)).pr(px(8.)).flex().items_center().gap(px(6.))
        .bg(header_bg()).border_b_1().border_color(line()).cursor_control()
        .child(icon(if g.folded { "triangle-right" } else { "triangle-down" }, 10., Theme::text_caption()))
        .child(grid::group_label(t, g))
        .child(div().flex_none().text_size(px(text_xs())).text_color(Theme::text_placeholder()).child(g.count.to_string()))
        .on_click(cx.listener(move |v, _, _, cx| v.toggle_fold(&key, cx)))
        .into_any_element()
}

/// The bar let go: its days written, or, not moved, its record opened.
pub(crate) fn drop_bar(v: &mut TableView, rec: RecId, part: BarPart, days: i64, moved: bool, window: &mut Window, cx: &mut Context<TableView>) {
    if !moved { return if part == BarPart::Move { record::open(v, rec, window, cx) } }
    let (tid, vid) = (v.table, v.view);
    v.edit(cx, |d| {
        let Some(cells) = d.base.table(tid).and_then(|t| {
            let (start, end) = query::span_fields(t, t.view(vid)?);
            Some(query::dragged_cells(t.record(rec)?, start?.id, end.map(|f| f.id), part, days))
        }) else { return };
        if !cells.is_empty() { d.set_cells(tid, cells); }
    });
}
