//! Read-only company records for both solo and connected views.
use super::*;
use kilowatt_tycoon::resources::{Account, Ledger};
use std::collections::HashMap;

const PAGE: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Page {
    tab: LedgerTab,
    count: usize,
    offset: usize,
    generation: u64,
}

impl Page {
    pub(super) fn new(
        tab: LedgerTab,
        count: usize,
        generation: u64,
        previous: Option<&Sheet>,
    ) -> Self {
        // Stay on the same historical entries while the host is appending.
        // A fresh subscription can replace the journal at the same length.
        let offset = match previous {
            Some(Sheet::Ledger(old))
                if tab == LedgerTab::Journal
                    && old.tab == tab
                    && old.generation == generation
                    && old.offset > 0
                    && old.count <= count =>
            {
                old.offset + (count - old.count)
            }
            _ => 0,
        };
        Self {
            tab,
            count,
            offset,
            generation,
        }
    }

    pub(super) fn navigate(&mut self, button: ButtonKind) {
        match button {
            ButtonKind::Newer => self.offset = self.offset.saturating_sub(PAGE),
            ButtonKind::Older if self.offset + PAGE < self.count => self.offset += PAGE,
            _ => {}
        }
    }

    pub(super) fn draw(&self, p: &mut ChildSpawnerCommands, ui: &Face, ledger: &Ledger) {
        p.spawn(row(8.)).with_children(|p| {
            for (tab, title) in [
                (LedgerTab::Journal, "Journal"),
                (LedgerTab::Balances, "Balances"),
            ] {
                ui.button(
                    p,
                    ButtonKind::Tab(self.tab == tab),
                    title,
                    (
                        ui::LedgerTabButton { tab },
                        Name::new(format!("Ledger {title}")),
                    ),
                );
            }
            p.spawn(fill());
            p.spawn(ui.text("Cash on hand", 15., BODY));
            p.spawn((
                Name::new("Ledger/Cash"),
                ui.text(usd(ledger.cash_balance()), 21., PAPER),
            ));
        });
        match self.tab {
            LedgerTab::Journal => journal(p, ui, ledger, self.offset),
            LedgerTab::Balances => balances(p, ui, ledger),
        }
    }
}

struct Entry<'a> {
    date: String,
    description: &'a str,
    postings: String,
    amount: Decimal,
    balance: Decimal,
}

// Work backwards from the cached cash balance, preserving exact cents
// across page breaks. Opening a long game only spawns one page of rows.
fn entries(ledger: &Ledger, offset: usize) -> impl Iterator<Item = Entry<'_>> {
    ledger
        .journal
        .iter()
        .rev()
        .scan(ledger.cash_balance(), |balance, txn| {
            let amount: Decimal = txn
                .postings
                .iter()
                .filter(|post| post.account.as_ref() == Account::Cash.beancount_name())
                .filter_map(|post| post.amount().map(|v| v.number))
                .sum();
            let closing = *balance;
            *balance -= amount;
            Some((txn, amount, closing))
        })
        .skip(offset)
        .take(PAGE)
        .map(|(txn, amount, balance)| {
            let postings = txn
                .postings
                .iter()
                .filter_map(|post| {
                    let number = post.amount()?.number;
                    let side = if number.is_sign_negative() {
                        "Credit"
                    } else {
                        "Debit"
                    };
                    let name = post.account.as_ref();
                    let label = Account::from_beancount_name(name)
                        .map_or(name, |account| account.display_label());
                    Some(format!("{side} {label}  {}", usd(number.abs())))
                })
                .collect::<Vec<_>>()
                .join("    ·    ");
            Entry {
                date: ledger.date_label(txn.date),
                description: txn.narration.as_str(),
                postings,
                amount,
                balance,
            }
        })
}

