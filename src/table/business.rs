//! A CRM & ERP file over the whole pane (`fdl_core::table::biz` is what it knows): the tabs of its
//! tables, 总览 (the pipeline and the money at a glance), and in 记录详情 the next steps of a record and
//! the lines of a quotation, order or invoice. The tables themselves are the grid and the 看板 as ever.

use super::style::*;
use super::*;
use crate::design::{ButtonSize, Card, CardContent, CardHeader};
use crate::devtools::anchor_probe;
use crate::l10n::label;
use crate::ui::{TipExt, ui_text};
use biz::Act;

/// Invoiced and spent: the first two of the validated chart pair, light and dark (dataviz palette slots 1, 2).
fn series() -> [Hsla; 2] { if crate::theme::dark() { [crate::theme::c(0x338ced), crate::theme::c(0xe76624)] } else { [crate::theme::c(0x257de0), crate::theme::c(0xf47230)] } }

/// The file is a CRM & ERP one, shown with its tabs.
pub(crate) fn on(v: &TableView, base: &Base) -> bool { v.full && biz::is(base) }

fn t(key: &str) -> TableId { biz::id(key) }

impl TableView {
    pub(crate) fn show_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        self.overview = true;
        if self.standalone { let path = self.state.read(cx).path.clone(); cx.default_global::<Hub>().1.remove(&path); }
        cx.notify();
    }

    pub(crate) fn show_table(&mut self, table: TableId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.state.read(cx).doc.base.table(table).and_then(|t| t.views.first()).map(|v| v.id) else { return };
        self.leave(window, cx);
        (self.table, self.overview) = (table, false);
        self.show_view(view, window, cx);
    }

    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_popup(window, cx);
        record::close(self, window, cx);
        self.commit_edit(true, window, cx);
        self.clear_selection();
        self.focus(window, cx);
    }

    /// Record `r` of `table`, on its table with its details open.
    pub(crate) fn jump(&mut self, table: TableId, r: RecId, window: &mut Window, cx: &mut Context<Self>) {
        if self.table != table || self.overview { self.show_table(table, window, cx); }
        self.sync_now(cx);
        record::open(self, r, window, cx);
    }

    fn act(&mut self, table: TableId, r: RecId, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.read(cx).read_only { return; }
        record::commit(self, true, window, cx);
        match act {
            Act::Print => {
                let doc = biz::document(&self.state.read(cx).doc.base, table, r);
                if let Some(doc) = doc && let Some(id) = notes::file(self, &doc, cx) { cx.emit(TableEvent::OpenNote(id)); }
            }
            Act::Line => self.pick_item(table, r, window, cx),
            _ => if let Some((to, rec)) = self.edit(cx, |d| biz::run(d, table, r, act, field::today())) && !self.overview { self.jump(to, rec, window, cx); },
        }
    }

    /// 添加明细: what the line is of, from the catalog, or an empty one to fill in.
    fn pick_item(&mut self, table: TableId, r: RecId, window: &mut Window, cx: &mut Context<Self>) {
        let items: Vec<(RecId, String)> = self.state.read(cx).doc.base.table(t("catalog")).map(|t| t.records.iter().map(|r| (r.id, views::title_of(t, r))).collect()).unwrap_or_default();
        let from = self.anchors.borrow().get("tb-biz-line").copied().unwrap_or_default();
        let blank = move |v: &mut TableView, window: &mut Window, cx: &mut Context<TableView>| if let Some(l) = v.edit(cx, |d| biz::add_line(d, table, r, None)) && let Some((lines, _)) = biz::lines_of(table) { v.jump(lines, l, window, cx); };
        if items.is_empty() { return blank(self, window, cx); }
        let rows = items.iter().map(|(_, n)| DropItem::new(n.clone())).chain([DropItem::new(label("空白明细")).glyph("plus")]).collect();
        self.open_dropdown(from, 260., rows, move |v, i, window, cx| match items.get(i) { Some((item, _)) => { v.edit(cx, |d| biz::add_line(d, table, r, Some(*item))); } None => blank(v, window, cx) }, cx);
    }
}

// ---- the tabs ----

