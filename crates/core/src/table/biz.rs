//! CRM & ERP: a base of fourteen linked tables (客户、商机、报价、订单、发票、收款、费用…), the steps
//! that carry a record from one to the next, the figures of the overview, and a quotation or invoice
//! as a page to print.
//!
//! What the code goes by is ids, not names: every table, field and option of the template has the id
//! its key hashes to (`id("deals.stage.Won")`), so renaming or translating one breaks nothing, and a
//! file is one of these when it has those tables. Whatever was deleted is done without.
//! The formulas do read option names: `Issued` and `Void` renamed stop an invoice's balance.

use super::ops::{BaseOp, Doc, Op};
use crate::model::{Align, Block, BlockKind, Document, RichText, TableCell};
use crate::table_model::*;

const DAY: i64 = 86_400_000;
/// Days until an issued invoice is due, and a quotation runs out.
const TERM: i64 = 30;

/// The id of a table (`deals`), a field (`deals.stage`), an option (`deals.stage.Won`) or a view (`deals/board`).
pub const fn id(key: &str) -> u64 {
    let (b, mut h, mut i) = (key.as_bytes(), 0xcbf2_9ce4_8422_2325u64, 0);
    while i < b.len() { h = (h ^ b[i] as u64).wrapping_mul(0x0100_0000_01b3); i += 1; }
    // FNV-1a cut to what an id may be (`ID_LIMIT`)
    h >> 11 | 1
}

/// What a column of the template is.
enum D {
    Text, Date, Day, Money, Num(&'static str), Share(&'static str), Check, Url, Phone, Email, Place, Note, Files, People,
    No(&'static str),
    /// Choices with their colours (`design::chip`: 0 blue, 1 lime, 2 yellow, 4 rose, 6 purple, 9 grey), and the one a new record starts on.
    Pick(&'static [(&'static str, u8)], &'static str),
    /// Records of the table whose field (the other side) is named, many or one.
    Many(&'static str), One(&'static str),
    /// The sum, over the records of link `.0`, of their `.1`.
    Sum(&'static str, &'static str),
    Money2(&'static str), Calc(&'static str),
}
use D::*;

/// key, name, the choice its board stacks by, whether the board comes first, fields.
type T = (&'static str, &'static str, &'static str, bool, &'static [(&'static str, &'static str, D)]);

const NET: &str = "ROUND({Qty} * {Unit price} * (1 - {Discount %} / 100), 2)";
const TAX: &str = "{Net amount} * {Tax %} / 100";
const TOTAL: &str = "ROUND({Subtotal} + {Tax}, 2)";

macro_rules! lines { ($doc:literal, $key:literal, $of:literal, $items:literal) => { &[
    ("name", "Description", Text), ($key, $doc, One($of)), ("item", "Item", One($items)), ("qty", "Qty", Num("1")), ("price", "Unit price", Money),
    ("discount", "Discount %", Num("")), ("tax_rate", "Tax %", Num("7")), ("net", "Net amount", Money2(NET)), ("tax", "Tax amount", Money2(TAX)),
] } }