fn transaction(p: &mut ChildSpawnerCommands, ui: &Face, item: Option<(usize, Entry<'_>)>) {
    let header = item.is_none();
    p.spawn((
        Node {
            width: percent(100),
            min_height: px(38),
            padding: UiRect::axes(px(14), px(8)),
            border: UiRect::bottom(px(1)),
            ..col(4.)
        },
        BorderColor::all(LINE),
        BackgroundColor(if header { RAISED } else { INK }),
    ))
    .with_children(|p| {
        let mut labels = ["Date", "Description", "Cash change", "Cash balance"];
        let mut tone = PAPER;
        let (amount, balance);
        if let Some((_, entry)) = &item {
            amount = usd(entry.amount);
            balance = usd(entry.balance);
            labels = [&entry.date, entry.description, &amount, &balance];
            tone = if entry.amount.is_sign_negative() {
                RED
            } else {
                MINT
            };
        }
        p.spawn(row(16.)).with_children(|p| {
            for (i, label) in labels.into_iter().enumerate() {
                let align = if i > 1 { Justify::Right } else { Justify::Left };
                let color = if header || i == 0 {
                    BODY
                } else if i == 2 {
                    tone
                } else {
                    PAPER
                };
                let cell = match i {
                    1 => fill(),
                    _ => Node {
                        width: px(if i == 0 { 68 } else { 134 }),
                        flex_shrink: 0.,
                        ..default()
                    },
                };
                let mut text = p.spawn((
                    ui.text(label, if header { 14. } else { 16. }, color),
                    cell,
                    TextLayout::default().with_justify(align),
                ));
                if let Some((index, _)) = &item {
                    let field = ["Date", "Description", "Change", "Balance"][i];
                    text.insert(Name::new(format!("Ledger/{index}/{field}")));
                }
            }
        });
        if let Some((index, entry)) = item {
            p.spawn((
                Name::new(format!("Ledger/{index}/Postings")),
                ui.text(entry.postings, 14., BODY),
                Node {
                    margin: UiRect::left(px(84)),
                    ..default()
                },
            ));
        }
    });
}

fn journal(p: &mut ChildSpawnerCommands, ui: &Face, ledger: &Ledger, offset: usize) {
    let count = ledger.transaction_count();
    transaction(p, ui, None);
    scroll(p, 0., |p| {
        if count == 0 {
            p.spawn(ui.text("No transactions yet.", 16., BODY));
        }
        for (index, item) in entries(ledger, offset).enumerate() {
            transaction(p, ui, Some((index, item)));
        }
    });
    if count == 0 {
        return;
    }
    p.spawn(row(10.)).with_children(|p| {
        let shown = if count == 1 {
            "1 transaction".to_owned()
        } else if count <= PAGE {
            format!("{count} transactions   ·   Newest first")
        } else {
            format!(
                "{}–{} of {count} transactions   ·   Newest first",
                offset + 1,
                (offset + PAGE).min(count)
            )
        };
        p.spawn((ui.text(shown, 15., BODY), fill()));
        if offset > 0 {
            ui.button(p, ButtonKind::Newer, "Newer", Name::new("Ledger newer"));
        }
        if offset + PAGE < count {
            ui.button(p, ButtonKind::Older, "Older", Name::new("Ledger older"));
        }
    });
}

// Read every posting once when the sheet changes. Checking each account
// separately would scan a long company's whole journal for every row.
#[derive(Default)]
struct Totals<'a> {
    amounts: HashMap<&'a str, Decimal>,
    debits: Decimal,
    credits: Decimal,
}

impl<'a> Totals<'a> {
    fn read(ledger: &'a Ledger) -> Self {
        let mut totals = Self::default();
        for post in ledger.journal.iter().flat_map(|txn| &txn.postings) {
            let Some(amount) = post.amount() else {
                continue;
            };
            *totals.amounts.entry(post.account.as_ref()).or_default() += amount.number;
            if amount.number.is_sign_negative() {
                totals.credits -= amount.number;
            } else {
                totals.debits += amount.number;
            }
        }
        totals
    }

