//! Exact loot distribution using integer kopecks to avoid floating-point rounding drift.

/// Split a total number of kopecks between participants.
pub fn split_cents(total_cents: i64, members: u32) -> Result<Vec<i64>, String> {
    if total_cents < 0 {
        return Err("Сумма не может быть отрицательной.".into());
    }
    if members == 0 || members > 1000 {
        return Err("Количество участников должно быть от 1 до 1000.".into());
    }
    let count = members as i64;
    let base = total_cents / count;
    let remainder = total_cents % count;
    Ok((0..members)
        .map(|index| base + i64::from((index as i64) < remainder))
        .collect())
}

/// Parse a ruble amount and split it without losing kopecks.
pub fn split_rubles(input: &str, members: u32) -> Result<Vec<i64>, String> {
    let normalized = input.trim().replace(' ', "").replace('\u{00a0}', "").replace(',', ".");
    let amount = normalized
        .parse::<f64>()
        .map_err(|_| "Введи корректную сумму, например 125000 или 1250,50.".to_string())?;
    if !amount.is_finite() || amount < 0.0 || amount > 9_000_000_000_000.0 {
        return Err("Сумма должна быть положительной и не слишком большой.".into());
    }
    let cents = (amount * 100.0).round() as i64;
    split_cents(cents, members)
}

pub fn format_cents(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents.abs() % 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_evenly() {
        assert_eq!(split_rubles("1200", 3).unwrap(), vec![40000, 40000, 40000]);
    }

    #[test]
    fn distributes_remainder_without_losing_kopecks() {
        let shares = split_rubles("100", 3).unwrap();
        assert_eq!(shares, vec![3334, 3333, 3333]);
        assert_eq!(shares.iter().sum::<i64>(), 10000);
    }

    #[test]
    fn accepts_decimal_comma_and_spaces() {
        assert_eq!(split_rubles("1 000,50", 2).unwrap(), vec![50025, 50025]);
    }

    #[test]
    fn rejects_invalid_member_counts() {
        assert!(split_rubles("100", 0).is_err());
        assert!(split_rubles("100", 1001).is_err());
    }

    #[test]
    fn rejects_invalid_amounts() {
        assert!(split_rubles("abc", 2).is_err());
        assert!(split_rubles("-10", 2).is_err());
    }
}
