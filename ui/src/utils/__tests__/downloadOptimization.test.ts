import { describe, it, expect, beforeEach } from "vitest";
import { DownloadOptimizer, DownloadThrottler } from "../downloadOptimization";

describe("Download Optimization & Throttling", () => {
  it("processes large arrays in chunks preserving order", async () => {
    const items = Array.from({ length: 250 }, (_, i) => i);
    const result = await DownloadOptimizer.processInChunks(items, (n) => n * 2, 100);
    expect(result).toHaveLength(250);
    expect(result[0]).toBe(0);
    expect(result[249]).toBe(498);
  });

  it("estimates human-readable payload sizes", () => {
    expect(DownloadOptimizer.estimateSize("abc")).toMatch(/B$/);
    expect(DownloadOptimizer.estimateSize("a".repeat(2048))).toMatch(/KB$/);
    expect(DownloadOptimizer.estimateSize("a".repeat(2 * 1024 * 1024))).toMatch(/MB$/);
  });

  it("compresses and decompresses JSON payloads losslessly", () => {
    const payload = { startTime: "10:00", endTime: "11:00", subjectId: "s1", plannedMinutes: 60, actualSeconds: 3600, status: "completed" };
    const compressed = DownloadOptimizer.compressJSON(payload);
    expect(compressed).toContain('"t1"');
    expect(DownloadOptimizer.decompressJSON(compressed)).toEqual(payload);
  });

  it("streams CSV with headers and every generated row", () => {
    function* rows(): Generator<string[]> {
      yield ["alice", "90"];
      yield ["bob", "45"];
    }
    const csv = DownloadOptimizer.generateCSVStream(["name", "minutes"], rows);
    expect(csv.split("\n").filter(Boolean)).toEqual(["name,minutes", "alice,90", "bob,45"]);
  });

  describe("DownloadThrottler", () => {
    let throttler: DownloadThrottler;

    beforeEach(() => {
      throttler = new DownloadThrottler();
    });

    it("blocks duplicate downloads inside the throttle window", () => {
      expect(throttler.canDownload()).toBe(true);
      expect(throttler.canDownload()).toBe(false);
    });

    it("allows a download again after reset", () => {
      expect(throttler.canDownload()).toBe(true);
      throttler.reset();
      expect(throttler.canDownload()).toBe(true);
    });
  });
});
