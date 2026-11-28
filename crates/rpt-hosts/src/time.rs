// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Timestamps of the hosts' JSON as Unix seconds.

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Unix seconds of an ISO 8601 text (`2026-11-20T09:00:00Z`, `…+02:00`, with or without
/// fractions); `0` when it is not a timestamp.
pub fn iso(text: &str) -> i64 {
    parse(text).unwrap_or(0)
}

fn parse(text: &str) -> Option<i64> {
    let (date, rest) = text.trim().split_once(['T', ' '])?;
    let mut d = date.split('-');
    let (y, m, day): (i64, i64, i64) = (
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
    );
    let (clock, offset) = match rest.find(['Z', 'z', '+']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => match rest.rfind('-') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "Z"),
        },
    };
    let mut c = clock.split(':');
    let h: i64 = c.next()?.parse().ok()?;
    let min: i64 = c.next()?.parse().ok()?;
    let sec: i64 = c
        .next()
        .and_then(|s| s.split('.').next())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let shift = match offset.as_bytes().first() {
        Some(b'+') | Some(b'-') => {
            let sign = if offset.starts_with('-') { -1 } else { 1 };
            let digits: String = offset[1..].chars().filter(char::is_ascii_digit).collect();
            let oh: i64 = digits.get(..2).and_then(|s| s.parse().ok()).unwrap_or(0);
            let om: i64 = digits.get(2..4).and_then(|s| s.parse().ok()).unwrap_or(0);
            sign * (oh * 3600 + om * 60)
        }
        _ => 0,
    };
    Some(days_from_civil(y, m, day) * 86_400 + h * 3600 + min * 60 + sec - shift)
}

#[cfg(test)]
mod tests {
    use super::iso;

    #[test]
    fn parses_the_forms_the_hosts_use() {
        assert_eq!(iso("1970-01-02T00:00:00Z"), 86_400);
        assert_eq!(
            iso("2026-11-27T10:00:00+01:00"),
            iso("2026-11-27T09:00:00Z")
        );
        assert_eq!(
            iso("2026-11-27T10:00:00.123456+00:00"),
            iso("2026-11-27T10:00:00Z")
        );
        assert_eq!(
            iso("2026-11-27T10:00:00-05:00"),
            iso("2026-11-27T15:00:00Z")
        );
        assert_eq!(iso("nonsense"), 0);
    }
}
