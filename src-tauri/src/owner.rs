//! Owner reports (Reports → Owner reports): cancellations and voids, purchase summary, stock consumption and
//! wastage, item profit, dues by age, and a simple profit & loss. All read-only; money in paise.
//!
//! Timestamps are local ISO strings with an offset, so dates are compared with `substr(x, 1, 10)`, never
//! SQLite `date()` (which would move them to UTC and shift late-night entries to the previous day).

use crate::db::{e, Res};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::BTreeMap;

fn range(from: &str, to: &str) -> Res<()> {
    for d in [from, to] {
        if chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_err() {
            return Err("Choose a valid date range".into());
        }
    }
    if from > to {
        return Err("The start date is after the end date".into());
    }
    Ok(())
}

fn rows<T, F: FnMut(&rusqlite::Row) -> rusqlite::Result<T>>(conn: &Connection, sql: &str, p: &[&dyn rusqlite::ToSql], f: F) -> Res<Vec<T>> {
    let mut st = conn.prepare(sql).map_err(e)?;
    let out = st.query_map(p, f).map_err(e)?.collect::<Result<Vec<_>, _>>().map_err(e)?;
    Ok(out)
}

// ================================================================ 1. cancellations and voids

#[derive(Serialize, Debug)]
pub struct CancelledBill {
    pub no: String,
    pub day: String,
    pub total: i64,
    pub cashier: String,
    pub by: String,
    pub at: String,
    pub reason: String,
    pub deleted: bool,
}

#[derive(Serialize, Debug)]
pub struct EditedBill {
    pub no: String,
    pub total: i64,
    pub by: String,
    pub at: String,
    pub reason: String,
}

#[derive(Serialize, Debug)]
pub struct VoidedItem {
    pub at: String,
    pub place: String,
    pub item: String,
    pub qty: i64,
    pub amount: i64,
    pub by: String,
}

#[derive(Serialize, Debug)]
pub struct CancelledOrder {
    pub at: String,
    pub by: String,
    pub detail: String,
}

#[derive(Serialize, Debug, Default)]
pub struct PersonCount {
    pub user: String,
    pub bills: i64,
    pub bill_amount: i64,
    pub items: i64,
    pub item_amount: i64,
    pub edits: i64,
}

#[derive(Serialize, Debug)]
pub struct Cancellations {
    pub bills: Vec<CancelledBill>,
    pub edits: Vec<EditedBill>,
    pub items: Vec<VoidedItem>,
    pub orders: Vec<CancelledOrder>,
    pub by_user: Vec<PersonCount>,
}

