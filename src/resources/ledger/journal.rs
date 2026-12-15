//! Lossless wire format for the game's double-entry USD journal. Every
//! receipt keeps its date, narration, posting order and exact decimal. Common
//! descriptions and account pairs only need to appear once in a checkpoint.
//! Richer entries and earlier saves can still use the full rustledger form.
use super::{Amount, Decimal, NaiveDate, Posting, Transaction, USD};
use chrono::Datelike;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use std::collections::HashMap;

#[derive(Serialize, Deserialize)]
struct Journal {
    descriptions: Vec<(String, String, String)>,
    entries: Vec<(i32, usize, Decimal)>,
}

impl Journal {
    fn pack(transactions: &[Transaction]) -> Option<Self> {
        let mut keys = HashMap::new();
        let mut descriptions = Vec::new();
        let mut entries = Vec::with_capacity(transactions.len());
        for tx in transactions {
            let [first, second] = tx.postings.as_slice() else {
                return None;
            };
            let first_amount = first.amount()?;
            let second_amount = second.amount()?;
            if tx.flag != '*'
                || tx.payee.is_some()
                || !tx.tags.is_empty()
                || !tx.links.is_empty()
                || !tx.meta.is_empty()
                || tx.postings.iter().any(|p| {
                    p.cost.is_some() || p.price.is_some() || p.flag.is_some() || !p.meta.is_empty()
                })
                || first_amount.currency != USD
                || second_amount.currency != USD
                || first_amount.number != -second_amount.number
                || first_amount.number.scale() != second_amount.number.scale()
            {
                return None;
            }
            let key = (
                tx.narration.as_ref(),
                first.account.as_ref(),
                second.account.as_ref(),
            );
            let index = *keys.entry(key).or_insert_with(|| {
                let i = descriptions.len();
                descriptions.push((key.0.to_owned(), key.1.to_owned(), key.2.to_owned()));
                i
            });
            entries.push((tx.date.num_days_from_ce(), index, first_amount.number));
        }
        Some(Self {
            descriptions,
            entries,
        })
    }

    fn unpack(self) -> Option<Vec<Transaction>> {
        self.entries
            .into_iter()
            .map(|(day, key, amount)| {
                let date = NaiveDate::from_num_days_from_ce_opt(day)?;
                let (label, first, second) = self.descriptions.get(key)?;
                Some(
                    Transaction::new(date, label.as_str())
                        .with_posting(Posting::new(first.as_str(), Amount::new(amount, USD)))
                        .with_posting(Posting::new(second.as_str(), Amount::new(-amount, USD))),
                )
            })
            .collect()
    }
}

pub(super) fn serialize<S: Serializer>(
    journal: &[Transaction],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match Journal::pack(journal) {
        Some(packed) => packed.serialize(serializer),
        None => journal.serialize(serializer),
    }
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Transaction>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Compact(Journal),
        Full(Vec<Transaction>),
    }
    match Stored::deserialize(deserializer)? {
        Stored::Compact(data) => data
            .unpack()
            .ok_or_else(|| D::Error::custom("invalid journal date or account")),
        Stored::Full(journal) => Ok(journal),
    }
}

#[cfg(test)]
mod tests {
    use crate::resources::GameState;

    #[test]
    fn compact_receipts_and_rich_postings_both_round_trip() {
        let mut game = GameState::default();
        game.add_fleet_contract_revenue(190.10, "Terminal Δ");
        game.add_warranty_recovery(25.98);
        game.add_energy_cost(8.11);
        game.spend_rent(23500.);
        game.refund_build(234);
        game.add_charging_revenue(0.01);
        for rich in [false, true] {
            if rich {
                game.ledger.journal[1] = game.ledger.journal[1].clone().with_tag("review");
            }
            let stored = serde_json::to_value(&game).unwrap();
            assert_eq!(stored["ledger"]["journal"].is_array(), rich);
            let loaded: GameState = serde_json::from_value(stored).unwrap();
            assert_eq!(loaded.ledger.journal, game.ledger.journal);
            assert!(loaded.ledger.is_balanced());
            assert!(loaded.ledger.verify_cash(game.cash).is_ok());
        }
    }
}