const TABLES: &[T] = &[
    ("leads", "Leads", "status", false, &[
        ("name", "Name", Text), ("company", "Company name", Text), ("value", "Estimated value", Money),
        ("status", "Status", Pick(&[("New", 9), ("Contacted", 0), ("Qualified", 6), ("Unqualified", 4), ("Converted", 1)], "New")),
        ("source", "Source", Pick(&[("Web", 0), ("Referral", 1), ("Event", 6), ("Inbound", 2), ("Outbound", 9)], "")),
        ("email", "Email", Email), ("phone", "Phone", Phone), ("owner", "Owner", People), ("deal", "Deal", One("deals.lead")), ("no", "Lead no.", No("LEAD-")), ("note", "Notes", Note),
    ]),
    ("deals", "Deals", "stage", true, &[
        ("name", "Deal", Text), ("company", "Company", One("companies.deals")), ("amount", "Amount", Money), ("close", "Expected close", Date),
        ("stage", "Stage", Pick(&[("Discovery", 9), ("Qualification", 0), ("Proposal", 6), ("Negotiation", 2), ("Won", 1), ("Lost", 4)], "Discovery")),
        ("chance", "Probability", Share("20")), ("weighted", "Weighted value", Money2("ROUND({Amount} * {Probability}, 2)")), ("contact", "Contact", One("contacts.deals")), ("owner", "Owner", People),
        ("lead", "Lead", One("leads.deal")), ("quotes", "Quotations", Many("quotes.deal")), ("activities", "Activities", Many("activities.deal")), ("no", "Deal no.", No("DEAL-")), ("note", "Proposal & docs", Note),
    ]),
    ("companies", "Companies", "", false, &[
        ("name", "Name", Text), ("type", "Type", Pick(&[("Customer", 1), ("Prospect", 0), ("Partner", 6), ("Vendor", 9), ("Our company", 2)], "Prospect")),
        ("owner", "Owner", People), ("phone", "Phone", Phone), ("email", "Email", Email), ("website", "Website", Url), ("address", "Address", Place),
        ("tax_id", "Tax ID", Text), ("bank", "Bank details", Text),
        ("owed", "Outstanding", Sum("companies.invoices", "invoices.balance")),
        ("contacts", "Contacts", Many("contacts.company")), ("deals", "Deals", Many("deals.company")), ("activities", "Activities", Many("activities.company")),
        ("quotes", "Quotations", Many("quotes.company")), ("orders", "Sales orders", Many("orders.company")), ("invoices", "Invoices", Many("invoices.company")),
        ("expenses", "Expenses", Many("expenses.vendor")), ("note", "Account note", Note),
    ]),
    ("contacts", "Contacts", "", false, &[
        ("name", "Full name", Text), ("company", "Company", One("companies.contacts")), ("role", "Role", Text), ("email", "Email", Email), ("phone", "Phone", Phone),
        ("deals", "Deals", Many("deals.contact")), ("activities", "Activities", Many("activities.contact")), ("note", "Notes", Note),
    ]),
    ("activities", "Activities", "", false, &[
        ("name", "Subject", Text), ("type", "Type", Pick(&[("Meeting", 0), ("Call", 1), ("Email", 6), ("Task", 9), ("Follow-up", 2)], "Meeting")), ("due", "Date", Day), ("done", "Done", Check),
        ("company", "Company", One("companies.activities")), ("contact", "Contact", One("contacts.activities")), ("deal", "Deal", One("deals.activities")), ("owner", "Owner", People), ("note", "Meeting notes", Note),
    ]),
    ("quotes", "Quotations", "status", false, &[
        ("no", "Quote no.", No("QUO-")), ("company", "Company", One("companies.quotes")), ("total", "Total", Money2(TOTAL)),
        ("status", "Status", Pick(&[("Draft", 9), ("Sent", 0), ("Accepted", 1), ("Rejected", 4), ("Ordered", 6)], "Draft")),
        ("date", "Issue date", Day), ("due", "Valid until", Date), ("contact", "Contact", Text), ("deal", "Deal", One("deals.quotes")), ("lines", "Lines", Many("quote_lines.quote")),
        ("subtotal", "Subtotal", Sum("quotes.lines", "quote_lines.net")), ("tax", "Tax", Sum("quotes.lines", "quote_lines.tax")),
        ("orders", "Sales orders", Many("orders.quote")), ("terms", "Terms", Text), ("note", "Note", Note),
    ]),
    ("orders", "Sales orders", "status", false, &[
        ("no", "Order no.", No("SO-")), ("company", "Company", One("companies.orders")), ("total", "Total", Money2(TOTAL)),
        ("status", "Status", Pick(&[("Confirmed", 0), ("In progress", 6), ("Delivered", 2), ("Invoiced", 1), ("Cancelled", 4)], "Confirmed")),
        ("date", "Order date", Day), ("due", "Expected delivery", Date), ("contact", "Contact", Text), ("quote", "Quotation", One("quotes.orders")), ("lines", "Lines", Many("order_lines.order")),
        ("subtotal", "Subtotal", Sum("orders.lines", "order_lines.net")), ("tax", "Tax", Sum("orders.lines", "order_lines.tax")),
        ("invoices", "Invoices", Many("invoices.order")), ("terms", "Terms", Text), ("note", "Note", Note),
    ]),
    ("invoices", "Invoices", "status", false, &[
        ("no", "Invoice no.", No("INV-")), ("company", "Company", One("companies.invoices")), ("total", "Total", Money2(TOTAL)),
        ("status", "Status", Pick(&[("Draft", 9), ("Issued", 0), ("Void", 4)], "Draft")),
        ("state", "Payment", Calc("IF({Status} <> \"Issued\", \"\", IF({Balance} <= 0, \"Paid\", IF(AND(NOT(ISBLANK({Due date})), {Due date} < TODAY()), \"Overdue\", IF({Paid} > 0, \"Partially paid\", \"Unpaid\"))))")),
        ("date", "Issue date", Day), ("due", "Due date", Date), ("contact", "Contact", Text), ("order", "Sales order", One("orders.invoices")), ("lines", "Lines", Many("invoice_lines.invoice")),
        ("subtotal", "Subtotal", Sum("invoices.lines", "invoice_lines.net")), ("tax", "Tax", Sum("invoices.lines", "invoice_lines.tax")),
        ("payments", "Payments", Many("payments.invoice")), ("paid", "Paid", Sum("invoices.payments", "payments.amount")), ("balance", "Balance", Money2("IF({Status} = \"Issued\", ROUND({Total} - {Paid}, 2), 0)")),
        ("terms", "Terms", Text), ("note", "Note", Note),
    ]),
    ("payments", "Payments", "", false, &[
        ("no", "Payment no.", No("PAY-")), ("invoice", "Invoice", One("invoices.payments")), ("date", "Date", Day), ("amount", "Amount", Money),
        ("method", "Method", Pick(&[("Bank transfer", 0), ("PromptPay", 1), ("Card", 6), ("Cash", 9), ("Cheque", 2)], "Bank transfer")), ("reference", "Reference", Text), ("receipt", "Receipt", Files),
    ]),
    ("expenses", "Expenses", "status", false, &[
        ("name", "Title", Text), ("category", "Category", Pick(&[("Software", 0), ("Travel", 6), ("Marketing", 2), ("Office", 9), ("Payroll", 1), ("Contractors", 4), ("Tax", 9)], "")),
        ("amount", "Amount", Money), ("tax", "Tax amount", Money), ("total", "Total", Money2("ROUND({Amount} + {Tax amount}, 2)")), ("date", "Date", Day),
        ("status", "Status", Pick(&[("Draft", 9), ("Pending approval", 0), ("Approved", 6), ("Paid", 1), ("Rejected", 4)], "Draft")),
        ("vendor", "Vendor", One("companies.expenses")), ("by", "Submitted by", People), ("receipts", "Receipts", Files), ("no", "Expense no.", No("EXP-")), ("note", "Memo", Note),
    ]),
    ("catalog", "Catalog", "", false, &[
        ("name", "Name", Text), ("sku", "SKU", Text), ("category", "Category", Pick(&[("Product", 0), ("Service", 1), ("Subscription", 6)], "Service")),
        ("unit", "Unit", Pick(&[("pcs", 9), ("hour", 9), ("month", 9), ("project", 9)], "pcs")), ("price", "Unit price", Money), ("tax_rate", "Tax %", Num("7")),
        ("quote_lines", "Quoted in", Many("quote_lines.item")), ("order_lines", "Ordered in", Many("order_lines.item")), ("invoice_lines", "Invoiced in", Many("invoice_lines.item")), ("note", "Spec", Note),
    ]),
    ("quote_lines", "Quote lines", "", false, lines!("Quotation", "quote", "quotes.lines", "catalog.quote_lines")),
    ("order_lines", "Order lines", "", false, lines!("Sales order", "order", "orders.lines", "catalog.order_lines")),
    ("invoice_lines", "Invoice lines", "", false, lines!("Invoice", "invoice", "invoices.lines", "catalog.invoice_lines")),
];

/// The tables with lines of their own: the table, its lines, and the lines' link back to it.
const LINED: [(&str, &str, &str); 3] = [("quotes", "quote_lines", "quote_lines.quote"), ("orders", "order_lines", "order_lines.order"), ("invoices", "invoice_lines", "invoice_lines.invoice")];

/// A new CRM & ERP file: the tables, empty.
/// shortcut: names are English and money is ฿ with 7% VAT; each column can be changed in the table, add a `lang` here when a translated template is wanted.
pub fn base() -> Base {
    let mut b = Base::default();
    for (key, name, stack, board, fields) in TABLES {
        let k = |f: &str| id(&format!("{key}.{f}"));
        let fields: Vec<Field> = fields.iter().map(|(fk, name, d)| {
            let table_of = |other: &str| id(other.split('.').next().unwrap_or_default());
            let link = |other: &'static str, single| (FieldType::Link, FieldOpts { link_table: Some(table_of(other)), back: Some(id(other)), single, ..Default::default() });
            let with = |ty, default: &str| (ty, FieldOpts { default: default.into(), ..field::default_opts(ty) });
            let money = FieldOpts { precision: Some(2), style: NumberStyle::Thousands, ..Default::default() };
            let (ty, opts) = match d {
                Text => with(FieldType::Text, ""), Date => with(FieldType::Date, ""), Day => with(FieldType::Date, "now"), Num(v) => with(FieldType::Number, v), Share(v) => with(FieldType::Progress, v),
                Check => with(FieldType::Checkbox, ""), Url => with(FieldType::Url, ""), Phone => with(FieldType::Phone, ""), Email => with(FieldType::Email, ""), Place => with(FieldType::Location, ""),
                Note => with(FieldType::Note, ""), Files => with(FieldType::Attachment, ""), People => with(FieldType::Person, ""),
                Money => (FieldType::Currency, FieldOpts { currency: "฿".into(), precision: Some(2), ..Default::default() }),
                No(prefix) => (FieldType::AutoNumber, FieldOpts { prefix: prefix.to_string(), ..Default::default() }),
                Pick(options, first) => (FieldType::SingleSelect, FieldOpts {
                    options: options.iter().map(|(n, color)| SelectOption { id: k(&format!("{fk}.{n}")), name: n.to_string(), color: *color }).collect(), default: first.to_string(), ..Default::default() }),
                Many(other) => link(other, false), One(other) => link(other, true),
                Sum(via, target) => (FieldType::Lookup, FieldOpts { via: Some(id(via)), target: Some(id(target)), rollup: Rollup::Sum, ..money }),
                Money2(formula) => (FieldType::Formula, FieldOpts { formula: formula.to_string(), ..money }),
                Calc(formula) => (FieldType::Formula, FieldOpts { formula: formula.to_string(), ..Default::default() }),
            };
            Field { id: k(fk), name: name.to_string(), ty, opts, desc: String::new() }
        }).collect();
        let mut views = vec![View { id: id(&format!("{key}/all")), name: "All".into(), kind: ViewKind::Grid, opts: ViewOpts { frozen: 1, ..Default::default() } }];
        if !stack.is_empty() {
            let v = View { id: id(&format!("{key}/board")), name: if *board { "Pipeline" } else { "Board" }.into(), kind: ViewKind::Kanban, opts: ViewOpts { frozen: 1, stack: Some(k(stack)), hidden: [k(stack)].into_iter().collect(), ..Default::default() } };
            views.insert(if *board { 0 } else { 1 }, v);
        }
        b.tables.push(Table { id: id(key), name: name.to_string(), fields, records: vec![], views, next_auto: 1 });
    }
    b
}