/// Bills cancelled or deleted, bills changed after printing, items removed after the KOT went to the kitchen,
/// and running orders cancelled — with who did it. The usual places where money or food leaves the books.
pub fn cancellations(conn: &Connection, from: &str, to: &str) -> Res<Cancellations> {
    range(from, to)?;
    let bills = rows(
        conn,
        "SELECT b.no, b.day, b.total, b.user,
                COALESCE((SELECT e.user FROM bill_edits e WHERE e.bill_id = b.id AND e.kind = 'cancel' ORDER BY e.id DESC LIMIT 1), ''),
                b.deleted_at, b.cancel_reason, b.hidden
         FROM bills b WHERE b.deleted_at IS NOT NULL AND substr(b.deleted_at, 1, 10) BETWEEN ?1 AND ?2 ORDER BY b.deleted_at",
        &[&from, &to],
        |r| Ok(CancelledBill { no: r.get(0)?, day: r.get(1)?, total: r.get(2)?, cashier: r.get(3)?, by: r.get(4)?, at: r.get(5)?, reason: r.get(6)?, deleted: r.get::<_, i64>(7)? == 1 }),
    )?;
    let edits = rows(
        conn,
        "SELECT b.no, b.total, e.user, e.at, e.reason FROM bill_edits e JOIN bills b ON b.id = e.bill_id
         WHERE e.kind = 'edit' AND substr(e.at, 1, 10) BETWEEN ?1 AND ?2 ORDER BY e.at",
        &[&from, &to],
        |r| Ok(EditedBill { no: r.get(0)?, total: r.get(1)?, by: r.get(2)?, at: r.get(3)?, reason: r.get(4)? }),
    )?;
    let items = rows(
        conn,
        "SELECT COALESCE(a.at, l.created_at) AS at,
                CASE WHEN t.name IS NOT NULL THEN 'Table ' || t.name WHEN o.stay_id IS NOT NULL THEN 'Room service' ELSE 'Counter' END,
                l.name, l.qty, l.price * l.qty, COALESCE(a.user, '')
         FROM hrc_order_lines l JOIN hrc_orders o ON o.id = l.order_id LEFT JOIN hrc_tables t ON t.id = o.table_id
         LEFT JOIN audit_log a ON a.action = 'kot_item_cancelled' AND a.detail = 'order ' || l.order_id || ' line ' || l.id
         WHERE l.void = 1 AND l.kot_id IS NOT NULL AND substr(COALESCE(a.at, l.created_at), 1, 10) BETWEEN ?1 AND ?2
         ORDER BY at",
        &[&from, &to],
        |r| Ok(VoidedItem { at: r.get(0)?, place: r.get(1)?, item: r.get(2)?, qty: r.get(3)?, amount: r.get(4)?, by: r.get(5)? }),
    )?;
    let orders = rows(
        conn,
        "SELECT at, user, detail FROM audit_log WHERE action = 'order_cancelled' AND substr(at, 1, 10) BETWEEN ?1 AND ?2 ORDER BY at",
        &[&from, &to],
        |r| Ok(CancelledOrder { at: r.get(0)?, by: r.get(1)?, detail: r.get(2)? }),
    )?;
    let mut who: BTreeMap<String, PersonCount> = BTreeMap::new();
    let name = |u: &str| if u.trim().is_empty() { "Not recorded".to_string() } else { u.to_string() };
    for b in &bills {
        let p = who.entry(name(&b.by)).or_default();
        p.bills += 1;
        p.bill_amount += b.total;
    }
    for i in &items {
        let p = who.entry(name(&i.by)).or_default();
        p.items += i.qty;
        p.item_amount += i.amount;
    }
    for x in &edits {
        who.entry(name(&x.by)).or_default().edits += 1;
    }
    let mut by_user: Vec<PersonCount> = who.into_iter().map(|(user, p)| PersonCount { user, ..p }).collect();
    by_user.sort_by_key(|p| -(p.bill_amount + p.item_amount));
    Ok(Cancellations { bills, edits, items, orders, by_user })
}

// ================================================================ 2. purchase summary

#[derive(Serialize, Debug)]
pub struct SupplierBuy {
    pub supplier: String,
    pub invoices: i64,
    pub taxable: i64,
    pub gst: i64,
    pub total: i64,
    pub paid: i64,
    pub due: i64,
}

#[derive(Serialize, Debug)]
pub struct ItemBuy {
    pub name: String,
    pub unit: String,
    pub qty: f64,
    pub amount: i64,
    pub avg_rate: i64,
    pub min_rate: i64,
    pub max_rate: i64,
    pub last_rate: i64,
}

#[derive(Serialize, Debug)]
pub struct PurchaseSummary {
    pub suppliers: Vec<SupplierBuy>,
    pub items: Vec<ItemBuy>,
}

pub fn purchases(conn: &Connection, from: &str, to: &str) -> Res<PurchaseSummary> {
    range(from, to)?;
    let suppliers = rows(
        conn,
        "SELECT s.name, COUNT(*), SUM(p.subtotal), SUM(p.gst), SUM(p.total), SUM(MIN(p.paid, p.total))
         FROM purchases p JOIN suppliers s ON s.id = p.supplier_id
         WHERE p.cancelled = 0 AND p.day BETWEEN ?1 AND ?2 GROUP BY s.id ORDER BY SUM(p.total) DESC",
        &[&from, &to],
        |r| {
            let (total, paid): (i64, i64) = (r.get(4)?, r.get(5)?);
            Ok(SupplierBuy { supplier: r.get(0)?, invoices: r.get(1)?, taxable: r.get(2)?, gst: r.get(3)?, total, paid, due: total - paid })
        },
    )?;
    let items = rows(
        conn,
        "SELECT l.name, COALESCE(m.unit, ''), SUM(l.qty), SUM(l.amount), MIN(l.rate), MAX(l.rate),
                (SELECT l2.rate FROM purchase_lines l2 JOIN purchases p2 ON p2.id = l2.purchase_id
                 WHERE l2.kind = l.kind AND l2.ref_id = l.ref_id AND p2.cancelled = 0 AND p2.day <= ?2 ORDER BY p2.day DESC, l2.id DESC LIMIT 1)
         FROM purchase_lines l JOIN purchases p ON p.id = l.purchase_id
         LEFT JOIN materials m ON l.kind = 'material' AND m.id = l.ref_id
         WHERE p.cancelled = 0 AND p.day BETWEEN ?1 AND ?2 GROUP BY l.kind, l.ref_id ORDER BY SUM(l.amount) DESC",
        &[&from, &to],
        |r| {
            let (qty, amount): (f64, i64) = (r.get(2)?, r.get(3)?);
            Ok(ItemBuy {
                name: r.get(0)?,
                unit: r.get(1)?,
                qty,
                amount,
                avg_rate: if qty > 0.0 { (amount as f64 / qty).round() as i64 } else { 0 },
                min_rate: r.get(4)?,
                max_rate: r.get(5)?,
                last_rate: r.get::<_, Option<i64>>(6)?.unwrap_or(0),
            })
        },
    )?;
    Ok(PurchaseSummary { suppliers, items })
}

