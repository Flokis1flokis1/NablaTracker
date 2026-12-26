//! Time ranges of the progress screen.

use crate::charts::Bar;
use crate::i18n::{date_pattern, day_month_pattern, t};
use crate::store::{day_start, local};
use crate::tf;
use chrono::{Datelike, Days, Months, NaiveDate, Timelike};

fn month(d: NaiveDate) -> &'static str {
    const PT: [&str; 12] = [
        "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro",
        "novembro", "dezembro",
    ];
    const EN: [&str; 12] = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
        "December",
    ];
    const JA: [&str; 12] = ["1月", "2月", "3月", "4月", "5月", "6月", "7月", "8月", "9月", "10月", "11月", "12月"];
    let i = d.month0() as usize;
    t(PT[i], EN[i], JA[i])
}

fn month_year(d: NaiveDate) -> String {
    tf!("{} de {}", "{} {}", "{1}年{0}", month(d), d.year())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Span {
    Day,
    Week,
    Month,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Period {
    pub span: Span,
    /// First day of the period and first day after it.
    pub first: NaiveDate,
    pub next: NaiveDate,
}

fn weekday(d: NaiveDate) -> &'static str {
    const PT: [&str; 7] = ["seg", "ter", "qua", "qui", "sex", "sáb", "dom"];
    const EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    const JA: [&str; 7] = ["月", "火", "水", "木", "金", "土", "日"];
    let i = d.weekday().num_days_from_monday() as usize;
    t(PT[i], EN[i], JA[i])
}

impl Period {
    /// Period that contains `day`. `since` is only used in `All`.
    pub fn new(span: Span, day: NaiveDate, since: NaiveDate) -> Self {
        let (first, next) = match span {
            Span::Day => (day, day + Days::new(1)),
            Span::Week => {
                let m = day - Days::new(day.weekday().num_days_from_monday() as u64);
                (m, m + Days::new(7))
            }
            Span::Month => {
                let m = day.with_day(1).unwrap_or(day);
                (m, m + Months::new(1))
            }
            Span::All => (since.with_day(1).unwrap_or(since), day.with_day(1).unwrap_or(day) + Months::new(1)),
        };
        Self { span, first, next }
    }

    pub fn range(&self) -> (i64, i64) {
        (day_start(self.first), day_start(self.next))
    }

    /// A day belonging to the neighboring period.
    pub fn step(&self, back: bool) -> NaiveDate {
        if back { self.first - Days::new(1) } else { self.next }
    }

    pub fn previous(&self) -> Option<Period> {
        (self.span != Span::All).then(|| Period::new(self.span, self.step(true), self.first))
    }

    pub fn title(&self) -> String {
        let f = self.first;
        match self.span {
            Span::Day => tf!("{}, {} de {} de {}", "{}, {} {} {}", "{3}年{2}{1}日({0})", weekday(f), f.day(), month(f), f.year()),
            Span::Week => {
                tf!("{} a {}", "{} to {}", "{}～{}", f.format(day_month_pattern()), (self.next - Days::new(1)).format(date_pattern()))
            }
            Span::Month => month_year(f),
            Span::All => t("todo o histórico", "all time", "全期間").into(),
        }
    }

    pub fn versus(&self) -> &'static str {
        match self.span {
            Span::Day => t("vs. dia anterior", "vs. previous day", "前日比"),
            Span::Week => t("vs. semana anterior", "vs. previous week", "前週比"),
            Span::Month => t("vs. mês anterior", "vs. previous month", "前月比"),
            Span::All => "",
        }
    }

    /// Marks of the time axis, placed at the range boundaries.
    pub fn ticks(&self) -> Vec<(i64, String)> {
        let days = (self.next - self.first).num_days() as u64;
        match self.span {
            Span::Day => {
                (0..=6).map(|i| (day_start(self.first) + i * 4 * 3_600_000, tf!("{:02}h", "{:02}:00", "{}時", i * 4))).collect()
            }
            Span::Week => (0..days)
                .map(|i| self.first + Days::new(i))
                .map(|d| (day_start(d), format!("{} {}", weekday(d), d.format(day_month_pattern()))))
                .collect(),
            Span::Month => (0..days)
                .step_by(5)
                .map(|i| self.first + Days::new(i))
                .map(|d| (day_start(d), d.format(day_month_pattern()).to_string()))
                .collect(),
            Span::All => {
                let m = self.months();
                let every = m.len().div_ceil(10);
                m.into_iter().step_by(every).map(|d| (day_start(d), short_month(d))).collect()
            }
        }
    }

    fn months(&self) -> Vec<NaiveDate> {
        std::iter::successors(Some(self.first), |d| Some(*d + Months::new(1))).take_while(|d| *d < self.next).collect()
    }

    /// Groups times (in ms) into bars: hours, days or months.
    pub fn bars(&self, times: &[i64]) -> Vec<Bar> {
        let days = (self.next - self.first).num_days().max(0) as u64;
        let mut out: Vec<Bar> = match self.span {
            Span::Day => (0..24)
                .map(|h| Bar { label: format!("{h:02}"), title: tf!("{h:02}h às {:02}h", "{h:02}:00 to {:02}:00", "{h:02}時～{:02}時", h + 1), value: 0 })
                .collect(),
            Span::Week | Span::Month => (0..days)
                .map(|i| self.first + Days::new(i))
                .map(|d| Bar {
                    label: if self.span == Span::Week {
                        format!("{} {}", weekday(d), d.format(day_month_pattern()))
                    } else {
                        d.day().to_string()
                    },
                    title: format!("{}, {}", weekday(d), d.format(date_pattern())),
                    value: 0,
                })
                .collect(),
            Span::All => self
                .months()
                .into_iter()
                .map(|d| Bar {
                    label: short_month(d),
                    title: month_year(d),
                    value: 0,
                })
                .collect(),
        };
        for t in times {
            let l = local(*t);
            let d = l.date_naive();
            let i = match self.span {
                Span::Day => l.hour() as i64,
                Span::Week | Span::Month => (d - self.first).num_days(),
                Span::All => {
                    (d.year() - self.first.year()) as i64 * 12 + d.month0() as i64 - self.first.month0() as i64
                }
            };
            if let Some(b) = usize::try_from(i).ok().and_then(|i| out.get_mut(i)) {
                b.value += 1;
            }
        }
        out
    }
}