/// The file is a CRM & ERP one.
pub fn is(b: &Base) -> bool { b.table(id("deals")).is_some() && b.table(id("invoices")).is_some() }

/// What a table is called in the code (`deals`), if it is one of the template's.
pub fn key(t: TableId) -> Option<&'static str> { TABLES.iter().map(|t| t.0).find(|k| id(k) == t) }

/// The tables of lines, reached through what they are lines of: not shown as tabs of their own.
pub fn is_lines(t: TableId) -> bool { LINED.iter().any(|l| id(l.1) == t) }

/// The lines table of `t`, and `t`'s link to it.
pub fn lines_of(t: TableId) -> Option<(TableId, FieldId)> { LINED.iter().find(|l| id(l.0) == t).map(|l| (id(l.1), id(&format!("{}.lines", l.0)))) }

// ---- reading ----

fn num(r: &Record, key: &str) -> f64 { r.get(id(key)).as_number().unwrap_or(0.) }
fn day(r: &Record, key: &str) -> Option<i64> { match r.get(id(key)) { Value::Date(d) => Some(*d), _ => None } }
fn one(r: &Record, key: &str) -> Option<RecId> { match r.get(id(key)) { Value::Links(l) => l.first().copied(), _ => None } }
fn many(r: &Record, key: &str) -> Vec<RecId> { match r.get(id(key)) { Value::Links(l) => l.clone(), _ => vec![] } }
fn text(r: &Record, key: &str) -> String { match r.get(id(key)) { Value::Text(s) => s.trim().to_string(), _ => String::new() } }
/// The record's choice in `field` is `option`.
fn on(r: &Record, field: &str, option: &str) -> bool { matches!(r.get(id(field)), Value::Select(l) if l.first() == Some(&id(&format!("{field}.{option}")))) }
fn rows<'a>(b: &'a Base, table: &str) -> &'a [Record] { b.table(id(table)).map_or(&[], |t| &t.records) }
fn rec<'a>(b: &'a Base, table: &str, r: RecId) -> Option<&'a Record> { b.table(id(table))?.record(r) }
fn pick(field: &str, option: &str) -> Value { Value::Select(vec![id(&format!("{field}.{option}"))]) }
/// To the cent. (`+ 0.`: an empty sum is -0, which would print its sign.)
fn cents(n: f64) -> f64 { (n * 100.).round() / 100. + 0. }

// ---- the steps ----

/// What can be done with a record, beyond editing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act { Convert, Won, Lost, Quote, Activity, Deal, Done, Line, Send, Accept, Reject, Order, Invoice, Issue, Pay, Void, Submit, Approve, Paid, Print }

impl Act {
    pub const ALL: &'static [Act] = &[Act::Convert, Act::Won, Act::Lost, Act::Quote, Act::Activity, Act::Deal, Act::Done, Act::Line, Act::Send, Act::Accept, Act::Reject, Act::Order, Act::Invoice, Act::Issue, Act::Pay, Act::Void, Act::Submit, Act::Approve, Act::Paid, Act::Print];
    /// Its name for the CLI.
    pub fn key(self) -> &'static str {
        use Act::*;
        match self { Convert => "convert", Won => "won", Lost => "lost", Quote => "quote", Activity => "activity", Deal => "deal", Done => "done", Line => "line", Send => "send", Accept => "accept", Reject => "reject",
            Order => "order", Invoice => "invoice", Issue => "issue", Pay => "pay", Void => "void", Submit => "submit", Approve => "approve", Paid => "paid", Print => "print" }
    }
    pub fn label(self) -> &'static str {
        use Act::*;
        match self { Convert => "转为商机", Won => "标为赢单", Lost => "标为丢单", Quote => "创建报价单", Activity => "记录跟进", Deal => "新建商机", Done => "标为完成", Line => "添加明细", Send => "标为已发送", Accept => "标为已接受", Reject => "拒绝",
            Order => "转为订单", Invoice => "生成发票", Issue => "开具", Pay => "记录收款", Void => "作废", Submit => "提交审批", Approve => "批准", Paid => "标为已付款", Print => "生成单据" }
    }
}

/// What can be done with record `r` of table `t` as it stands, the likeliest first.
pub fn acts(b: &Base, t: TableId, r: RecId) -> Vec<Act> {
    use Act::*;
    let (Some(k), Some(r)) = (key(t), b.table(t).and_then(|t| t.record(r))) else { return vec![] };
    let mut out = vec![];
    let mut add = |on: bool, a: Act| if on { out.push(a) };
    match k {
        "leads" => add(one(r, "leads.deal").is_none() && !on(r, "leads.status", "Converted"), Convert),
        "companies" => { add(true, Deal); add(true, Activity); }
        "contacts" => { add(true, Activity); }
        "deals" => {
            let open = !on(r, "deals.stage", "Won") && !on(r, "deals.stage", "Lost");
            add(!on(r, "deals.stage", "Lost"), Quote); add(true, Activity); add(open, Won); add(open, Lost);
        }
        "activities" => add(r.get(id("activities.done")) != &Value::Bool(true), Done),
        "quotes" => {
            let (draft, sent) = (on(r, "quotes.status", "Draft"), on(r, "quotes.status", "Sent"));
            let ordered = many(r, "quotes.orders").iter().any(|o| rec(b, "orders", *o).is_some_and(|o| !on(o, "orders.status", "Cancelled")));
            let lines = !many(r, "quotes.lines").is_empty();
            add(draft, Line); add(draft && lines, Send); add(sent, Accept); add(sent, Reject);
            add(!ordered && lines && !on(r, "quotes.status", "Rejected"), Order); add(lines, Print);
        }
        "orders" => {
            let billed = many(r, "orders.invoices").iter().any(|i| rec(b, "invoices", *i).is_some_and(|i| !on(i, "invoices.status", "Void")));
            let (off, lines) = (on(r, "orders.status", "Cancelled"), !many(r, "orders.lines").is_empty());
            add(!off && !billed && lines, Invoice); add(!off && !billed, Line); add(lines, Print);
        }
        "invoices" => {
            let (draft, issued, lines) = (on(r, "invoices.status", "Draft"), on(r, "invoices.status", "Issued"), !many(r, "invoices.lines").is_empty());
            add(draft && lines, Issue); add(draft, Line); add(issued && num(r, "invoices.balance") > 0., Pay);
            // money taken against it is given back first
            add(draft || issued && many(r, "invoices.payments").is_empty(), Void); add(lines, Print);
        }
        "expenses" => {
            let pending = on(r, "expenses.status", "Pending approval");
            add(on(r, "expenses.status", "Draft"), Submit); add(pending, Approve); add(pending, Reject); add(on(r, "expenses.status", "Approved"), Paid);
        }
        _ => {}
    }
    out
}