// ================================================================ 3. consumption and wastage

#[derive(Serialize, Debug)]
pub struct MaterialUse {
    pub name: String,
    pub unit: String,
    /// cost per unit (last purchase rate)
    pub cost: i64,
    pub opening: f64,
    pub purchased: f64,
    pub used: f64,
    pub wasted: f64,
    /// stock count corrections (+ found more, − missing)
    pub adjusted: f64,
    pub closing: f64,
    pub used_value: i64,
    pub wasted_value: i64,
    pub adjusted_value: i64,
}

#[derive(Serialize, Debug)]
pub struct WasteEntry {
    pub at: String,
    pub material: String,
    pub unit: String,
    pub qty: f64,
    pub value: i64,
    pub note: String,
    pub by: String,
}

#[derive(Serialize, Debug)]
pub struct Consumption {
    pub materials: Vec<MaterialUse>,
    pub waste: Vec<WasteEntry>,
    pub used_value: i64,
    pub wasted_value: i64,
    pub missing_value: i64,
}

/// Raw material movement between two dates: what came in, what the sold dishes used (by recipe), what was thrown
/// away, and what the stock counts found short or extra. A big "missing" (negative adjustment) means stock is
/// leaving without a bill or the recipes are wrong.
pub fn consumption(conn: &Connection, from: &str, to: &str) -> Res<Consumption> {
    range(from, to)?;
    let mats = rows(
        conn,
        "SELECT m.id, m.name, m.unit, m.cost, m.stock,
                COALESCE((SELECT SUM(qty) FROM stock_moves s WHERE s.material_id = m.id AND substr(s.at, 1, 10) > ?2), 0),
                COALESCE((SELECT SUM(qty) FROM stock_moves s WHERE s.material_id = m.id AND substr(s.at, 1, 10) BETWEEN ?1 AND ?2 AND s.kind IN ('purchase','purchase_cancel','opening')), 0),
                COALESCE((SELECT SUM(qty) FROM stock_moves s WHERE s.material_id = m.id AND substr(s.at, 1, 10) BETWEEN ?1 AND ?2 AND s.kind IN ('sale','return')), 0),
                COALESCE((SELECT SUM(qty) FROM stock_moves s WHERE s.material_id = m.id AND substr(s.at, 1, 10) BETWEEN ?1 AND ?2 AND s.kind = 'wastage'), 0),
                COALESCE((SELECT SUM(qty) FROM stock_moves s WHERE s.material_id = m.id AND substr(s.at, 1, 10) BETWEEN ?1 AND ?2 AND s.kind NOT IN ('purchase','purchase_cancel','opening','sale','return','wastage')), 0)
         FROM materials m WHERE m.deleted_at IS NULL ORDER BY m.name COLLATE NOCASE",
        &[&from, &to],
        |r| {
            let (cost, now, after, inn, sale, waste, adj): (i64, f64, f64, f64, f64, f64, f64) = (r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?);
            let closing = now - after;
            let v = |q: f64| (q * cost as f64).round() as i64;
            Ok(MaterialUse {
                name: r.get(1)?,
                unit: r.get(2)?,
                cost,
                opening: closing - inn - sale - waste - adj,
                purchased: inn,
                used: -sale,
                wasted: -waste,
                adjusted: adj,
                closing,
                used_value: v(-sale),
                wasted_value: v(-waste),
                adjusted_value: v(adj),
            })
        },
    )?;
    let materials: Vec<MaterialUse> = mats.into_iter().filter(|m| m.opening != 0.0 || m.purchased != 0.0 || m.used != 0.0 || m.wasted != 0.0 || m.adjusted != 0.0 || m.closing != 0.0).collect();
    let waste = rows(
        conn,
        "SELECT s.at, m.name, m.unit, -s.qty, m.cost, s.note, s.user FROM stock_moves s JOIN materials m ON m.id = s.material_id
         WHERE s.kind = 'wastage' AND substr(s.at, 1, 10) BETWEEN ?1 AND ?2 ORDER BY s.at",
        &[&from, &to],
        |r| {
            let (q, c): (f64, i64) = (r.get(3)?, r.get(4)?);
            Ok(WasteEntry { at: r.get(0)?, material: r.get(1)?, unit: r.get(2)?, qty: q, value: (q * c as f64).round() as i64, note: r.get(5)?, by: r.get(6)? })
        },
    )?;
    Ok(Consumption {
        used_value: materials.iter().map(|m| m.used_value).sum(),
        wasted_value: materials.iter().map(|m| m.wasted_value).sum(),
        missing_value: -materials.iter().map(|m| m.adjusted_value).filter(|v| *v < 0).sum::<i64>(),
        materials,
        waste,
    })
}