pub(crate) fn tabs(v: &TableView, base: &Base, cx: &Context<TableView>) -> AnyElement {
    let handle = crate::design::scroll::handle("tb-tabs");
    let mut row = div().id("tb-tabs").flex_none().h(px(40.)).px(px(12.)).flex().items_center().gap(px(2.)).overflow_x_scroll().track_scroll(&handle).border_b_1().border_color(line())
        .child(crate::design::Button::ghost("tb-tab-overview").relative().children(anchor_probe("tb-tab:overview")).label(label("总览")).selected(v.overview).on_click(cx.listener(|v, _, window, cx| v.show_overview(window, cx))));
    for t in &base.tables {
        let (id, on) = (t.id, !v.overview && t.id == v.table);
        if biz::is_lines(id) && !on { continue }
        // sales & finance after the customers, the catalog last
        if matches!(biz::key(id), Some("leads" | "quotes" | "catalog")) { row = row.child(div().flex_none().w(px(1.)).h(px(16.)).mx(px(4.)).bg(line())); }
        row = row.child(div().flex_none().child(crate::design::Button::ghost(("tb-tab", id as usize)).relative().children(anchor_probe(format!("tb-tab:{}", biz::key(id).unwrap_or(&t.name)))).label(t.name.clone()).selected(on)
            .on_click(cx.listener(move |v, _, window, cx| v.show_table(id, window, cx)))));
    }
    row.into_any_element()
}

// ---- 记录详情 ----

fn act_button(table: TableId, r: RecId, act: Act, first: bool, cx: &Context<TableView>) -> crate::design::Button {
    let id = SharedString::from(format!("tb-act-{}-{r}", act.key()));
    let b = if first { crate::design::Button::primary(id) } else { crate::design::Button::outline(id) };
    b.sized(ButtonSize::Sm).label(label(act.label())).relative().children(anchor_probe(format!("tb-act:{}", act.key()))).on_click(cx.listener(move |v, _, window, cx| v.act(table, r, act, window, cx)))
}

/// What can be done with the record next. 添加明细 is by the lines.
pub(crate) fn steps(v: &TableView, base: &Base, r: RecId, cx: &Context<TableView>) -> Option<AnyElement> {
    if !on(v, base) || v.state.read(cx).read_only { return None; }
    let print = notes::allowed(v, cx);
    let acts: Vec<Act> = biz::acts(base, v.table, r).into_iter().filter(|a| *a != Act::Line && (*a != Act::Print || print)).collect();
    if acts.is_empty() { return None; }
    Some(div().px(px(24.)).pb(px(12.)).flex().flex_wrap().gap(px(8.)).children(acts.into_iter().enumerate().map(|(i, a)| act_button(v.table, r, a, i == 0, cx))).into_any_element())
}

