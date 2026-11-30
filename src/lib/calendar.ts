// Date maths of the calendar panel. Dates are plain `YYYY-MM-DD` strings in local time, so no time zone can move a day.

export type WeekStart = 'monday' | 'sunday';

export interface CalDay {
  /** `YYYY-MM-DD`. */
  date: string;
  day: number;
  inMonth: boolean;
}

export interface CalWeek {
  /** ISO week number (weeks start on Monday and week 1 holds the first Thursday of the year). */
  week: number;
  /** The year the ISO week belongs to (December can belong to week 1 of the next year). */
  weekYear: number;
  /** A date in that week for naming the weekly note: its Monday. */
  monday: string;
  days: CalDay[];
}

const pad = (n: number) => String(n).padStart(2, '0');

export const toIso = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;

/** A local date from `YYYY-MM-DD`, at noon so that daylight saving cannot change the day. */
export function fromIso(s: string): Date {
  const [y, m, d] = s.split('-').map(Number);
  return new Date(y, m - 1, d, 12);
}

export function addDays(d: Date, n: number): Date {
  const r = new Date(d.getFullYear(), d.getMonth(), d.getDate() + n, 12);
  return r;
}

/** ISO 8601 week of a date. */
export function isoWeek(d: Date): { week: number; year: number } {
  // The Thursday of the week decides the year and the number.
  const day = (d.getDay() + 6) % 7; // Monday = 0
  const thursday = addDays(d, 3 - day);
  const year = thursday.getFullYear();
  const jan1 = new Date(year, 0, 1, 12);
  const week = 1 + Math.floor((Math.round((thursday.getTime() - jan1.getTime()) / 86_400_000) + ((jan1.getDay() + 6) % 7)) / 7);
  return { week, year };
}

/** The weeks that cover a month, six rows at most. Days of the neighbouring months fill the first and last row. */
export function monthGrid(year: number, month0: number, weekStart: WeekStart = 'monday'): CalWeek[] {
  const first = new Date(year, month0, 1, 12);
  const lead = weekStart === 'monday' ? (first.getDay() + 6) % 7 : first.getDay();
  let cur = addDays(first, -lead);
  const weeks: CalWeek[] = [];
  for (let w = 0; w < 6; w++) {
    const days: CalDay[] = [];
    for (let i = 0; i < 7; i++) {
      days.push({ date: toIso(cur), day: cur.getDate(), inMonth: cur.getMonth() === month0 });
      cur = addDays(cur, 1);
    }
    if (w >= 4 && !days.some((d) => d.inMonth)) break;
    // The number of a Sunday-first row is the ISO week of the Monday after its first day.
    const mondayOfRow = weekStart === 'monday' ? fromIso(days[0].date) : addDays(fromIso(days[0].date), 1);
    const iso = isoWeek(mondayOfRow);
    weeks.push({ week: iso.week, weekYear: iso.year, monday: toIso(mondayOfRow), days });
  }
  return weeks;
}

/** Weekday letters of a row, in the language of the UI, starting with the first day of the week. */
export function weekdayNames(lang: string, weekStart: WeekStart, style: 'short' | 'narrow' = 'short'): string[] {
  const fmt = new Intl.DateTimeFormat(lang, { weekday: style });
  // 2026-11-30 is a Monday.
  const monday = new Date(2026, 10, 30, 12);
  const start = weekStart === 'monday' ? 0 : -1;
  return Array.from({ length: 7 }, (_, i) => fmt.format(addDays(monday, start + i)));
}

/** The month on its own ("ноябрь"): the nominative, which is what `Intl` gives for a month alone. */
export function monthName(lang: string, month0: number): string {
  return new Intl.DateTimeFormat(lang, { month: 'long' }).format(new Date(2026, month0, 15, 12));
}

/** A day as it is written in a sentence ("30 ноября"): the genitive that Russian and Ukrainian need after a number. */
export function dayAndMonth(lang: string, d: Date): string {
  return new Intl.DateTimeFormat(lang, { day: 'numeric', month: 'long' }).format(d);
}

export function shiftMonth(year: number, month0: number, delta: number): { year: number; month0: number } {
  const t = year * 12 + month0 + delta;
  return { year: Math.floor(t / 12), month0: ((t % 12) + 12) % 12 };
}