// ================================================================ 4. item profit (food cost)

#[derive(Serialize, Debug)]
pub struct ItemProfit {
    pub item_id: i64,
    pub name: String,
    pub category: String,
    pub qty: i64,
    /// sales before GST, after its share of bill discounts
    pub sales: i64,
    /// cost of one (recipe at current material rates, or the last purchase rate for bought-in goods)
    pub unit_cost: i64,
    pub cost: i64,
    pub profit: i64,
    /// cost as % of sales (food cost %)
    pub cost_pct: f64,
    /// 'recipe' | 'purchase' | '' (no cost known)
    pub cost_from: String,
}

#[derive(Serialize, Debug)]
pub struct ItemProfits {
    pub items: Vec<ItemProfit>,
    pub sales: i64,
    pub cost: i64,
    pub profit: i64,
    /// sales of items with no recipe and no purchase rate (their cost is unknown)
    pub unknown_sales: i64,
}

pub fn item_profit(conn: &Connection, from: &str, to: &str) -> Res<ItemProfits> {
    range(from, to)?;
    let sold = rows(
        conn,
        "SELECT l.item_id, MAX(l.name), COALESCE(i.cat, ''), SUM(l.qty),
                SUM(CASE WHEN b.subtotal > 0 THEN l.amount * (b.subtotal - b.discount) * 1.0 / b.subtotal ELSE 0 END),
                (SELECT SUM(r.qty * m.cost) FROM recipes r JOIN materials m ON m.id = r.material_id WHERE r.item_id = l.item_id),
                (SELECT SUM(r.qty * m.cost * c.qty) FROM combo_parts c JOIN recipes r ON r.item_id = c.item_id JOIN materials m ON m.id = r.material_id WHERE c.combo_id = l.item_id),
                (SELECT pl.rate FROM purchase_lines pl JOIN purchases p ON p.id = pl.purchase_id WHERE pl.kind = 'item' AND pl.ref_id = l.item_id AND p.cancelled = 0 ORDER BY p.day DESC, pl.id DESC LIMIT 1)
         FROM bill_lines l JOIN bills b ON b.id = l.bill_id LEFT JOIN items i ON i.id = l.item_id
         WHERE b.deleted_at IS NULL AND b.day BETWEEN ?1 AND ?2
         GROUP BY l.item_id",
        &[&from, &to],
        |r| {
            let (recipe, combo, bought): (Option<f64>, Option<f64>, Option<i64>) = (r.get(5)?, r.get(6)?, r.get(7)?);
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?, r.get::<_, f64>(4)?, recipe, combo, bought))
        },
    )?;
    let mut items = vec![];
    for (item_id, name, category, qty, sales, recipe, combo, bought) in sold {
        let rc = recipe.unwrap_or(0.0) + combo.unwrap_or(0.0);
        let (unit_cost, cost_from) = if rc > 0.0 {
            (rc.round() as i64, "recipe")
        } else if let Some(b) = bought {
            (b, "purchase")
        } else {
            (0, "")
        };
        let sales = sales.round() as i64;
        let cost = unit_cost * qty;
        items.push(ItemProfit {
            item_id,
            name,
            category,
            qty,
            sales,
            unit_cost,
            cost,
            profit: if cost_from.is_empty() { 0 } else { sales - cost },
            cost_pct: if sales > 0 && !cost_from.is_empty() { (cost as f64 * 1000.0 / sales as f64).round() / 10.0 } else { 0.0 },
            cost_from: cost_from.into(),
        });
    }
    items.sort_by_key(|i| -i.profit);
    let known: Vec<&ItemProfit> = items.iter().filter(|i| !i.cost_from.is_empty()).collect();
    Ok(ItemProfits {
        sales: known.iter().map(|i| i.sales).sum(),
        cost: known.iter().map(|i| i.cost).sum(),
        profit: known.iter().map(|i| i.profit).sum(),
        unknown_sales: items.iter().filter(|i| i.cost_from.is_empty()).map(|i| i.sales).sum(),
        items,
    })
}