/// The lines of a quotation, order or invoice, each a click from its own details.
pub(crate) fn lines(v: &TableView, base: &Base, r: &Record, cx: &Context<TableView>) -> Option<AnyElement> {
    if !on(v, base) { return None; }
    let (table, link) = biz::lines_of(v.table)?;
    let lt = base.table(table)?;
    let key = biz::key(table)?;
    let cell = |l: &Record, f: &str| lt.field(t(&format!("{key}.{f}"))).map(|f| field::display_in(base, f, l.get(f.id))).unwrap_or_default();
    let ids = match r.get(link) { Value::Links(l) => l.clone(), _ => vec![] };
    let caption = |d: Div| d.text_size(px(text_xs())).text_color(Theme::text_caption());
    let rows = ids.iter().filter_map(|id| lt.record(*id)).map(|l| {
        let id = l.id;
        div().id(("tb-line", id as usize)).relative().children(anchor_probe(format!("tb-line:{}", cell(l, "name")))).px(px(12.)).py(px(8.)).flex().items_center().gap(px(12.)).border_t_1().border_color(line()).cursor_control().hover(|s| s.bg(Theme::fill_hover()))
            .child(div().flex_1().min_w_0().flex().flex_col()
                .child(div().overflow_hidden().whitespace_nowrap().text_ellipsis().child(ui_text(views::title_of(lt, l))))
                .child(caption(div()).child(ui_text({ let off = cell(l, "discount"); format!("{} × {}{}", cell(l, "qty"), cell(l, "price"), if off.is_empty() || off == "0" { String::new() } else { format!(" · −{off}%") }) }))))
            .child(div().flex_none().child(ui_text(cell(l, "net"))))
            .on_click(cx.listener(move |v, _, window, cx| v.jump(table, id, window, cx)))
    }).collect::<Vec<_>>();
    let add = biz::acts(base, v.table, r.id).contains(&Act::Line) && !v.state.read(cx).read_only;
    let none = rows.is_empty();
    Some(div().px(px(24.)).pb(px(12.)).child(div().rounded(px(crate::design::geo().card_r)).border_1().border_color(line()).overflow_hidden().flex().flex_col()
        .child(div().pl(px(12.)).pr(px(6.)).h(px(36.)).flex().items_center().justify_between().font_weight(FontWeight::MEDIUM).child(label("明细"))
            .when(add, |d| { let (table, r) = (v.table, r.id); d.child(div().relative().child(v.anchor("tb-biz-line")).children(anchor_probe("tb-act:line")).child(ghost_btn("tb-biz-line", "plus", label(Act::Line.label())).sized(ButtonSize::Sm).on_click(cx.listener(move |v, _, window, cx| v.act(table, r, Act::Line, window, cx))))) }))
        .children(rows)
        .when(none, |d| d.child(caption(div()).px(px(12.)).pb(px(12.)).child(label("还没有明细")))))
        .into_any_element())
}

/// A 关联 value in 记录详情: each record a chip that goes to it. The box around still edits which.
pub(crate) fn links(v: &TableView, base: &Base, f: &Field, val: &Value, cx: &Context<TableView>) -> Option<AnyElement> {
    let (true, Some(table), Value::Links(ids)) = (on(v, base), f.opts.link_table, val) else { return None };
    let other = base.table(table)?;
    // a customer of years: the table shows them all
    const MOST: usize = 12;
    let chips = ids.iter().filter_map(|id| other.record(*id)).take(MOST).map(|r| {
        let id = r.id;
        div().id(("tb-go", id as usize)).relative().children(anchor_probe(format!("tb-go:{}", views::title_of(other, r)))).cursor_control().child(link_chip(&views::title_of(other, r)))
            .on_click(cx.listener(move |v, _, window, cx| { cx.stop_propagation(); v.jump(table, id, window, cx); }))
    });
    Some(div().w_full().flex().flex_wrap().items_center().gap(px(4.)).children(chips).when(ids.len() > MOST, |d| d.child(div().text_color(Theme::text_caption()).child(format!("+{}", ids.len() - MOST)))).into_any_element())
}

// ---- 总览 ----

