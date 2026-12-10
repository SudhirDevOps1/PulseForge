import { describe, it, expect } from "vitest";
import { toLocalDateKey, fromLocalDateKey, localHourMinute } from "../localDate";

describe("localDate Single Source of Truth (Part E / F3)", () => {
  it("formats local calendar date consistently", () => {
    // Explicit local date constructed with year, month, date
    const d = new Date(2026, 9, 30, 0, 15, 0); // October 30, 2026 at 00:15 local
    expect(toLocalDateKey(d)).toBe("2026-10-30");

    const hm = localHourMinute(d);
    expect(hm.hour).toBe(0);
    expect(hm.minute).toBe(15);
  });

  it("fromLocalDateKey parses YYYY-MM-DD into 00:00:00 local Date object", () => {
    const parsed = fromLocalDateKey("2026-10-30");
    expect(parsed.getFullYear()).toBe(2026);
    expect(parsed.getMonth()).toBe(9); // 0-indexed October
    expect(parsed.getDate()).toBe(30);
    expect(parsed.getHours()).toBe(0);
    expect(parsed.getMinutes()).toBe(0);
    expect(parsed.getSeconds()).toBe(0);
  });

  it("handles boundary rollover at midnight (00:30 local) without yesterday-leak", () => {
    const midnightAfter = new Date(2026, 9, 31, 0, 30, 0);
    expect(toLocalDateKey(midnightAfter)).toBe("2026-10-31");
  });

  it("roundtrips date keys without UTC drift", () => {
    const lateEvening = new Date(2026, 9, 30, 23, 59, 59);
    const key = toLocalDateKey(lateEvening);
    expect(key).toBe("2026-10-30");
    expect(toLocalDateKey(fromLocalDateKey(key))).toBe(key);
  });

  it("falls back to today for invalid input instead of throwing", () => {
    expect(toLocalDateKey("not-a-date")).toBe(toLocalDateKey(new Date()));
    expect(fromLocalDateKey("garbage").getHours()).toBe(0);
  });
});