/// Do it, as one undo step. The record to show next: the one made, or the same one. None: it can't be
/// done to this record now (`acts`), or is not a change to the base (`Print`: `document`).
pub fn run(d: &mut Doc, t: TableId, r: RecId, act: Act, today: i64) -> Option<(TableId, RecId)> {
    if act == Act::Print || !acts(&d.base, t, r).contains(&act) { return None; }
    d.as_one(|d| step(d, t, r, act, today))
}

fn step(d: &mut Doc, t: TableId, r: RecId, act: Act, today: i64) -> Option<(TableId, RecId)> {
    let k = key(t)?;
    let row = d.table(t)?.record(r)?.clone();
    let here = Some((t, r));
    // the same field, `f`, of this record and of the one made
    let same = |f: &str| row.get(id(&format!("{k}.{f}"))).clone();
    let link = |r: RecId| Value::Links(vec![r]);
    match act {
        Act::Convert => {
            let (name, firm, email) = (text(&row, "leads.name"), text(&row, "leads.company"), text(&row, "leads.email"));
            let company = (!firm.is_empty()).then(|| {
                let known = rows(&d.base, "companies").iter().find(|c| text(c, "companies.name").to_lowercase() == firm.to_lowercase()).map(|c| c.id);
                known.or_else(|| new(d, "companies", vec![("name", Value::Text(firm.clone())), ("phone", same("phone"))]))
            }).flatten();
            let known = rows(&d.base, "contacts").iter().find(|c| !email.is_empty() && text(c, "contacts.email").to_lowercase() == email.to_lowercase()).map(|c| c.id);
            let contact = known.or_else(|| {
                let mut with = vec![("name", same("name")), ("email", same("email")), ("phone", same("phone"))];
                if let Some(c) = company { with.push(("company", link(c))); }
                new(d, "contacts", with)
            });
            let mut with = vec![("name", Value::Text(if firm.is_empty() { name } else { firm })), ("amount", same("value")), ("stage", pick("deals.stage", "Qualification")), ("lead", link(r))];
            if let Some(c) = company { with.push(("company", link(c))); }
            if let Some(c) = contact { with.push(("contact", link(c))); }
            let deal = new(d, "deals", with)?;
            carry_person(d, ("leads", r), ("deals", deal));
            set(d, "leads", r, vec![("status", pick("leads.status", "Converted"))]);
            Some((id("deals"), deal))
        }
        Act::Won => { set(d, k, r, vec![("stage", pick("deals.stage", "Won")), ("close", Value::Date(today))]); here }
        Act::Lost => { set(d, k, r, vec![("stage", pick("deals.stage", "Lost")), ("close", Value::Date(today))]); here }
        Act::Deal => new(d, "deals", vec![("company", link(r))]).map(|n| (id("deals"), n)),
        Act::Activity => {
            let with = match k { "companies" => vec![("company", link(r))], "contacts" => vec![("contact", link(r)), ("company", same("company"))], _ => vec![("deal", link(r)), ("company", same("company")), ("contact", same("contact"))] };
            new(d, "activities", with).map(|n| (id("activities"), n))
        }
        Act::Done => { set(d, k, r, vec![("done", Value::Bool(true))]); here }
        Act::Quote => {
            let contact = one(&row, "deals.contact").and_then(|c| rec(&d.base, "contacts", c)).map(|c| text(c, "contacts.name")).unwrap_or_default();
            let quote = new(d, "quotes", vec![("company", same("company")), ("deal", link(r)), ("contact", Value::Text(contact)), ("due", Value::Date(today + TERM * DAY))])?;
            // a deal still being talked over is at its proposal now
            if on(&row, "deals.stage", "Discovery") || on(&row, "deals.stage", "Qualification") { set(d, "deals", r, vec![("stage", pick("deals.stage", "Proposal"))]); }
            Some((id("quotes"), quote))
        }
        Act::Line => add_line(d, t, r, None).and(here),
        Act::Send => { set(d, k, r, vec![("status", pick("quotes.status", "Sent"))]); here }
        Act::Accept => { set(d, k, r, vec![("status", pick("quotes.status", "Accepted"))]); here }
        Act::Reject => { set(d, k, r, vec![("status", pick(&format!("{k}.status"), "Rejected"))]); here }
        Act::Order | Act::Invoice => {
            let (to, back, status) = if act == Act::Order { ("orders", "quote", "quotes.status.Ordered") } else { ("invoices", "order", "orders.status.Invoiced") };
            let made = new(d, to, vec![("company", same("company")), ("contact", same("contact")), ("terms", same("terms")), (back, link(r))])?;
            copy_lines(d, k, r, to, made);
            set(d, k, r, vec![("status", Value::Select(vec![id(status)]))]);
            Some((id(to), made))
        }
        Act::Issue => {
            let due = match day(&row, "invoices.due") { Some(d) if d >= today => d, _ => today + TERM * DAY };
            set(d, k, r, vec![("status", pick("invoices.status", "Issued")), ("date", Value::Date(today)), ("due", Value::Date(due))]);
            here
        }
        Act::Pay => new(d, "payments", vec![("invoice", link(r)), ("amount", same("balance")), ("date", Value::Date(today))]).map(|n| (id("payments"), n)),
        Act::Void => { set(d, k, r, vec![("status", pick("invoices.status", "Void"))]); here }
        Act::Submit => { set(d, k, r, vec![("status", pick("expenses.status", "Pending approval"))]); here }
        Act::Approve => { set(d, k, r, vec![("status", pick("expenses.status", "Approved"))]); here }
        Act::Paid => { set(d, k, r, vec![("status", pick("expenses.status", "Paid"))]); here }
        Act::Print => None,
    }
}