pub(crate) fn overview(v: &TableView, base: &Base, cx: &Context<TableView>) -> AnyElement {
    let today = field::today();
    let k = biz::kpis(base, today);
    let money = |n: f64| biz::money(base, n);
    let read_only = v.state.read(cx).read_only;
    let handle = crate::design::scroll::handle("tb-overview");
    let heading = |s: &str| div().pt(px(8.)).text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(label(s));
    let cards = || div().w_full().flex().flex_wrap().gap(px(16.));
    let stat = |id: &'static str, name: &str, value: String, note: Option<String>| Card::new(id).small().flex_1().min_w(px(170.)).child(CardContent::new().small().flex().flex_col().gap(px(4.))
        .child(div().text_color(Theme::text_caption()).child(label(name)))
        .child(div().text_size(px(20.)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().child(ui_text(value)))
        .child(div().h(px(18.)).overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(text_xs())).text_color(Theme::text_caption()).children(note)));
    let panel = |id: &'static str, title: &str, body: AnyElement| Card::new(id).small().flex_1().min_w(px(320.)).child(CardHeader::new(label(title)).small()).child(CardContent::new().small().child(body));
    let bar = |share: f64, color: Hsla| div().flex_1().h(px(8.)).rounded(px(4.)).bg(crate::design::color::accent()).child(div().h_full().rounded(px(4.)).bg(color).w(relative(share.clamp(0., 1.) as f32)));

    let mut page = div().w_full().max_w(px(1080.)).mx_auto().px(px(24.)).py(px(16.)).flex().flex_col().gap(px(16.));
    if biz::is_empty(base) {
        page = page.child(Card::new("tb-biz-empty").padded().child(CardHeader::new(label("从添加第一条线索或商机开始")).description(label("线索转为商机，再到报价、订单、发票和收款，每一步都从上一步生成。也可以先放入示例数据看看，一次撤销就能清掉。")))
            .child(CardContent::new().flex().gap(px(8.)).when(!read_only, |d| d
                .child(primary_btn("tb-biz-first", label("添加线索")).relative().children(anchor_probe("tb-biz-first")).on_click(cx.listener(|v, _, window, cx| { v.show_table(t("leads"), window, cx); v.add_to_view(window, cx); })))
                .child(plain_btn("tb-biz-sample", label("放入示例数据")).relative().children(anchor_probe("tb-biz-sample")).on_click(cx.listener(|v, _, window, cx| { v.focus(window, cx); v.edit(cx, |d| biz::sample(d, field::today())); }))))));
    }

    page = page.child(heading("客户")).child(cards()
        .child(stat("tb-k-open", "进行中的商机", money(k.open), None))
        .child(stat("tb-k-weighted", "加权预测", money(k.weighted), Some(label("金额 × 概率"))))
        .child(stat("tb-k-won", "本月赢单", money(k.won_month), None))
        .child(stat("tb-k-rate", "赢单率", k.win_rate.map_or("–".into(), |r| format!("{:.0}%", r * 100.)), None)));
    let most = k.stages.iter().map(|s| s.amount).fold(0., f64::max).max(1.);
    let funnel = div().flex().flex_col().gap(px(10.)).children(k.stages.iter().map(|s| div().flex().items_center().gap(px(12.))
        .child(div().flex_none().w(px(110.)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(ui_text(s.name.clone())))
        // one measure, one colour; the stage is the row
        .child(bar(s.amount / most, series()[0]))
        .child(div().flex_none().w(px(24.)).flex().justify_end().text_color(Theme::text_caption()).child(s.count.to_string()))
        .child(div().flex_none().w(px(110.)).flex().justify_end().child(ui_text(money(s.amount)))))).into_any_element();
    page = page.child(cards().child(panel("tb-p-funnel", "销售管道", funnel))
        .child(panel("tb-p-due", "到期的跟进", list(v, base, "activities", &k.followups, &["due", "company"], Some(Act::Done), "没有到期的跟进", cx))));

    page = page.child(heading("销售与财务")).child(cards()
        .child(stat("tb-k-invoiced", "本月开票", money(k.invoiced), None)).child(stat("tb-k-collected", "本月收款", money(k.collected), None))
        .child(stat("tb-k-owed", "应收未收", money(k.owed), None)).child(stat("tb-k-spent", "本月费用", money(k.spent), None))
        .child(stat("tb-k-net", "本月净现金", money(k.net), Some(label("收款 − 已付费用")))));
    let aging = div().flex().flex_col().gap(px(10.)).children(["未到期", "逾期 1–30 天", "逾期 31–60 天", "逾期 60 天以上"].into_iter().zip(k.aging).map(|(name, n)| div().flex().items_center().gap(px(12.))
        .child(div().flex_none().w(px(130.)).child(label(name)))
        .child(bar(n / k.aging.iter().copied().fold(0., f64::max).max(1.), series()[0]))
        .child(div().flex_none().w(px(110.)).flex().justify_end().child(ui_text(money(n)))))).into_any_element();
    page = page.child(cards().child(panel("tb-p-months", "开票与费用", months(&k.months, &money))).child(panel("tb-p-aging", "应收账龄", aging)));
    page = page.child(cards()
        .child(panel("tb-p-late", "逾期发票", list(v, base, "invoices", &k.overdue, &["company", "due", "balance"], Some(Act::Pay), "没有逾期的发票", cx)))
        .child(panel("tb-p-pending", "待审批费用", list(v, base, "expenses", &k.pending, &["category", "total"], Some(Act::Approve), "没有待审批的费用", cx))));
    div().relative().flex_1().min_h_0()
        .child(div().id("tb-overview").size_full().overflow_y_scroll().track_scroll(&handle).child(page))
        .child(crate::design::scroll::bar("tb-overview", &handle, SHEET_R)).into_any_element()
}

