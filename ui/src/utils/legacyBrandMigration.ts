/**
 * One-time migrations from the legacy FlowTrack brand to PulseForge.
 *
 * The product rename changed two persisted browser identifiers:
 * - localStorage keys (`flowtrack_*` -> `pulseforge_*`)
 * - the IndexedDB/Dexie database (`FlowTrackDB` -> `PulseForgeDB`)
 *
 * (The SQLite file rename lives in `src-tauri/src/state.rs`.)
 *
 * Both migrations are idempotent, best-effort and never block startup:
 * failures are logged and the app continues with a fresh store.
 */
import Dexie from "dexie";
import { db } from "../lib/db";

const LEGACY_KEY_PREFIX = /^flowtrack_/i;
const KEY_PREFIX = "pulseforge_";
const LOCAL_STORAGE_FLAG = "pulseforge_legacy_storage_migrated_v1";
const INDEXED_DB_FLAG = "pulseforge_legacy_indexeddb_migrated_v1";
const LEGACY_DB_NAME = "FlowTrackDB";

/**
 * Copies legacy localStorage keys to their PulseForge equivalents without
 * deleting the originals (so a rollback to the old build keeps working).
 */
export function migrateLegacyLocalStorage(): void {
  if (typeof window === "undefined" || !window.localStorage) return;
  try {
    if (window.localStorage.getItem(LOCAL_STORAGE_FLAG) === "true") return;

    const keys: string[] = [];
    for (let i = 0; i < window.localStorage.length; i += 1) {
      const key = window.localStorage.key(i);
      if (key) keys.push(key);
    }

    for (const key of keys) {
      if (!LEGACY_KEY_PREFIX.test(key)) continue;
      const nextKey = key.replace(LEGACY_KEY_PREFIX, KEY_PREFIX);
      const value = window.localStorage.getItem(key);
      if (value !== null && window.localStorage.getItem(nextKey) === null) {
        window.localStorage.setItem(nextKey, value);
      }
    }

    window.localStorage.setItem(LOCAL_STORAGE_FLAG, "true");
  } catch (err) {
    console.warn("[BrandMigration] localStorage migration skipped:", err);
  }
}

/**
 * Copies every table from the legacy `FlowTrackDB` Dexie database into
 * `PulseForgeDB` once, then records a flag so it never runs again.
 */
export async function migrateLegacyIndexedDb(): Promise<void> {
  if (typeof window === "undefined" || !window.indexedDB) return;
  try {
    if (window.localStorage?.getItem(INDEXED_DB_FLAG) === "true") return;

    if (!(await Dexie.exists(LEGACY_DB_NAME))) {
      window.localStorage?.setItem(INDEXED_DB_FLAG, "true");
      return;
    }

    const legacy = new Dexie(LEGACY_DB_NAME);
    // Must mirror the historical schema versions exactly (see lib/db.ts).
    legacy.version(1).stores({
      subjects: "id, name, createdAt",
      sessions: "id, subjectId, startTime, endTime, status, updatedAt",
      settings: "key",
    });
    legacy.version(2).stores({
      subjects: "id, name, createdAt",
      sessions: "id, subjectId, startTime, endTime, status, updatedAt",
      settings: "key",
      tasks: "id, subjectId, status, dueDate, createdAt",
      timeboxes: "id, taskId, startTime, endTime, date",
      ocrEntries: "id, subjectId, timestamp",
      mindMaps: "id, title, updatedAt",
      boards: "id, title, updatedAt",
      notepadDocs: "id, category, updatedAt",
    });
    legacy.version(3).stores({
      subjects: "id, name, createdAt",
      sessions: "id, subjectId, startTime, endTime, status, updatedAt",
      settings: "key",
      tasks: "id, subjectId, status, dueDate, createdAt",
      timeboxes: "id, taskId, startTime, endTime, date",
      ocrEntries: "id, subjectId, timestamp",
      mindMaps: "id, title, updatedAt",
      boards: "id, title, updatedAt",
      notepadDocs: "id, category, updatedAt",
      tombstones: "id, tableName, deletedAt",
    });

    await legacy.open();
    try {
      for (const table of legacy.tables) {
        if (!db.tables.some((target) => target.name === table.name)) continue;
        const rows = await table.toArray();
        if (rows.length > 0) {
          await db.table(table.name).bulkPut(rows);
        }
      }
      window.localStorage?.setItem(INDEXED_DB_FLAG, "true");
    } finally {
      legacy.close();
    }
  } catch (err) {
    console.warn("[BrandMigration] IndexedDB migration skipped:", err);
  }
}