// ================================================================ 5. dues by age

#[derive(Serialize, Debug, Default, Clone)]
pub struct Ageing {
    pub name: String,
    pub phone: String,
    pub due: i64,
    pub d0_30: i64,
    pub d31_60: i64,
    pub d61_90: i64,
    pub d90: i64,
    /// day of the oldest unpaid bill ('' = due came from an upload / before the records)
    pub oldest: String,
}

#[derive(Serialize, Debug)]
pub struct DuesAgeing {
    pub customers: Vec<Ageing>,
    pub suppliers: Vec<Ageing>,
    pub customer_total: Ageing,
    pub supplier_total: Ageing,
}

/// Spreads a due over the newest unpaid bills (payments clear the oldest first), then buckets by age.
fn age(name: String, phone: String, due: i64, bills: &[(String, i64)], today: chrono::NaiveDate) -> Ageing {
    let mut a = Ageing { name, phone, due, ..Default::default() };
    let mut left = due;
    for (day, amount) in bills {
        if left <= 0 {
            break;
        }
        let part = (*amount).min(left);
        left -= part;
        let days = chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").map(|d| (today - d).num_days()).unwrap_or(999);
        match days {
            ..=30 => a.d0_30 += part,
            31..=60 => a.d31_60 += part,
            61..=90 => a.d61_90 += part,
            _ => a.d90 += part,
        }
        a.oldest = day.clone();
    }
    if left > 0 {
        // older than the records (opening due from an upload)
        a.d90 += left;
        a.oldest = String::new();
    }
    a
}

fn total(list: &[Ageing]) -> Ageing {
    let mut t = Ageing { name: "Total".into(), ..Default::default() };
    for a in list {
        t.due += a.due;
        t.d0_30 += a.d0_30;
        t.d31_60 += a.d31_60;
        t.d61_90 += a.d61_90;
        t.d90 += a.d90;
    }
    t
}

pub fn dues_ageing(conn: &Connection) -> Res<DuesAgeing> {
    let today = chrono::Local::now().date_naive();
    let mut customers = vec![];
    let owed = rows(conn, "SELECT customer, amount FROM credit_balances WHERE amount > 0", &[], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    for (name, due) in owed {
        let bills = rows(
            conn,
            "SELECT b.day, CASE WHEN b.split = 1 THEN COALESCE((SELECT SUM(p.amount) FROM bill_payments p WHERE p.bill_id = b.id AND p.mode = 'Credit'), 0) ELSE b.total END
             FROM bills b WHERE b.customer = ?1 AND b.deleted_at IS NULL AND (b.mode = 'Credit' OR (b.split = 1 AND EXISTS (SELECT 1 FROM bill_payments p WHERE p.bill_id = b.id AND p.mode = 'Credit')))
             ORDER BY b.day DESC, b.id DESC",
            &[&name],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )?;
        let phone: String = conn.query_row("SELECT phone FROM bills WHERE customer = ?1 AND phone != '' ORDER BY id DESC LIMIT 1", params![name], |r| r.get(0)).unwrap_or_default();
        customers.push(age(name, phone, due, &bills, today));
    }
    let mut suppliers = vec![];
    let sup = rows(conn, "SELECT id, name, phone, due FROM suppliers WHERE deleted_at IS NULL AND due > 0", &[], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?)))?;
    for (id, name, phone, due) in sup {
        let bills = rows(
            conn,
            "SELECT day, total - MIN(paid, total) FROM purchases WHERE supplier_id = ?1 AND cancelled = 0 AND total > paid ORDER BY day DESC, id DESC",
            &[&id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )?;
        suppliers.push(age(name, phone, due, &bills, today));
    }
    // most overdue first
    customers.sort_by_key(|a| (-(a.d90 + a.d61_90 + a.d31_60), -a.due));
    suppliers.sort_by_key(|a| (-(a.d90 + a.d61_90 + a.d31_60), -a.due));
    Ok(DuesAgeing { customer_total: total(&customers), supplier_total: total(&suppliers), customers, suppliers })
}

