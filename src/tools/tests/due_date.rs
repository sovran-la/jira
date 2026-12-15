//! The due date check: real calendar days only, written `YYYY-MM-DD`.

use crate::tools::fields::{DueDate, due_date, is_calendar_date};

#[test]
fn test_valid_dates() {
    for date in [
        "2027-01-15",
        "2027-12-31",
        "2027-04-30",
        "2027-02-28",
        "0001-01-01",
        "9999-12-31",
    ] {
        assert!(is_calendar_date(date), "{date}");
    }
}

#[test]
fn test_leap_days() {
    for leap in ["2028-02-29", "2000-02-29", "2400-02-29", "2024-02-29"] {
        assert!(is_calendar_date(leap), "{leap}");
    }
    for not_leap in ["2027-02-29", "1900-02-29", "2100-02-29", "2026-02-29"] {
        assert!(!is_calendar_date(not_leap), "{not_leap}");
    }
}

#[test]
fn test_rejected_strings() {
    for bad in [
        "2027-02-30",
        "next friday",
        "2027-1-5",
        "2027-01-5",
        "2027-1-05",
        "",
        "2027",
        "2027-01",
        "2027-04-31",
        "2027-06-31",
        "2027-09-31",
        "2027-11-31",
        "2027-13-01",
        "2027-00-01",
        "2027-01-00",
        "0000-01-01",
        "2027/01/15",
        "15-01-2027",
        "2027-01-15 ",
        " 2027-01-15",
        "2027-01-15T10:00",
        "+027-01-15",
        "２０２７-01-15",
        "2027-0a-15",
        "20270115",
    ] {
        assert!(!is_calendar_date(bad), "{bad:?}");
    }
}

#[test]
fn test_parsing_trims_and_knows_none_only_on_edit() {
    assert_eq!(
        due_date(" 2027-01-15 ", false).unwrap(),
        DueDate::On("2027-01-15".into())
    );
    assert_eq!(due_date("none", true).unwrap(), DueDate::Clear);
    assert_eq!(due_date("NoNe", true).unwrap(), DueDate::Clear);
    assert!(due_date("none", false).is_err());
    assert!(due_date("next friday", true).is_err());
}
