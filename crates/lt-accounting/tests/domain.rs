use chrono::NaiveDate;
use lt_accounting::models::{
    normalize_posting, page_offset, reverse_lines, signed_delta, EntrySide, PostJournalLine,
    PostJournalRequest,
};
use rust_decimal::Decimal;
use uuid::Uuid;

fn line(code: &str, side: EntrySide, amount: i64) -> PostJournalLine {
    PostJournalLine {
        account_code: code.into(),
        side,
        amount: Decimal::new(amount, 0),
        party_type: None,
        party_id: None,
        party_name: None,
    }
}

fn request() -> PostJournalRequest {
    PostJournalRequest {
        organization_id: Uuid::new_v4(),
        actor_id: Uuid::new_v4(),
        entry_date: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        memo: "unit".into(),
        source_type: "manual".into(),
        source_id: None,
        base_currency: "HKD".into(),
        orig_currency: None,
        exchange_rate: None,
        idempotency_key: "unit".into(),
        lines: vec![
            line("1001", EntrySide::Debit, 10),
            line("4001", EntrySide::Credit, 10),
        ],
    }
}

#[test]
fn m05_unit_balance_direction_and_exact_4dp_normalization() {
    let mut input = request();
    input.lines[0].amount = Decimal::new(10001, 4);
    input.lines[1].amount = Decimal::new(10001, 4);
    let normalized = normalize_posting(input).unwrap();
    assert_eq!(normalized.lines[0].amount.to_string(), "1.0001");
    assert_eq!(
        signed_delta(EntrySide::Debit, Decimal::new(5, 0)),
        Decimal::new(5, 0)
    );
    assert_eq!(
        signed_delta(EntrySide::Credit, Decimal::new(5, 0)),
        Decimal::new(-5, 0)
    );
}

#[test]
fn m05_unit_reversal_swaps_every_side_without_changing_amount_or_party() {
    let mut lines = vec![
        line("1101", EntrySide::Debit, 25),
        line("4001", EntrySide::Credit, 25),
    ];
    lines[0].party_type = Some("client".into());
    lines[0].party_id = Some(Uuid::new_v4());
    lines[0].party_name = Some("客戶".into());
    let reversed = reverse_lines(&lines);
    assert_eq!(reversed[0].side, EntrySide::Credit);
    assert_eq!(reversed[1].side, EntrySide::Debit);
    assert_eq!(reversed[0].amount, lines[0].amount);
    assert_eq!(reversed[0].party_id, lines[0].party_id);
    assert_eq!(reversed[0].party_name, lines[0].party_name);
}

#[test]
fn m05_unit_pagination_is_bounded_and_overflow_safe() {
    assert_eq!(page_offset(2, 20).unwrap(), (2, 20, 20));
    assert_eq!(
        page_offset(1_000_000, 100).unwrap(),
        (1_000_000, 100, 99_999_900)
    );
    for (page, per_page) in [
        (-1, -9),
        (0, 20),
        (1, 0),
        (1_000_001, 20),
        (1, 101),
        (i64::MAX, i64::MAX),
    ] {
        let error = page_offset(page, per_page).unwrap_err();
        assert_eq!(error.code(), lt_core::ErrorCode::InvalidPagination);
        assert_eq!(error.code().http_status(), 400);
    }
}
