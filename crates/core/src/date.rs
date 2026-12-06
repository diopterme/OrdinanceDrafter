//! 날짜 계산: 공고 마감일, 부칙 시행일, 「2026. 10. 8.」 꼴. 날짜는 `yyyyMMdd` 글로 주고받는다.

/// 1970-01-01부터 날 수(Howard Hinnant days_from_civil).
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if m <= 2 {
            yoe + era * 400 + 1
        } else {
            yoe + era * 400
        },
        m,
        d,
    )
}

/// `yyyyMMdd` → 날 수. 날짜가 아니면 None.
pub(crate) fn parse(s: &str) -> Option<i64> {
    if s.len() != 8 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (y, m, d) = (
        s[..4].parse().ok()?,
        s[4..6].parse().ok()?,
        s[6..].parse().ok()?,
    );
    let z = days(y, m, d);
    (civil(z) == (y, m, d)).then_some(z)
}

fn ymd(z: i64) -> String {
    let (y, m, d) = civil(z);
    format!("{y:04}{m:02}{d:02}")
}

/// 「2026. 10. 8.」
pub fn dotted(s: &str) -> String {
    match parse(s).map(civil) {
        Some((y, m, d)) => format!("{y}. {m}. {d}."),
        None => s.to_string(),
    }
}

/// 토ㆍ일요일과 양력 공휴일.
// ponytail: 설ㆍ추석ㆍ부처님오신날ㆍ대체공휴일ㆍ선거일은 모른다. 공휴일 달력을 받게 되면 여기서 본다.
fn is_day_off(z: i64) -> bool {
    const FIXED: [&str; 8] = [
        "0101", "0301", "0505", "0606", "0815", "1003", "1009", "1225",
    ];
    let weekday = (z + 4).rem_euclid(7); // 0 = 일요일
    weekday == 0 || weekday == 6 || FIXED.contains(&&ymd(z)[4..])
}

/// 다음 날부터 세어 `days`일째 날(쉬는 날이면 그다음 일하는 날).
pub fn deadline_in(date: &str, days: i64) -> Option<String> {
    let mut z = parse(date)? + days;
    while is_day_off(z) {
        z += 1;
    }
    Some(ymd(z))
}

/// 「공포 후 N개월(일ㆍ년)이 경과한 날」의 실제 날짜. 공포일 `yyyyMMdd`가 날짜가 아니면 None.
/// 공포한 날은 첫날에 넣지 않고, 말일이 쉬는 날이어도 그날로 끝난다(「행정기본법」 제7조제2호ㆍ제3호).
/// 달ㆍ해는 달력으로 세어 마지막 달의 기산일에 해당한 날의 전날에 끝나고, 그날이 없으면 그 달 말일에 끝난다(「민법」 제160조).
pub fn effective_after(prom: &str, n: u32, unit: crate::addenda::Unit) -> Option<String> {
    use crate::addenda::Unit;
    let start = parse(prom)? + 1;
    let months = match unit {
        Unit::Day => return Some(ymd(start + i64::from(n))),
        Unit::Month => i64::from(n),
        Unit::Year => 12 * i64::from(n),
    };
    let (y, m, d) = civil(start);
    let k = (m - 1) + months;
    let (ty, tm) = (y + k.div_euclid(12), k.rem_euclid(12) + 1);
    let next_month = days(ty + tm / 12, tm % 12 + 1, 1);
    let same_day = days(ty, tm, d);
    let end = if same_day < next_month {
        same_day - 1
    } else {
        next_month - 1
    };
    Some(ymd(end + 1))
}

#[cfg(test)]
mod tests {
    #[test]
    fn effective_after_counts_like_the_law() {
        use crate::addenda::Unit::*;
        let f = |p: &str, n, u| super::effective_after(p, n, u).unwrap();
        assert_eq!(f("20270302", 6, Month), "20270903");
        assert_eq!(
            f("20260101", 20, Day),
            "20260122",
            "공포일 다음 날부터 20일"
        );
        assert_eq!(
            f("20260830", 6, Month),
            "20270301",
            "2월 31일이 없으면 2월 말일에 끝난다"
        );
        assert_eq!(f("20270828", 6, Month), "20280229", "윤년");
        assert_eq!(f("20261231", 1, Month), "20270201");
        assert_eq!(f("20240229", 1, Year), "20250301");
        assert!(super::effective_after("2027032", 6, Month).is_none());
    }
}