fn short_month(d: NaiveDate) -> String {
    let m: String = month(d).chars().take(3).collect();
    tf!("{}/{:02}", "{} {:02}", "{1:02}年{0}", m, d.year() % 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn periods_cover_the_right_days() {
        let w = Period::new(Span::Week, d(2026, 12, 25), d(2026, 5, 4));
        assert_eq!((w.first, w.next), (d(2026, 12, 21), d(2026, 12, 28)));
        assert_eq!(w.previous().unwrap().first, d(2026, 12, 14));
        let m = Period::new(Span::Month, d(2026, 12, 25), d(2026, 5, 4));
        assert_eq!((m.first, m.next), (d(2026, 12, 1), d(2027, 1, 1)));
        assert_eq!(m.previous().unwrap().first, d(2026, 11, 1));
        let a = Period::new(Span::All, d(2026, 12, 25), d(2026, 5, 4));
        assert_eq!(a.bars(&[]).len(), 8);
        assert!(a.previous().is_none());
    }

    #[test]
    fn plays_fall_into_their_bucket() {
        let m = Period::new(Span::Month, d(2026, 12, 25), d(2026, 5, 4));
        let b = m.bars(&[day_start(d(2026, 12, 3)) + 1, day_start(d(2026, 12, 31)), day_start(d(2027, 1, 1))]);
        assert_eq!((b.len(), b[2].value, b[30].value), (31, 1, 1));
        assert_eq!(b.iter().map(|b| b.value).sum::<u32>(), 2);
        // Every month has a valid short label.
        assert_eq!(short_month(d(2026, 3, 1)), "Mar 26");
    }
}