/// What goes with a deal's stage set to Won or Lost, however it was (a button, a card dragged, a cell):
/// closed today, for certain, and who bought is a customer. What `cells` sets itself is left.
pub(super) fn closing(b: &Base, tid: TableId, cells: &[(RecId, FieldId, Value)]) -> Vec<BaseOp> {
    const DEALS: TableId = id("deals");
    if tid != DEALS { return vec![]; }
    let Some(t) = b.table(DEALS) else { return vec![] };
    let (mut deals, mut buyers) = (vec![], vec![]);
    for (r, _, v) in cells.iter().filter(|c| c.1 == id("deals.stage")) {
        let (won, lost) = (*v == pick("deals.stage", "Won"), *v == pick("deals.stage", "Lost"));
        let Some(row) = t.record(*r).filter(|row| (won || lost) && row.get(id("deals.stage")) != v) else { continue };
        for (f, v) in [("deals.close", Value::Date(field::today())), ("deals.chance", Value::Number(won as u8 as f64))] {
            if t.field(id(f)).is_some() && !cells.iter().any(|c| (c.0, c.1) == (*r, id(f))) { deals.push((*r, id(f), v)); }
        }
        if won && let Some(c) = one(row, "deals.company") && rec(b, "companies", c).is_some_and(|c| on(c, "companies.type", "Prospect")) { buyers.push((c, id("companies.type"), pick("companies.type", "Customer"))); }
    }
    [(DEALS, deals), (id("companies"), buyers)].into_iter().filter(|(_, c)| !c.is_empty()).map(|(t, c)| BaseOp::Table(t, Op::SetCells(c))).collect()
}

/// Set fields of a record, leaving out those its table no longer has and choices that are gone.
fn set(d: &mut Doc, table: &str, r: RecId, with: Vec<(&str, Value)>) {
    let Some(t) = d.table(id(table)) else { return };
    let cells = with.into_iter().filter_map(|(f, v)| {
        let f = t.field(id(&format!("{table}.{f}")))?;
        (!matches!(&v, Value::Select(l) if l.iter().any(|o| f.option(*o).is_none()))).then_some((r, f.id, v))
    }).collect();
    d.set_cells(id(table), cells);
}

/// A new record at the end of a table. Links are set once it is there, so the other side gets them too.
fn new(d: &mut Doc, table: &str, with: Vec<(&str, Value)>) -> Option<RecId> {
    let r = d.add_records(id(table), None, 1, &[]).first().copied()?;
    set(d, table, r, with);
    Some(r)
}

/// The owner of one record made another's: each 人员 column has its own list, so it goes by name.
fn carry_person(d: &mut Doc, from: (&str, RecId), to: (&str, RecId)) {
    let (ff, tf) = (id(&format!("{}.owner", from.0)), id(&format!("{}.owner", to.0)));
    let Some(names) = d.table(id(from.0)).and_then(|t| { let v = t.record(from.1)?.get(ff); Some(field::display(t, t.field(ff)?, v)) }).filter(|n| !n.is_empty()) else { return };
    let Some(mut f) = d.table(id(to.0)).and_then(|t| t.field(tf)).cloned() else { return };
    let mut ids = d.base.take_ids();
    let v = field::parse_new(&mut f, &names, &mut ids);
    d.base.ids = ids;
    d.run(vec![BaseOp::Table(id(to.0), Op::SetField { field: f, cells: None })]);
    d.set_cells(id(to.0), vec![(to.1, tf, v)]);
}

fn copy_lines(d: &mut Doc, from: &str, r: RecId, to: &str, made: RecId) {
    let of = |k: &str| LINED.iter().find(|l| l.0 == k);
    let (Some(a), Some(b)) = (of(from), of(to)) else { return };
    let Some(ids) = rec(&d.base, from, r).map(|r| many(r, &format!("{from}.lines"))) else { return };
    let back = b.2.split('.').nth(1).unwrap_or_default();
    for line in ids {
        let Some(l) = rec(&d.base, a.1, line).cloned() else { continue };
        let mut with: Vec<(&str, Value)> = ["name", "item", "qty", "price", "discount", "tax_rate"].into_iter().map(|f| (f, l.get(id(&format!("{}.{f}", a.1))).clone())).collect();
        with.push((back, Value::Links(vec![made])));
        new(d, b.1, with);
    }
}

/// A line on record `r` of `t`: of a catalog item, at its price and tax as they are now, or an empty one.
pub fn add_line(d: &mut Doc, t: TableId, r: RecId, item: Option<RecId>) -> Option<RecId> {
    let (_, lines, back) = *LINED.iter().find(|l| id(l.0) == t)?;
    let mut with = vec![(back.split('.').nth(1)?, Value::Links(vec![r]))];
    if let Some(i) = item.and_then(|i| rec(&d.base, "catalog", i)) {
        let get = |f: &str| i.get(id(&format!("catalog.{f}"))).clone();
        with.extend([("name", get("name")), ("item", Value::Links(vec![i.id])), ("price", get("price")), ("tax_rate", get("tax_rate"))]);
    }
    d.as_one(|d| new(d, lines, with))
}

// ---- the figures ----

/// One stage of the pipeline.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage { pub name: String, pub color: u8, pub count: usize, pub amount: f64 }

/// The overview, on a day. Money is in the file's one currency.
/// shortcut: several currencies in one file would be added up as one; keep a file per currency.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kpis {
    /// Deals neither won nor lost: their amounts, and those times their probability.
    pub open: f64, pub weighted: f64,
    pub won_month: f64,
    /// Won out of won and lost, ever. None: neither yet.
    pub win_rate: Option<f64>,
    pub stages: Vec<Stage>,
    /// This month: invoices issued, payments taken, expenses approved or paid.
    pub invoiced: f64, pub collected: f64, pub spent: f64,
    /// Payments taken less expenses paid.
    pub net: f64,
    /// What issued invoices still owe: all of it, and by days past due (none, 1–30, 31–60, more).
    pub owed: f64, pub aging: [f64; 4],
    /// The last six months, this one last: its first day, invoiced, spent.
    pub months: Vec<(i64, f64, f64)>,
    /// Not done and due by today, the oldest first.
    pub followups: Vec<RecId>,
    /// Invoices past due, the oldest first; expenses waiting for a yes.
    pub overdue: Vec<RecId>, pub pending: Vec<RecId>,
}

/// Months since year 0.
fn month(ms: i64) -> i64 { let (y, m, ..) = field::date_parts(ms); y * 12 + m as i64 - 1 }

