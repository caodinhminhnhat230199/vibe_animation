/** The open project tabs, kept in the browser so a reload brings them back. */
export interface SessionProject {
  fileName: string;
  /** The document as `.vbie.json` source, with its editor block (selection, camera, locked). */
  json: string;
  /** Unsaved changes at the time of the snapshot: restored as unsaved. */
  dirty: boolean;
  /** Names the tab's AI chat in localStorage (see `chatStorageKey`). */
  chatKey?: string;
}
export interface Session { active: number; projects: SessionProject[] }

export interface SessionStore {
  load(): Promise<Session | null>;
  save(session: Session): Promise<void>;
}

/** A session over this many bytes of JSON is not stored (the previous snapshot stays). */
export const MAX_SESSION_BYTES = 64 * 1024 * 1024;

const DB = 'vbie-editor';
const STORE = 'session';
const KEY = 'tabs';

function request<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

function openDb(): Promise<IDBDatabase> {
  const req = indexedDB.open(DB, 1);
  req.onupgradeneeded = () => req.result.createObjectStore(STORE);
  return request(req);
}

const isProject = (p: unknown): p is SessionProject => {
  const v = p as Partial<SessionProject> | null;
  return typeof v === 'object' && v !== null && typeof v.fileName === 'string' && typeof v.json === 'string'
    && typeof v.dirty === 'boolean' && (v.chatKey === undefined || typeof v.chatKey === 'string');
};

/** Reads back only a well-formed session; anything else is treated as none. */
export function parseSession(value: unknown): Session | null {
  const v = value as Partial<Session> | null;
  if (typeof v !== 'object' || v === null || !Array.isArray(v.projects) || !Number.isInteger(v.active)) return null;
  const projects = v.projects.filter(isProject);
  if (projects.length === 0) return null;
  return { projects, active: Math.min(Math.max(0, v.active!), projects.length - 1) };
}

/** One value per key in IndexedDB of this browser profile; without it (private mode, tests) nothing is kept. */
export const browserValue = {
  async load(key: string): Promise<unknown> {
    try {
      const db = await openDb();
      const value = await request<unknown>(db.transaction(STORE).objectStore(STORE).get(key));
      db.close();
      return value;
    } catch {
      return null;
    }
  },
  async save(key: string, value: unknown): Promise<void> {
    try {
      const db = await openDb();
      const tx = db.transaction(STORE, 'readwrite');
      tx.objectStore(STORE).put(value, key);
      await new Promise<void>((resolve, reject) => {
        tx.oncomplete = () => resolve();
        tx.onerror = () => reject(tx.error);
      });
      db.close();
    } catch {
      // Quota or a blocked database: the last good value stays.
    }
  },
};

export const browserSession: SessionStore = {
  async load() {
    return parseSession(await browserValue.load(KEY));
  },
  async save(session) {
    const size = session.projects.reduce((sum, p) => sum + p.json.length + p.fileName.length, 0);
    if (size > MAX_SESSION_BYTES) return;
    await browserValue.save(KEY, session);
  },
};
