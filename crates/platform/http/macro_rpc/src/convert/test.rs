use chrono::{DateTime, Utc};
use pretty_assertions::assert_eq;

use super::{ConversionError, date_time, enumeration, narrow, required, timestamp};

#[derive(Debug, PartialEq)]
enum Proto {
    Unspecified,
    On,
}

impl TryFrom<i32> for Proto {
    type Error = ();

    fn try_from(value: i32) -> Result<Self, ()> {
        match value {
            0 => Ok(Self::Unspecified),
            1 => Ok(Self::On),
            _ => Err(()),
        }
    }
}

fn domain(proto: Proto) -> Option<bool> {
    match proto {
        Proto::Unspecified => None,
        Proto::On => Some(true),
    }
}

#[test]
fn an_enum_reads_known_values_and_refuses_unspecified_and_unknown_ones() {
    assert_eq!(enumeration(1, "power", domain), Ok(true));
    assert_eq!(
        enumeration(0, "power", domain),
        Err(ConversionError::Missing { field: "power" })
    );
    assert_eq!(
        enumeration(7, "power", domain),
        Err(ConversionError::Invalid {
            field: "power",
            reason: "unknown value 7".to_owned(),
        })
    );
}

#[test]
fn narrowing_refuses_what_does_not_fit() {
    assert_eq!(narrow::<u8>(255, "vcpus"), Ok(255));
    assert_eq!(
        narrow::<u8>(256, "vcpus"),
        Err(ConversionError::Invalid {
            field: "vcpus",
            reason: "256 is out of range".to_owned(),
        })
    );
}

#[test]
fn a_time_survives_the_round_trip_and_a_missing_one_is_refused() {
    let time: DateTime<Utc> = "2026-11-17T12:00:00.123456789Z".parse().unwrap();

    assert_eq!(date_time(Some(timestamp(time)), "created_at"), Ok(time));
    assert_eq!(
        date_time(None, "created_at"),
        Err(ConversionError::Missing {
            field: "created_at"
        })
    );
    assert_eq!(
        date_time(
            Some(prost_types::Timestamp {
                seconds: 0,
                nanos: -1,
            }),
            "created_at"
        ),
        Err(ConversionError::Invalid {
            field: "created_at",
            reason: "negative nanos".to_owned(),
        })
    );
    assert_eq!(
        required(None::<u8>, "host"),
        Err(ConversionError::Missing { field: "host" })
    );
}

#[test]
fn a_timestamp_with_a_leap_second_of_nanos_is_refused() {
    let leap = prost_types::Timestamp {
        seconds: 59,
        nanos: 1_000_000_000,
    };

    assert_eq!(
        date_time(Some(leap), "created_at"),
        Err(ConversionError::Invalid {
            field: "created_at",
            reason: "nanos 1000000000 above 999999999".to_owned(),
        })
    );
}