pub fn kpis(b: &Base, today: i64) -> Kpis {
    let mut k = Kpis::default();
    let now = month(today);
    let is_now = |d: Option<i64>| d.is_some_and(|d| month(d) == now);
    let (mut won, mut lost) = (0, 0);
    for r in rows(b, "deals") {
        let amount = num(r, "deals.amount");
        if on(r, "deals.stage", "Won") { won += 1; if is_now(day(r, "deals.close")) { k.won_month += amount; } }
        else if on(r, "deals.stage", "Lost") { lost += 1; }
        else { k.open += amount; k.weighted += amount * num(r, "deals.chance"); }
    }
    if won + lost > 0 { k.win_rate = Some(won as f64 / (won + lost) as f64); }
    if let Some(f) = b.table(id("deals")).and_then(|t| t.field(id("deals.stage"))) {
        k.stages = f.opts.options.iter().map(|o| {
            let of: Vec<f64> = rows(b, "deals").iter().filter(|r| matches!(r.get(f.id), Value::Select(l) if l.first() == Some(&o.id))).map(|r| num(r, "deals.amount")).collect();
            Stage { name: o.name.clone(), color: o.color, count: of.len(), amount: cents(of.iter().sum()) }
        }).collect();
    }
    let mut months: Vec<(i64, f64, f64)> = (now - 5..=now).map(|m| (field::date_ms(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1, 0, 0), 0., 0.)).collect();
    let slot = |d: Option<i64>| d.and_then(|d| usize::try_from(month(d) - (now - 5)).ok()).filter(|i| *i < 6);
    let mut late = vec![];
    for r in rows(b, "invoices").iter().filter(|r| on(r, "invoices.status", "Issued")) {
        let (total, left, date) = (num(r, "invoices.total"), num(r, "invoices.balance"), day(r, "invoices.date"));
        if let Some(i) = slot(date) { months[i].1 += total; }
        k.owed += left;
        let days = day(r, "invoices.due").map_or(0, |d| (today - d).div_euclid(DAY));
        k.aging[match days { i64::MIN..=0 => 0, 1..=30 => 1, 31..=60 => 2, _ => 3 }] += left;
        if days > 0 && left > 0. { late.push((days, r.id)); }
    }
    for r in rows(b, "payments").iter().filter(|r| is_now(day(r, "payments.date"))) { k.collected += num(r, "payments.amount"); }
    for r in rows(b, "expenses") {
        let (total, date, paid) = (num(r, "expenses.total"), day(r, "expenses.date"), on(r, "expenses.status", "Paid"));
        if on(r, "expenses.status", "Pending approval") { k.pending.push(r.id); }
        if (paid || on(r, "expenses.status", "Approved")) && let Some(i) = slot(date) { months[i].2 += total; }
        if paid && is_now(date) { k.net -= total; }
    }
    k.net += k.collected;
    (k.invoiced, k.spent) = (months[5].1, months[5].2);
    let mut due: Vec<(i64, RecId)> = rows(b, "activities").iter().filter(|r| r.get(id("activities.done")) != &Value::Bool(true)).filter_map(|r| Some((day(r, "activities.due")?, r.id))).filter(|(d, _)| d.div_euclid(DAY) * DAY <= today).collect();
    due.sort();
    late.sort_by_key(|(days, _)| -days);
    k.followups = due.into_iter().map(|d| d.1).collect();
    k.overdue = late.into_iter().map(|d| d.1).collect();
    for n in [&mut k.open, &mut k.weighted, &mut k.won_month, &mut k.invoiced, &mut k.collected, &mut k.spent, &mut k.net, &mut k.owed].into_iter().chain(&mut k.aging) { *n = cents(*n); }
    for m in &mut months { (m.1, m.2) = (cents(m.1), cents(m.2)); }
    k.months = months;
    k
}

/// `n` as the file writes money (the currency of the deals' amounts).
pub fn money(b: &Base, n: f64) -> String {
    let f = b.table(id("deals")).and_then(|t| t.field(id("deals.amount"))).cloned();
    let f = f.unwrap_or(Field { id: 0, name: String::new(), ty: FieldType::Currency, opts: FieldOpts { currency: "฿".into(), ..Default::default() }, desc: String::new() });
    if n < 0. { format!("-{}", field::format_number(-n, &f)) } else { field::format_number(n, &f) }
}

// ---- a page to print ----

