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
    let normalized = input.trim()
        .replace(' ', "")
        .replace('\u{00a0}', "")
        .replace(',', ".");
    if normalized.is_empty() || normalized.starts_with('-') {
        return Err("Сумма должна быть неотрицательным числом.".into());
    }
    let mut parts = normalized.split('.');
    let whole_text = parts.next().unwrap_or_default();
    let fraction_text = parts.next();
    if parts.next().is_some()
        || whole_text.is_empty()
        || !whole_text.chars().all(|c| c.is_ascii_digit())
    {
        return Err("Введи сумму в формате 125000 или 1250,50.".into());
    }
    let whole = whole_text.parse::<i64>()
        .map_err(|_| "Сумма слишком большая.".to_string())?;
    let fraction = match fraction_text {
        None => 0,
        Some(s) if !s.is_empty() && s.len() <= 2 && s.chars().all(|c| c.is_ascii_digit()) => {
            let value = s.parse::<i64>().map_err(|_| "Некорректные копейки.".to_string())?;
            if s.len() == 1 { value * 10 } else { value }
        }
        _ => return Err("Укажи не более двух знаков после запятой.".into()),
    };
    let cents = whole.checked_mul(100)
        .and_then(|v| v.checked_add(fraction))
        .ok_or_else(|| "Сумма слишком большая.".to_string())?;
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
