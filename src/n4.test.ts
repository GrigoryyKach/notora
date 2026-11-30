import { describe, expect, it } from 'vitest';
import { buildQuery } from './lib/searchQuery';
import { splitForPrint } from './lib/printRender';
import { addDays, dayAndMonth, fromIso, isoWeek, monthGrid, monthName, shiftMonth, toIso, weekdayNames } from './lib/calendar';

describe('calendar date maths', () => {
  it('ISO week numbers, including the turn of the year', () => {
    expect(isoWeek(fromIso('2026-11-30'))).toEqual({ week: 49, year: 2026 });
    expect(isoWeek(fromIso('2026-01-01'))).toEqual({ week: 1, year: 2026 });
    expect(isoWeek(fromIso('2027-01-01'))).toEqual({ week: 53, year: 2026 });
    expect(isoWeek(fromIso('2024-12-30'))).toEqual({ week: 1, year: 2025 });
    expect(isoWeek(fromIso('2021-01-03'))).toEqual({ week: 53, year: 2020 });
    expect(isoWeek(fromIso('2025-06-15'))).toEqual({ week: 24, year: 2025 });
  });

  it('a month grid starts on Monday by default and numbers its rows', () => {
    const g = monthGrid(2026, 10); // November 2026
    expect(g[0].days[0].date).toBe('2026-10-26');
    expect(g[0].days[6].date).toBe('2026-11-01');
    expect(g[0].week).toBe(44);
    expect(g[0].monday).toBe('2026-10-26');
    expect(g.at(-1)!.days.some((d) => d.date === '2026-11-30')).toBe(true);
    expect(g.length).toBeGreaterThanOrEqual(5);
    // Every day of the month appears exactly once as an in-month day.
    const inMonth = g.flatMap((w) => w.days).filter((d) => d.inMonth);
    expect(inMonth).toHaveLength(30);
    expect(new Set(inMonth.map((d) => d.date)).size).toBe(30);
  });

  it('the first day of the week is a setting', () => {
    const g = monthGrid(2026, 10, 'sunday');
    expect(g[0].days[0].date).toBe('2026-11-01');
    expect(g[0].days[0].inMonth).toBe(true);
    // The row of Sunday 1 Nov is numbered by the Monday that follows it: week 45.
    expect(g[0].week).toBe(45);
    expect(g[0].monday).toBe('2026-11-02');
  });

  it('month edges: February in a leap year, and a month that starts on the first column', () => {
    const feb = monthGrid(2028, 1);
    expect(feb.flatMap((w) => w.days).filter((d) => d.inMonth)).toHaveLength(29);
    const feb26 = monthGrid(2026, 1); // 1 Feb 2026 is a Sunday
    expect(feb26[0].days[6].date).toBe('2026-02-01');
    const jun = monthGrid(2025, 5); // 1 Jun 2025 is a Sunday: six rows
    expect(jun).toHaveLength(6);
    const feb2027 = monthGrid(2027, 1); // 1 Feb 2027 is a Monday, 28 days: four rows
    expect(feb2027).toHaveLength(4);
    expect(feb2027[0].days[0].date).toBe('2027-02-01');
  });

  it('dates survive the daylight saving change', () => {
    expect(toIso(addDays(fromIso('2026-03-28'), 1))).toBe('2026-03-29');
    expect(toIso(addDays(fromIso('2026-03-28'), 3))).toBe('2026-03-31');
    expect(toIso(addDays(fromIso('2026-10-24'), 2))).toBe('2026-10-26');
  });

  it('month navigation wraps over the year', () => {
    expect(shiftMonth(2026, 11, 1)).toEqual({ year: 2027, month0: 0 });
    expect(shiftMonth(2026, 0, -1)).toEqual({ year: 2025, month0: 11 });
    expect(shiftMonth(2026, 5, 14)).toEqual({ year: 2027, month0: 7 });
  });

  it('weekday and month names follow the language, with the right case', () => {
    expect(weekdayNames('en', 'monday')[0].toLowerCase()).toContain('mon');
    expect(weekdayNames('en', 'sunday')[0].toLowerCase()).toContain('sun');
    expect(weekdayNames('ru', 'monday')[0].toLowerCase()).toContain('пн');
    expect(monthName('ru', 10)).toBe('ноябрь');
    expect(monthName('uk', 10)).toBe('листопад');
    expect(monthName('en', 10)).toBe('November');
    // A date in a sentence takes the genitive.
    expect(dayAndMonth('ru', fromIso('2026-11-30'))).toBe('30 ноября');
    expect(dayAndMonth('uk', fromIso('2026-11-30'))).toBe('30 листопада');
    expect(dayAndMonth('en', fromIso('2026-11-30'))).toBe('November 30');
  });
});

describe('vault search toggles', () => {
  it('whole word and regex rewrite plain terms and leave operators alone', () => {
    expect(buildQuery('cat dog', { regex: false, word: false })).toBe('cat dog');
    expect(buildQuery('cat', { regex: false, word: true })).toBe('/\\b(?:cat)\\b/');
    expect(buildQuery('a.b', { regex: false, word: true })).toBe('/\\b(?:a\\.b)\\b/');
    expect(buildQuery('a.b', { regex: true, word: false })).toBe('/a.b/');
    expect(buildQuery('colou?r tag:food -path:Old', { regex: true, word: false })).toBe('/colou?r/ tag:food -path:Old');
    expect(buildQuery('-draft', { regex: false, word: true })).toBe('-/\\b(?:draft)\\b/');
    expect(buildQuery('"two words"', { regex: false, word: true })).toBe('/\\b(?:two\\swords)\\b/');
    expect(buildQuery('line:(a b) x', { regex: true, word: false })).toBe('line:(a b) /x/');
  });
});

describe('printing long notes in pieces', () => {
  it('cuts at blank lines, never inside code, math or the front matter, and loses nothing', () => {
    const body: string[] = ['---', 'a: 1', '', 'b: 2', '---', ''];
    for (let i = 0; i < 40; i++) body.push('para ' + i, '');
    body.push('```', 'code line', '', 'more code', '```', '', '$$', 'x', '', 'y', '$$', '');
    for (let i = 0; i < 40; i++) body.push('tail ' + i, '');
    const text = body.join(String.fromCharCode(10));
    const pieces = splitForPrint(text, 10);
    expect(pieces.length).toBeGreaterThan(3);
    expect(pieces.join(String.fromCharCode(10))).toBe(text);
    for (const p of pieces) {
      const fences = p.split(String.fromCharCode(10)).filter((l) => l.startsWith('```')).length;
      expect(fences % 2).toBe(0);
      expect(p.split(String.fromCharCode(10)).filter((l) => l.trim() === '$$').length % 2).toBe(0);
    }
    expect(pieces[0].startsWith('---')).toBe(true);
    expect(pieces[0].includes('b: 2')).toBe(true);
    expect(splitForPrint('short', 700)).toEqual(['short']);
    expect(splitForPrint('', 700)).toEqual(['']);
  });
});