/// A quotation, order or invoice as a page: who it is from and for, its lines, what they come to.
/// Ours is the company whose type is Our company.
pub fn document(b: &Base, t: TableId, r: RecId) -> Option<Document> {
    let k = key(t)?;
    let (tb, row) = (b.table(t)?, b.table(t)?.record(r)?);
    let (name, due, lines) = match k { "quotes" => ("Quotation", "Valid until", "quote_lines"), "orders" => ("Sales order", "Delivery", "order_lines"), "invoices" => ("Invoice", "Due date", "invoice_lines"), _ => return None };
    let f = |f: &str| format!("{k}.{f}");
    let para = |s: String| Block::new(BlockKind::Text, RichText::plain(s));
    let head = |s: &str| Block::new(BlockKind::Heading { level: 3, seq_auto: false }, RichText::plain(s));
    let right = |s: String, strong: bool| { let mut b = para(s); b.align = Align::Right; if strong { b.text.runs.iter_mut().for_each(|r| r.marks.bold = true); } b };
    let party = |c: &Record| -> Vec<Block> {
        let get = |f: &str| text(c, &format!("companies.{f}"));
        let tax = Some(get("tax_id")).filter(|s| !s.is_empty()).map(|s| format!("Tax ID {s}")).unwrap_or_default();
        let reach = [get("phone"), get("email")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        [get("name"), get("address"), tax, reach].into_iter().filter(|s| !s.is_empty()).map(para).collect()
    };
    let ours = rows(b, "companies").iter().find(|c| on(c, "companies.type", "Our company"));
    let mut doc = Document { title: RichText::plain(format!("{name} {}", tb.title(row))), blocks: vec![], ..Default::default() };
    let out = &mut doc.blocks;
    if let Some(c) = ours { out.push(head("From")); out.extend(party(c)); }
    out.push(head("To"));
    if let Some(c) = one(row, &f("company")).and_then(|c| rec(b, "companies", c)) { out.extend(party(c)); }
    let contact = text(row, &f("contact"));
    if !contact.is_empty() { out.push(para(format!("Attn. {contact}"))); }
    let date = |key: &str, label: &str| day(row, &f(key)).map(|d| format!("{label}: {}", field::iso(d, false)));
    let dates = [date("date", "Date"), date("due", due)].into_iter().flatten().collect::<Vec<_>>().join("    ");
    if !dates.is_empty() { out.push(para(dates)); }

    let mut grid = vec![["Description", "Qty", "Unit price", "Discount", "Tax", "Amount"].map(str::to_string)];
    for l in many(row, &f("lines")).into_iter().filter_map(|l| rec(b, lines, l)) {
        let n = |f: &str| num(l, &format!("{lines}.{f}"));
        let share = |v: f64| if v == 0. { String::new() } else { format!("{}%", field::plain_number(v)) };
        grid.push([text(l, &format!("{lines}.name")), field::plain_number(n("qty")), money(b, n("price")), share(n("discount")), share(n("tax_rate")), money(b, n("net"))]);
    }
    let rows = grid.into_iter().map(|row| row.into_iter().enumerate().map(|(i, s)| { let mut c = TableCell::empty(); c.blocks = vec![if i == 0 { para(s) } else { right(s, false) }]; c }).collect()).collect();
    out.push(Block::new(BlockKind::Table(crate::model::Table { col_widths: vec![340., 60., 130., 80., 60., 150.], header_rows: 1, header_col: false, caption: None, rows, nowrap: vec![] }), RichText::default()));
    let total = num(row, &f("total"));
    out.push(right(format!("Subtotal  {}", money(b, num(row, &f("subtotal")))), false));
    out.push(right(format!("Tax  {}", money(b, cents(total - num(row, &f("subtotal"))))), false));
    out.push(right(format!("Total  {}", money(b, total)), true));
    if k == "invoices" && num(row, "invoices.paid") != 0. {
        out.push(right(format!("Paid  {}", money(b, num(row, "invoices.paid"))), false));
        out.push(right(format!("Balance due  {}", money(b, num(row, "invoices.balance"))), true));
    }
    let bank = ours.map(|c| text(c, "companies.bank")).filter(|s| k == "invoices" && !s.is_empty());
    if let Some(s) = bank { out.push(head("Payment")); out.extend(s.lines().map(|l| para(l.to_string()))); }
    let terms = text(row, &f("terms"));
    if !terms.is_empty() { out.push(head("Terms")); out.extend(terms.lines().map(|l| para(l.to_string()))); }
    Some(doc)
}

// ---- an example ----

/// Nothing has been entered yet.
pub fn is_empty(b: &Base) -> bool { b.tables.iter().all(|t| t.records.is_empty()) }

/// A few made-up customers, taken through the steps the way they are used, as one undo step.
pub fn sample(d: &mut Doc, today: i64) {
    let at = |days: i64| today + days * DAY;
    let t = |s: &str| Value::Text(s.into());
    d.as_one(|d| {
        new(d, "companies", vec![("name", t("Your company")), ("type", pick("companies.type", "Our company")), ("address", t("99 Example Road, Bangkok 10110")), ("tax_id", t("0-0000-00000-00-0")), ("email", t("billing@example.com")), ("bank", t("Example Bank · 000-0-00000-0"))]);
        let items: Vec<Option<RecId>> = [("Consulting", "SVC-01", "Service", 2500.), ("Annual support", "SUB-01", "Subscription", 48000.), ("Starter kit", "KIT-01", "Product", 7900.)].into_iter()
            .map(|(n, sku, c, price)| new(d, "catalog", vec![("name", t(n)), ("sku", t(sku)), ("category", pick("catalog.category", c)), ("price", Value::Number(price))])).collect();
        for (i, (name, firm, value, source)) in [("Anan S.", "Riverside Hotel", 180000., "Referral"), ("Beth K.", "Northwind Foods", 96000., "Web"), ("Chai P.", "Lotus Clinic", 240000., "Event"), ("Dao R.", "Blue Orchid Travel", 60000., "Inbound"), ("Emil T.", "Harbor Logistics", 320000., "Outbound"), ("Fah W.", "Mango Studio", 45000., "Web")].into_iter().enumerate() {
            let Some(lead) = new(d, "leads", vec![("name", t(name)), ("company", t(firm)), ("value", Value::Number(value)), ("source", pick("leads.source", source)), ("email", t(&format!("contact{}@example.com", i + 1)))]) else { continue };
            // the last is still a lead
            if i == 5 { continue }
            let Some((dt, deal)) = step(d, id("leads"), lead, Act::Convert, today) else { continue };
            set(d, "deals", deal, vec![("close", Value::Date(at(10 + i as i64 * 9))), ("chance", Value::Number([0.8, 0.5, 0.6, 0.2, 0.3][i]))]);
            if let Some((_, a)) = step(d, dt, deal, Act::Activity, today) { set(d, "activities", a, vec![("name", t(["Kick-off meeting", "Send revised scope", "Site visit", "Intro call", "Follow up on proposal"][i])), ("due", Value::Date(at(i as i64 * 2 - 4))), ("done", Value::Bool(i == 0))]); }
            if i > 2 { continue }
            let Some((qt, quote)) = step(d, dt, deal, Act::Quote, today) else { continue };
            for (n, item) in items.iter().enumerate().skip(i % 2) {
                if let Some(l) = add_line(d, qt, quote, *item) { set(d, "quote_lines", l, vec![("qty", Value::Number([20., 1., 4.][n]))]); }
            }
            if i == 2 { step(d, qt, quote, Act::Send, today); continue }
            let Some((ot, order)) = step(d, qt, quote, Act::Order, today) else { continue };
            step(d, dt, deal, Act::Won, today);
            let Some((it, invoice)) = step(d, ot, order, Act::Invoice, today) else { continue };
            step(d, it, invoice, Act::Issue, today);
            // one is late, one half paid
            if i == 0 { set(d, "invoices", invoice, vec![("date", Value::Date(at(-50))), ("due", Value::Date(at(-20)))]); }
            else if let Some((_, p)) = step(d, it, invoice, Act::Pay, today) { set(d, "payments", p, vec![("amount", Value::Number(30000.))]); }
        }
        for (name, cat, amount, status, days) in [("Design software", "Software", 3200., "Paid", -2), ("Trade fair booth", "Marketing", 18000., "Pending approval", -1), ("Client visit", "Travel", 4600., "Approved", -35), ("Office rent", "Office", 15000., "Paid", -64)] {
            new(d, "expenses", vec![("name", t(name)), ("category", pick("expenses.category", cat)), ("amount", Value::Number(amount)), ("tax", Value::Number(cents(amount * 0.07))), ("status", pick("expenses.status", status)), ("date", Value::Date(at(days)))]);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: i64 = 1_795_046_400_000;

    fn get(d: &Doc, table: &str, r: RecId, f: &str) -> String {
        let t = d.table(id(table)).unwrap();
        let f = t.field(id(&format!("{table}.{f}"))).unwrap();
        field::display_in(&d.base, f, t.record(r).unwrap().get(f.id))
    }

    #[test]
    fn the_template_is_whole() {
        let b = base();
        let mut ids: Vec<u64> = b.all_ids().collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert!(ids.len() == n && ids.iter().all(|i| (1..ID_LIMIT).contains(i)));
        for t in &b.tables {
            assert!(sqlite_name_ok(&t.name));
            for f in &t.fields {
                assert!(sqlite_name_ok(&f.name), "{}", f.name);
                // each link's two sides name each other, each sum has what it adds up
                if let (FieldType::Link, Some(o), Some(back)) = (f.ty, f.opts.link_table, f.opts.back) {
                    let other = b.table(o).unwrap().field(back).unwrap_or_else(|| panic!("{} {}", t.name, f.name));
                    assert_eq!((other.opts.link_table, other.opts.back), (Some(t.id), Some(f.id)), "{} {}", t.name, f.name);
                }
                if f.ty == FieldType::Lookup {
                    let via = t.field(f.opts.via.unwrap()).unwrap();
                    assert!(b.table(via.opts.link_table.unwrap()).unwrap().field(f.opts.target.unwrap()).is_some(), "{} {}", t.name, f.name);
                }
                if f.ty == FieldType::Formula { assert!(super::super::formula::compile(&f.opts.formula, t).is_ok(), "{} {}", t.name, f.name); }
            }
        }
        assert!(is(&b) && is_empty(&b));
    }

    #[test]
    fn a_lead_goes_all_the_way_to_paid() {
        let mut d = Doc::new(base());
        let run = |d: &mut Doc, at: (TableId, RecId), a: Act| run(d, at.0, at.1, a, TODAY).unwrap_or_else(|| panic!("{a:?}"));
        let item = new(&mut d, "catalog", vec![("name", Value::Text("Hour".into())), ("price", Value::Number(100.1))]).unwrap();
        let lead = new(&mut d, "leads", vec![("name", Value::Text("Ann".into())), ("company", Value::Text("Acme".into())), ("value", Value::Number(500.)), ("email", Value::Text("a@example.com".into()))]).unwrap();
        let deal = run(&mut d, (id("leads"), lead), Act::Convert);
        assert_eq!((get(&d, "leads", lead, "status"), get(&d, "leads", lead, "deal"), get(&d, "deals", deal.1, "company"), get(&d, "deals", deal.1, "contact")), ("Converted".into(), "Acme".into(), "Acme".into(), "Ann".into()));
        assert!(super::run(&mut d, id("leads"), lead, Act::Convert, TODAY).is_none(), "once only");
        // a second lead of theirs joins the same company
        let again = new(&mut d, "leads", vec![("name", Value::Text("Bob".into())), ("company", Value::Text("acme".into()))]).unwrap();
        run(&mut d, (id("leads"), again), Act::Convert);
        assert_eq!((rows(&d.base, "companies").len(), rows(&d.base, "contacts").len(), rows(&d.base, "deals").len()), (1, 2, 2));

        let quote = run(&mut d, deal, Act::Quote);
        assert!(super::run(&mut d, quote.0, quote.1, Act::Order, TODAY).is_none(), "nothing on it");
        let line = add_line(&mut d, quote.0, quote.1, Some(item)).unwrap();
        set(&mut d, "quote_lines", line, vec![("qty", Value::Number(3.)), ("discount", Value::Number(10.))]);
        // 3 × 100.10 less 10% = 270.27, and 7% on it
        assert_eq!((get(&d, "quotes", quote.1, "subtotal"), get(&d, "quotes", quote.1, "total"), get(&d, "deals", deal.1, "stage")), ("270.27".into(), "289.19".into(), "Proposal".into()));
        // the price quoted stays when the catalog's changes
        set(&mut d, "catalog", item, vec![("price", Value::Number(999.))]);
        let order = run(&mut d, quote, Act::Order);
        let invoice = run(&mut d, order, Act::Invoice);
        assert_eq!((get(&d, "invoices", invoice.1, "total"), get(&d, "invoices", invoice.1, "balance"), get(&d, "invoices", invoice.1, "state")), ("289.19".into(), "0.00".into(), "".into()));
        assert!(!acts(&d.base, order.0, order.1).contains(&Act::Invoice), "billed once");
        assert!(!acts(&d.base, invoice.0, invoice.1).contains(&Act::Pay), "not issued yet");
        run(&mut d, invoice, Act::Issue);
        assert_eq!((get(&d, "invoices", invoice.1, "balance"), get(&d, "companies", rows(&d.base, "companies")[0].id, "owed")), ("289.19".into(), "289.19".into()));
        let pay = run(&mut d, invoice, Act::Pay);
        assert_eq!((get(&d, "invoices", invoice.1, "state"), get(&d, "invoices", invoice.1, "balance")), ("Paid".into(), "0.00".into()));
        set(&mut d, "payments", pay.1, vec![("amount", Value::Number(100.))]);
        assert_eq!(get(&d, "invoices", invoice.1, "balance"), "189.19");
        assert!(!acts(&d.base, invoice.0, invoice.1).contains(&Act::Void), "money was taken");
        let doc = document(&d.base, invoice.0, invoice.1).unwrap();
        let text = crate::docxml::serialize(&doc);
        for s in ["Invoice INV-1", "Acme", "Attn. Ann", "Hour", "฿289.19", "฿189.19"] { assert!(text.contains(s), "{s}: {text}"); }
    }

    #[test]
    fn each_step_is_undone_at_once() {
        let mut d = Doc::new(base());
        sample(&mut d, TODAY);
        let made = d.base.clone();
        for t in made.tables.iter().map(|t| t.id).collect::<Vec<_>>() {
            for r in made.table(t).unwrap().records.iter().map(|r| r.id).collect::<Vec<_>>() {
                for a in acts(&made, t, r).into_iter().filter(|a| *a != Act::Print) {
                    let (cells, rev) = (|b: &Base| b.tables.iter().map(|t| t.records.iter().map(|r| (r.id, r.cells.clone())).collect::<Vec<_>>()).collect::<Vec<_>>(), d.rev);
                    assert!(run(&mut d, t, r, a, TODAY).is_some() && d.rev > rev, "{a:?}");
                    let after = cells(&d.base);
                    d.undo();
                    assert!(cells(&d.base) == cells(&made), "{a:?} undone");
                    d.redo();
                    assert!(cells(&d.base) == after, "{a:?} redone");
                    d.undo();
                }
            }
        }
        d.undo();
        assert!(is_empty(&d.base) && !d.can_undo());
    }

    #[test]
    fn the_figures_add_up() {
        let mut d = Doc::new(base());
        let k = kpis(&d.base, TODAY);
        assert_eq!((k.win_rate, money(&d.base, k.stages[0].amount)), (None, "฿0.00".into()));
        sample(&mut d, TODAY);
        let k = kpis(&d.base, TODAY);
        // 20 × 2,500 + 48,000 + 4 × 7,900 (and without the first), with 7%
        let (a, b) = (129_600. * 1.07, 79_600. * 1.07);
        assert_eq!((k.owed, k.aging), (cents(a + b - 30_000.), [cents(b - 30_000.), cents(a), 0., 0.]));
        assert_eq!((k.open, k.weighted, k.won_month, k.win_rate), (620_000., 252_000., 276_000., Some(1.)));
        assert_eq!((k.collected, k.net, k.overdue.len(), k.pending.len(), k.months.len()), (30_000., cents(30_000. - 3_424.), 1, 1, 6));
        assert_eq!(k.followups.len(), 2);
        assert_eq!(k.stages.iter().map(|s| s.count).sum::<usize>(), 5);
        // a deal dragged to Won counts this month, whatever day was expected; one undo takes all of it back
        let deal = rows(&d.base, "deals").iter().find(|r| on(r, "deals.stage", "Proposal")).unwrap().id;
        let before = kpis(&d.base, field::today()).won_month;
        d.set_cells(id("deals"), vec![(deal, id("deals.stage"), pick("deals.stage", "Won"))]);
        assert_eq!((kpis(&d.base, field::today()).won_month, get(&d, "deals", deal, "chance")), (before + 240_000., "100%".into()));
        assert!(rows(&d.base, "companies").iter().any(|c| text(c, "companies.name") == "Lotus Clinic" && on(c, "companies.type", "Customer")));
        d.undo();
        assert_eq!(kpis(&d.base, TODAY), k);
        // a table gone: no harm
        d.remove_table(id("payments"));
        assert_eq!(kpis(&d.base, TODAY).collected, 0.);
    }

    #[test]
    fn it_is_the_same_read_back_from_its_file() {
        let dir = crate::vfs::TestDir::new("quiet-md-table-biz");
        let _ = std::fs::remove_dir_all(&dir);
        let mut d = Doc::new(base());
        sample(&mut d, TODAY);
        let path = dir.join("biz.sqlite");
        crate::table::sqlite::create(&path, &d.base).unwrap();
        assert_eq!(Doc::new(crate::table::sqlite::load(&path).unwrap()).base, d.base);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