    // Assets and opening equity are shown as balances. Income and
    // expenses use the direction of their effect on cash.
    fn display(&self, account: Account) -> Decimal {
        let value = self
            .amounts
            .get(account.beancount_name())
            .copied()
            .unwrap_or_default();
        match account {
            Account::Cash | Account::Equipment => value,
            _ => -value,
        }
    }
}

fn balances(p: &mut ChildSpawnerCommands, ui: &Face, ledger: &Ledger) {
    let totals = Totals::read(ledger);
    scroll(p, 3., |p| {
        for (section, accounts) in [
            ("Assets", &[Account::Cash, Account::Equipment][..]),
            ("Equity", &[Account::Opening][..]),
            ("Income", Account::ALL_INCOME),
            ("Expenses", Account::ALL_EXPENSES),
        ] {
            p.spawn((
                ui.text(section, 18., GOLD),
                Node {
                    margin: UiRect::vertical(px(6)),
                    ..default()
                },
            ));
            let mut any = false;
            for &account in accounts {
                let signed = totals.display(account);
                if (account.is_income() || account.expense_category().is_some()) && signed.is_zero()
                {
                    continue;
                }
                let tone = if signed.is_sign_negative() {
                    RED
                } else if account.is_income() || account.is_contra() {
                    MINT
                } else {
                    PAPER
                };
                p.spawn((
                    Node {
                        border_radius: BorderRadius::all(px(6)),
                        justify_content: JustifyContent::SpaceBetween,
                        padding: UiRect::axes(px(14), px(7)),
                        ..row(10.)
                    },
                    BackgroundColor(RAISED),
                ))
                .with_children(|p| {
                    p.spawn(ui.text(account.display_label(), 16., BODY));
                    p.spawn((
                        Name::new(format!("Ledger/{}", account.beancount_name())),
                        ui.text(usd(signed), 16., tone),
                    ));
                });
                any = true;
            }
            if !any {
                p.spawn(ui.text("No activity yet.", 15., BODY));
            }
        }
    });
    let (message, tint) = if totals.debits == totals.credits {
        ("Balanced", MINT)
    } else {
        ("Out of balance", RED)
    };
    p.spawn((
        Name::new("Ledger/Totals"),
        ui.text(
            format!(
                "{}    ·    Debits {}    ·    Credits {}",
                message,
                usd(totals.debits),
                usd(totals.credits)
            ),
            16.,
            tint,
        ),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previous_page_retains_cents_and_running_cash() {
        let mut ledger = Ledger::with_opening_balance(1234.);
        ledger.record_expense(0.21, Account::Energy, "Meter");
        for _ in 0..PAGE {
            ledger.record_revenue(0.09, Account::Charging, "Session");
        }
        let latest = entries(&ledger, 0).collect::<Vec<_>>();
        assert_eq!(latest.len(), PAGE);
        assert_eq!(usd(latest[0].balance), "$1,234.87");
        let older = entries(&ledger, PAGE).collect::<Vec<_>>();
        assert_eq!(older.len(), 2);
        assert_eq!(older[0].description, "Meter");
        assert_eq!(usd(older[0].amount), "-$0.21");
        assert_eq!(usd(older[0].balance), "$1,233.79");
        assert_eq!(usd(older[1].balance), "$1,234.00");
        assert!(entries(&ledger, PAGE * 2).next().is_none());
    }

    #[test]
    fn a_rejoin_resets_the_page_even_when_the_transaction_count_matches() {
        let mut page = Page::new(LedgerTab::Journal, 20, 1, None);
        page.navigate(ButtonKind::Older);
        assert_eq!(page.offset, PAGE);
        let old = Sheet::Ledger(page);
        let appended = Page::new(LedgerTab::Journal, 22, 1, Some(&old));
        assert_eq!(appended.offset, PAGE + 2);
        let joined = Page::new(LedgerTab::Journal, 20, 2, Some(&old));
        assert_eq!(joined.offset, 0);
        assert!(old != Sheet::Ledger(joined));
        assert_eq!(Page::new(LedgerTab::Journal, 2, 1, Some(&old)).offset, 0);
        assert_eq!(Page::new(LedgerTab::Balances, 20, 1, Some(&old)).offset, 0);
    }

    #[test]
    fn every_income_and_expense_retains_its_own_line_and_sign_after_restore() {
        let mut ledger = Ledger::with_opening_balance(500.);
        let mut expected = Vec::new();
        // Deliberately use different values. Summing two categories into
        // one can preserve the cash balance while hiding an entire account.
        for &account in Account::ALL_INCOME.iter().chain(Account::ALL_EXPENSES) {
            let amount = 1 + expected.len() as i32;
            let label = account.display_label();
            if account == Account::WarrantyRecovery {
                ledger.record_contra_expense(amount as f32, account, label);
            } else if account.is_income() {
                ledger.record_revenue(amount as f32, account, label);
            } else {
                ledger.record_expense(amount as f32, account, label);
            }
            let sign = if account.is_income() || account == Account::WarrantyRecovery {
                1
            } else {
                -1
            };
            expected.push((account, Decimal::from(sign * amount)));
        }
        let saved = serde_json::to_string(&ledger).unwrap();
        let restored: Ledger = serde_json::from_str(&saved).unwrap();
        let totals = Totals::read(&restored);
        let mut cash = Decimal::from(500);
        for (account, value) in expected {
            assert_eq!(
                Account::from_beancount_name(account.beancount_name()),
                Some(account)
            );
            assert_eq!(totals.display(account), value, "{account:?}");
            cash += value;
        }
        assert_eq!(totals.display(Account::Cash), cash);
        assert_eq!(totals.debits, totals.credits);
    }

    #[test]
    fn journal_and_balances_show_both_sides_of_every_sale_purchase_and_recovery() {
        let mut ledger = Ledger::with_opening_balance(1500.);
        ledger.record_capex(500., "Install");
        ledger.record_capex_refund(100., "Sell");
        ledger.record_revenue(2.32, Account::Charging, "Session");
        ledger.record_expense(8.25, Account::RepairParts, "Parts");
        ledger.record_contra_expense(7.15, Account::WarrantyRecovery, "Claim");
        let restored: Ledger =
            serde_json::from_str(&serde_json::to_string(&ledger).unwrap()).unwrap();
        let rows: Vec<_> = entries(&restored, 0).collect();
        assert_eq!(
            rows[0].postings,
            "Debit Cash  $7.15    ·    Credit Warranty Recovery  $7.15"
        );
        assert_eq!(
            rows[1].postings,
            "Debit Repair Parts  $8.25    ·    Credit Cash  $8.25"
        );
        assert_eq!(
            rows[2].postings,
            "Debit Cash  $2.32    ·    Credit Charging  $2.32"
        );
        assert_eq!(
            rows[4].postings,
            "Debit Equipment  $500.00    ·    Credit Cash  $500.00"
        );
        let totals = Totals::read(&restored);
        assert_eq!(totals.display(Account::Cash), rows[0].balance);
        assert_eq!(usd(totals.display(Account::Cash)), "$1,101.22");
        assert_eq!(usd(totals.display(Account::Equipment)), "$400.00");
        assert_eq!(usd(totals.display(Account::Opening)), "$1,500.00");
        assert_eq!(usd(totals.display(Account::Charging)), "$2.32");
        assert_eq!(usd(totals.display(Account::RepairParts)), "-$8.25");
        assert_eq!(usd(totals.display(Account::WarrantyRecovery)), "$7.15");
        assert_eq!(totals.debits, totals.credits);
        assert_eq!(usd(totals.debits), "$2,117.72");
    }
}
