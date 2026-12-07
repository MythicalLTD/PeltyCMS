//! Support department weekday open/close windows (UTC).
//! Empty hours mean 24/7. Non-empty windows drive open/closed display and
//! SLA clocks that only count minutes while the department is open.
use crate::db_err;
use crate::live_chat::OpeningHours;
use pelty_core::{AppError, AppResult};
use sqlx::PgPool;
use std::collections::HashMap;
use time::{Duration, OffsetDateTime, PrimitiveDateTime, Time};
use uuid::Uuid;

pub fn validate(hours: &[OpeningHours]) -> AppResult<()> {
    if hours.len() > 28
        || hours.iter().any(|h| {
            !(1..=7).contains(&h.day) || h.start_minute >= h.end_minute || h.end_minute > 1440
        })
    {
        return Err(AppError::Validation("error.validation"));
    }
    Ok(())
}

pub fn is_open(hours: &[OpeningHours], now: OffsetDateTime) -> bool {
    if hours.is_empty() {
        return true;
    }
    let minute = u16::from(now.hour()) * 60 + u16::from(now.minute());
    hours.iter().any(|h| {
        h.day == now.weekday().number_from_monday()
            && h.start_minute <= minute
            && minute < h.end_minute
    })
}

fn day_windows(hours: &[OpeningHours], day: u8) -> Vec<(u16, u16)> {
    let mut w: Vec<_> = hours
        .iter()
        .filter(|h| h.day == day)
        .map(|h| (h.start_minute, h.end_minute))
        .collect();
    w.sort_unstable();
    w
}

fn at_minute(date: time::Date, minute: u16) -> OffsetDateTime {
    let (h, m) = (minute / 60, minute % 60);
    PrimitiveDateTime::new(date, Time::from_hms(h as u8, m as u8, 0).unwrap()).assume_utc()
}

fn midnight(date: time::Date) -> OffsetDateTime {
    PrimitiveDateTime::new(date, Time::MIDNIGHT).assume_utc()
}

/// Advance `start` by `minutes` of open time. Empty hours use wall-clock minutes.
pub fn add_business_minutes(
    start: OffsetDateTime,
    minutes: i32,
    hours: &[OpeningHours],
) -> OffsetDateTime {
    if minutes <= 0 {
        return start;
    }
    if hours.is_empty() {
        return start + Duration::minutes(i64::from(minutes));
    }
    let mut t = start;
    let mut left = i64::from(minutes);
    // Worst case: one open minute per week → walk enough days.
    for _ in 0..(i64::from(minutes).saturating_mul(8).max(14) as usize) {
        if left <= 0 {
            break;
        }
        let day = t.weekday().number_from_monday();
        let cur = u16::from(t.hour()) * 60 + u16::from(t.minute());
        let mut advanced = false;
        for &(ws, we) in &day_windows(hours, day) {
            if cur >= we {
                continue;
            }
            let open_from = cur.max(ws);
            if open_from >= we {
                continue;
            }
            if cur < ws {
                t = at_minute(t.date(), ws);
            }
            let avail = i64::from(we.saturating_sub(open_from));
            let take = left.min(avail);
            t += Duration::minutes(take);
            left -= take;
            advanced = true;
            break;
        }
        if !advanced {
            t = midnight(t.date() + Duration::days(1));
        }
    }
    t
}

pub async fn get(pool: &PgPool, id: Uuid) -> AppResult<Vec<OpeningHours>> {
    let v: serde_json::Value =
        sqlx::query_scalar("SELECT business_hours FROM ticket_departments WHERE id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(db_err)?
            .ok_or(AppError::NotFound)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

pub async fn set(pool: &PgPool, id: Uuid, hours: &[OpeningHours]) -> AppResult<Vec<OpeningHours>> {
    validate(hours)?;
    let v = serde_json::to_value(hours).map_err(|e| AppError::Internal(e.to_string()))?;
    let n = sqlx::query("UPDATE ticket_departments SET business_hours = $2 WHERE id = $1")
        .bind(id)
        .bind(v)
        .execute(pool)
        .await
        .map_err(db_err)?
        .rows_affected();
    if n == 0 {
        return Err(AppError::NotFound);
    }
    Ok(hours.to_vec())
}

pub async fn map_all(pool: &PgPool) -> AppResult<HashMap<Uuid, Vec<OpeningHours>>> {
    let rows: Vec<(Uuid, serde_json::Value)> =
        sqlx::query_as("SELECT id, business_hours FROM ticket_departments")
            .fetch_all(pool)
            .await
            .map_err(db_err)?;
    Ok(rows
        .into_iter()
        .map(|(id, v)| (id, serde_json::from_value(v).unwrap_or_default()))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    fn hours(day: u8, start: u16, end: u16) -> OpeningHours {
        OpeningHours {
            day,
            start_minute: start,
            end_minute: end,
        }
    }

    fn utc(y: i32, m: u8, d: u8, hour: u8, min: u8) -> OffsetDateTime {
        PrimitiveDateTime::new(
            time::Date::from_calendar_date(y, Month::try_from(m).unwrap(), d).unwrap(),
            Time::from_hms(hour, min, 0).unwrap(),
        )
        .assume_utc()
    }

    #[test]
    fn empty_is_always_open_wall_clock() {
        let t0 = utc(2026, 1, 5, 10, 0); // Monday
        assert!(is_open(&[], t0));
        assert_eq!(
            add_business_minutes(t0, 60, &[]),
            t0 + Duration::minutes(60)
        );
    }

    #[test]
    fn open_closed_and_sla_skip_nights() {
        // Mon–Fri 09:00–17:00 UTC
        let h = vec![
            hours(1, 540, 1020),
            hours(2, 540, 1020),
            hours(3, 540, 1020),
            hours(4, 540, 1020),
            hours(5, 540, 1020),
        ];
        let mon9 = utc(2026, 1, 5, 9, 0);
        let mon18 = utc(2026, 1, 5, 18, 0);
        assert!(is_open(&h, mon9));
        assert!(!is_open(&h, mon18));
        // 60 business minutes from Monday 16:30 → Tuesday 09:30
        let mon1630 = utc(2026, 1, 5, 16, 30);
        assert_eq!(
            add_business_minutes(mon1630, 60, &h),
            utc(2026, 1, 6, 9, 30)
        );
        // Weekend start jumps to Monday open
        let sat = utc(2026, 1, 3, 12, 0);
        assert_eq!(add_business_minutes(sat, 30, &h), utc(2026, 1, 5, 9, 30));
    }

    #[test]
    fn validate_bounds() {
        assert!(validate(&[hours(1, 0, 1440)]).is_ok());
        assert!(validate(&[hours(8, 0, 60)]).is_err());
        assert!(validate(&[hours(1, 60, 60)]).is_err());
        assert!(validate(&[hours(1, 0, 1441)]).is_err());
    }
}
