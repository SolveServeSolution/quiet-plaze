//! `quiet biz …`: a CRM & ERP file (新建 › 客户与业务) from the command line. Its records are ordinary
//! rows (`quiet table`); what is here is what the app's buttons do with them, the figures of its
//! 总览, and a quotation or invoice as text (`fdl_core::api::table::biz` does the work).

use fdl_core::api::convert::markdown;
use fdl_core::api::table::{RecId, TableId, biz, field};
use serde_json::{Value, json};

use crate::fail::{R, fail};
use crate::session::{Session, arg};
use crate::tables::row_id;

/// The words that are steps, not a document's name.
pub(crate) fn act(word: &str) -> Option<biz::Act> { biz::Act::ALL.iter().copied().find(|a| a.key() == word) }

impl Session {
    fn open_biz(&mut self, a: &Value) -> R<usize> {
        let (k, _) = self.open_table(a)?;
        if !biz::is(&self.tables[k].doc.base) { return Err(fail("bad_kind", format!("{} is not a CRM & ERP file: `quiet biz new TITLE` makes one", self.tables[k].src))); }
        Ok(k)
    }

    /// The record `a.row` names, and its table: ids don't say which, so the one the step can be done to.
    fn biz_row(&self, k: usize, a: &Value, act: biz::Act) -> R<(TableId, RecId)> {
        let base = &self.tables[k].doc.base;
        let row = arg(a, "row").ok_or_else(|| fail("usage", "which row? `quiet table DOC --table Deals` lists them"))?;
        let id = row_id(row)?;
        let has: Vec<TableId> = base.tables.iter().filter(|t| t.record(id).is_some()).map(|t| t.id).collect();
        if has.is_empty() { return Err(fail("not_found", format!("no row {row}"))); }
        if let Some(t) = has.iter().find(|t| biz::acts(base, **t, id).contains(&act)) { return Ok((*t, id)); }
        let can: Vec<&str> = has.iter().flat_map(|t| biz::acts(base, *t, id)).map(|a| a.key()).collect();
        Err(fail("bad_args", format!("{row} can't be done `{}` as it stands; it can: {}", act.key(), if can.is_empty() { "nothing".into() } else { can.join(", ") })))
    }

    /// The figures of the 总览.
    pub(crate) fn biz(&mut self, a: &Value) -> R<Value> {
        let k = self.open_biz(a)?;
        let base = &self.tables[k].doc.base;
        let f = biz::kpis(base, field::today());
        let refs = |table: &str, ids: &[RecId]| { let t = base.table(biz::id(table)); ids.iter().map(|id| json!({ "row": format!("r{id}"), "title": t.and_then(|t| Some(t.title(t.record(*id)?))) })).collect::<Vec<_>>() };
        Ok(json!({
            "src": self.tables[k].src,
            "open_pipeline": f.open, "weighted_forecast": f.weighted, "won_this_month": f.won_month, "win_rate": f.win_rate,
            "stages": f.stages.iter().map(|s| json!({ "stage": s.name, "deals": s.count, "amount": s.amount })).collect::<Vec<_>>(),
            "invoiced_this_month": f.invoiced, "collected_this_month": f.collected, "expenses_this_month": f.spent, "net_cash_this_month": f.net,
            "outstanding": f.owed, "aging": { "not_due": f.aging[0], "1-30": f.aging[1], "31-60": f.aging[2], "over_60": f.aging[3] },
            "months": f.months.iter().map(|(at, inv, exp)| json!({ "month": &field::iso(*at, false)[..7], "invoiced": inv, "expenses": exp })).collect::<Vec<_>>(),
            "followups_due": refs("activities", &f.followups), "overdue_invoices": refs("invoices", &f.overdue), "expenses_to_approve": refs("expenses", &f.pending),
        }))
    }

    /// One step (`act`) for one record (`row`): the record it made or changed.
    pub(crate) fn biz_act(&mut self, a: &Value) -> R<Value> {
        let word = arg(a, "act").unwrap_or_default();
        let act = act(word).filter(|a| *a != biz::Act::Print).ok_or_else(|| fail("bad_args", format!("no step {word:?}")))?;
        let k = self.open_biz(a)?;
        let (t, r) = self.biz_row(k, a, act)?;
        let done = if act == biz::Act::Line {
            let base = &self.tables[k].doc.base;
            let item = arg(a, "item").map(|want| {
                let cat = base.table(biz::id("catalog"));
                let named = cat.and_then(|c| c.records.iter().find(|r| c.title(r).eq_ignore_ascii_case(want.trim()) || row_id(want).is_ok_and(|id| id == r.id))).map(|r| r.id);
                named.ok_or_else(|| fail("not_found", format!("no catalog item {want:?}")))
            }).transpose()?;
            biz::add_line(&mut self.tables[k].doc, t, r, item).and_then(|l| Some((biz::lines_of(t)?.0, l)))
        } else { biz::run(&mut self.tables[k].doc, t, r, act, field::today()) };
        let (to, made) = done.ok_or_else(|| fail("bad_args", format!("{word} could not be done")))?;
        let open = &mut self.tables[k];
        let (table, title) = open.doc.base.table(to).map(|t| (t.name.clone(), t.record(made).map(|r| t.title(r)).unwrap_or_default())).unwrap_or_default();
        open.log.push(format!("~ {word} r{r} → {table} {title}"));
        Ok(json!({ "src": open.src, "act": word, "table": table, "row": format!("r{made}"), "title": title }))
    }

    /// A quotation, order or invoice as Markdown.
    pub(crate) fn biz_print(&mut self, a: &Value) -> R<Value> {
        let k = self.open_biz(a)?;
        let (t, r) = self.biz_row(k, a, biz::Act::Print)?;
        let doc = biz::document(&self.tables[k].doc.base, t, r).ok_or_else(|| fail("bad_args", "nothing to print"))?;
        Ok(json!({ "title": doc.title.text, "text": markdown::export(&doc, &Default::default()).text }))
    }
}