/// Two columns a month, their figures under the pointer.
fn months(months: &[(i64, f64, f64)], money: &dyn Fn(f64) -> String) -> AnyElement {
    const H: f32 = 140.;
    let most = months.iter().map(|m| m.1.max(m.2)).fold(0., f64::max).max(1.);
    let names = ["开票", "费用"];
    let col = |n: f64, i: usize| div().w(px(16.)).h(px((n / most) as f32 * H)).when(n > 0., |d| d.min_h(px(2.))).rounded_t(px(4.)).bg(series()[i]);
    let plot = div().w_full().flex().children(months.iter().enumerate().map(|(i, (at, a, b))| {
        let (y, m, ..) = field::date_parts(*at);
        let tip = format!("{y}-{m:02} · {} {} · {} {}", label(names[0]), money(*a), label(names[1]), money(*b));
        div().id(("tb-month", i)).flex_1().flex().flex_col().items_center().gap(px(6.)).rounded(px(6.)).hover(|s| s.bg(crate::design::color::muted_half()))
            .child(div().h(px(H)).flex().items_end().gap(px(2.)).child(col(*a, 0)).child(col(*b, 1)))
            .child(div().w_full().border_t_1().border_color(line()).pt(px(4.)).flex().justify_center().text_size(px(text_xs())).text_color(Theme::text_caption()).child(format!("{y}-{m:02}")))
            .tip(&tip, None)
    }));
    let legend = div().flex().gap(px(16.)).text_size(px(text_xs())).text_color(Theme::text_caption()).children((0..2).map(|i| div().flex().items_center().gap(px(6.)).child(div().size(px(8.)).rounded(px(2.)).bg(series()[i])).child(label(names[i]))));
    div().flex().flex_col().gap(px(12.)).child(legend).child(plot).into_any_element()
}

/// The first of `ids`, each a click from its details, with the step that settles it.
fn list(v: &TableView, base: &Base, key: &'static str, ids: &[RecId], show: &[&str], act: Option<Act>, none: &str, cx: &Context<TableView>) -> AnyElement {
    const MOST: usize = 6;
    let caption = || div().text_size(px(text_xs())).text_color(Theme::text_caption());
    let Some(tb) = base.table(t(key)).filter(|_| !ids.is_empty()) else { return caption().child(label(none)).into_any_element() };
    let edits = !v.state.read(cx).read_only;
    let rows = ids.iter().take(MOST).filter_map(|id| tb.record(*id)).map(|r| {
        let id = r.id;
        let about = show.iter().filter_map(|f| tb.field(t(&format!("{key}.{f}")))).map(|f| field::display_in(base, f, r.get(f.id))).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        div().id((key, id as usize)).mx(px(-8.)).px(px(8.)).py(px(6.)).rounded(px(6.)).flex().items_center().gap(px(12.)).cursor_control().hover(|s| s.bg(Theme::fill_hover()))
            .child(div().flex_1().min_w_0().child(div().overflow_hidden().whitespace_nowrap().text_ellipsis().child(ui_text(views::title_of(tb, r)))).child(caption().overflow_hidden().whitespace_nowrap().text_ellipsis().child(ui_text(about))))
            .when_some(act.filter(|_| edits), |d, a| d.child(act_button(tb.id, id, a, false, cx).on_click(cx.listener(move |v, _, window, cx| {
                cx.stop_propagation();
                // money taken is looked at before it counts: its record opens with the balance filled in
                if a == Act::Pay { v.jump(t(key), id, window, cx); }
                v.act(t(key), id, a, window, cx);
            }))))
            .on_click(cx.listener(move |v, _, window, cx| v.jump(t(key), id, window, cx)))
    });
    div().flex().flex_col().children(rows).when(ids.len() > MOST, |d| d.child(caption().pt(px(6.)).child(format!("+{}", ids.len() - MOST)))).into_any_element()
}