// ================================================================ 6. simple profit & loss

#[derive(Serialize, Debug)]
pub struct Line {
    pub name: String,
    pub amount: i64,
}

#[derive(Serialize, Debug)]
pub struct ProfitLoss {
    /// sales before GST (after discounts and round-off)
    pub sales: i64,
    pub gst_collected: i64,
    pub other_income: Vec<Line>,
    /// purchases before GST (the GST paid is input credit, not a cost, for a GST-registered business)
    pub purchases: i64,
    pub purchase_gst: i64,
    pub expenses: Vec<Line>,
    pub total_income: i64,
    pub total_cost: i64,
    pub profit: i64,
    /// what the sold dishes used at recipe cost, for comparison with purchases
    pub recipe_cost: i64,
}

/// Cash-book categories that only move money already counted elsewhere (bills, purchases): never income or cost.
const NOT_PNL: [&str; 3] = ["Due received", "Purchase", "Supplier payment"];

pub fn profit_loss(conn: &Connection, from: &str, to: &str) -> Res<ProfitLoss> {
    range(from, to)?;
    let (sales, gst): (i64, i64) = conn
        .query_row("SELECT COALESCE(SUM(total - gst), 0), COALESCE(SUM(gst), 0) FROM bills WHERE deleted_at IS NULL AND day BETWEEN ?1 AND ?2", params![from, to], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(e)?;
    let (purchases, purchase_gst): (i64, i64) = conn
        .query_row("SELECT COALESCE(SUM(subtotal), 0), COALESCE(SUM(gst), 0) FROM purchases WHERE cancelled = 0 AND day BETWEEN ?1 AND ?2", params![from, to], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(e)?;
    let by_cat = |kind: &str| -> Res<Vec<Line>> {
        rows(
            conn,
            "SELECT category, SUM(amount) FROM cashbook WHERE deleted_at IS NULL AND kind = ?1 AND day BETWEEN ?2 AND ?3
             AND category NOT IN (?4, ?5, ?6) GROUP BY category ORDER BY SUM(amount) DESC",
            &[&kind, &from, &to, &NOT_PNL[0], &NOT_PNL[1], &NOT_PNL[2]],
            |r| Ok(Line { name: r.get(0)?, amount: r.get(1)? }),
        )
    };
    let other_income = by_cat("income")?;
    let expenses = by_cat("expense")?;
    let recipe_cost = consumption(conn, from, to)?.used_value;
    let total_income = sales + other_income.iter().map(|l| l.amount).sum::<i64>();
    let total_cost = purchases + expenses.iter().map(|l| l.amount).sum::<i64>();
    Ok(ProfitLoss { sales, gst_collected: gst, other_income, purchases, purchase_gst, expenses, total_income, total_cost, profit: total_income - total_cost, recipe_cost })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn day(n: i64) -> String {
        (chrono::Local::now().date_naive() - chrono::Duration::days(n)).to_string()
    }

    #[test]
    fn ageing_puts_a_due_on_the_newest_unpaid_bills() {
        let today = chrono::Local::now().date_naive();
        // ₹1,500 due; bills of ₹1,000 (5 days ago), ₹800 (45 days), ₹700 (100 days): payments cleared the oldest
        let a = age("Ravi".into(), "".into(), 150000, &[(day(5), 100000), (day(45), 80000), (day(100), 70000)], today);
        assert_eq!((a.d0_30, a.d31_60, a.d61_90, a.d90, a.oldest.clone()), (100000, 50000, 0, 0, day(45)));
        // a due larger than the bills on record: the rest is old (uploaded opening due)
        let b = age("Old".into(), "".into(), 50000, &[(day(10), 20000)], today);
        assert_eq!((b.d0_30, b.d90, b.oldest.as_str()), (20000, 30000, ""));
        let t = total(&[a, b]);
        assert_eq!((t.due, t.d0_30 + t.d31_60 + t.d61_90 + t.d90), (200000, 200000));
    }

    #[test]
    fn reports_read_the_books_correctly() {
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        db::migrate_for_tests(&c);
        let now = db::now_iso();
        let t = day(0);
        // a dish with a recipe: 0.2 kg paneer at ₹300/kg = ₹60 cost
        c.execute("INSERT INTO materials(name, unit, stock, cost, updated_at) VALUES ('Paneer','kg',0,0,?1)", params![now]).unwrap();
        c.execute("INSERT INTO items(uid,code,name,cat,price,gst,kind,updated_at) VALUES ('i1','P1','Paneer Tikka','Starters',20000,5,'menu',?1)", params![now]).unwrap();
        c.execute("INSERT INTO recipes(item_id, material_id, qty) VALUES (1, 1, 0.2)", []).unwrap();
        c.execute("INSERT INTO suppliers(name, created_at) VALUES ('Shiv Dairy', ?1)", params![now]).unwrap();
        crate::ops::save_purchase(&mut c, serde_json::from_value(serde_json::json!({
            "supplier_id": 1, "invoice_no": "A1", "day": t, "paid": 100000, "mode": "Cash",
            "lines": [{ "kind": "material", "id": 1, "qty": 5.0, "rate": 30000, "gst": 5 }]
        })).unwrap()).unwrap();
        // two bills of 2 tikka each; one gets cancelled
        for _ in 0..2 {
            db::save_bill(&mut c, serde_json::from_value(serde_json::json!({ "customer": "Walk-in Customer", "mode": "Cash", "discount": 0, "lines": [{ "item_id": 1, "qty": 2 }] })).unwrap()).unwrap();
        }
        let second: String = c.query_row("SELECT no FROM bills ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).unwrap();
        db::cancel_bill(&mut c, &second, "Customer left").unwrap();
        crate::ops::adjust_stock(&mut c, 1, 0.5, "wastage", "Spoiled").unwrap();
        crate::biz::add_cash(&c, crate::biz::CashInput { kind: "expense".into(), category: "Electricity".into(), amount: 50000, mode: "Cash".into(), note: String::new(), day: None }).unwrap();

        let x = cancellations(&c, &t, &t).unwrap();
        assert_eq!((x.bills.len(), x.bills[0].reason.as_str(), x.bills[0].total), (1, "Customer left", 42000));

        let p = purchases(&c, &t, &t).unwrap();
        assert_eq!((p.suppliers[0].total, p.suppliers[0].paid, p.suppliers[0].due), (157500, 100000, 57500));
        assert_eq!((p.items[0].qty, p.items[0].avg_rate, p.items[0].unit.as_str()), (5.0, 30000, "kg"));

        let u = consumption(&c, &t, &t).unwrap();
        let m = &u.materials[0];
        // bought 5, sold 2 bills × 2 × 0.2 = 0.8 then 0.4 came back on cancel, 0.5 wasted
        assert!((m.purchased - 5.0).abs() < 1e-9 && (m.used - 0.4).abs() < 1e-9 && (m.wasted - 0.5).abs() < 1e-9, "{m:?}");
        assert!((m.closing - 4.1).abs() < 1e-9 && m.opening.abs() < 1e-9, "{m:?}");
        assert_eq!((u.used_value, u.wasted_value, u.waste[0].note.as_str()), (12000, 15000, "Spoiled"));

        let ip = item_profit(&c, &t, &t).unwrap();
        let i = &ip.items[0];
        assert_eq!((i.qty, i.sales, i.unit_cost, i.cost, i.profit, i.cost_pct, i.cost_from.as_str()), (2, 40000, 6000, 12000, 28000, 30.0, "recipe"));

        let pl = profit_loss(&c, &t, &t).unwrap();
        // sales ₹400 + GST ₹20 (₹420 bill); purchase ₹1,500 + GST ₹75; electricity ₹500; the purchase payment is not counted twice
        assert_eq!((pl.sales, pl.gst_collected, pl.purchases, pl.purchase_gst), (40000, 2000, 150000, 7500));
        assert_eq!(pl.expenses.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), vec!["Electricity"]);
        assert_eq!((pl.total_cost, pl.profit, pl.recipe_cost), (200000, -160000, 12000));

        let d = dues_ageing(&c).unwrap();
        assert_eq!((d.suppliers.len(), d.supplier_total.due, d.supplier_total.d0_30), (1, 57500, 57500));
    }
}
