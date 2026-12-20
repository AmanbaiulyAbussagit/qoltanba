import { randomBytes } from "node:crypto";
import { LoginError } from "./login.mjs";

// Single-process, loopback demo only. No IP or user-agent collection.
export const SESSION_SECONDS = 15 * 60;
const VISIT_MS = 60 * 60_000;
const MAX_RECORDS = 1_000;
// A person clicking through the demo makes a few requests a minute. The cap only stops a runaway local
// process from keeping the CPU busy with proof checks; it must stay out of reach of an honest visitor.
export const REQUESTS_PER_MINUTE = 120;

export function createState({ now = Date.now, limit = MAX_RECORDS, requestsPerMinute = REQUESTS_PER_MINUTE } = {}) {
  const sessions = new Map();
  const visits = new Map();
  const attempts = [];

  function prune(time) {
    for (const table of [sessions, visits]) {
      for (const [key, record] of table) if (time >= record.expires) table.delete(key);
    }
  }

  function account(id) {
    prune(now());
    const session = sessions.get(id);
    return session ? { address: session.address, visits: visits.get(session.address).count, expires: session.expires } : {};
  }

  return {
    account,
    cleanup: () => prune(now()),
    logout: (id) => sessions.delete(id),
    // One budget across the local demo, charged for new challenges and for sign-in texts that pass the
    // cheap checks. Always allow logout and read-only session checks.
    admit() {
      const time = now();
      while (attempts.length && attempts[0] <= time - 60_000) attempts.shift();
      if (attempts.length >= requestsPerMinute) throw new LoginError("busy", "Please try again in one minute.");
      attempts.push(time);
    },
    signIn(previous, verify) {
      const time = now();
      prune(time);
      if (sessions.size >= limit && !sessions.has(previous)) throw new LoginError("busy", "Session limit reached.");
      const { address } = verify();
      // Only evict inactive visit counters. Every live session must retain its counter.
      if (!visits.has(address) && visits.size >= limit) {
        const active = new Set([...sessions.values()].map((s) => s.address));
        const inactive = [...visits.keys()].find((key) => !active.has(key));
        if (inactive) visits.delete(inactive);
        else visits.delete(sessions.get(previous).address); // replacing the only session for this address
      }
      sessions.delete(previous);
      const id = randomBytes(32).toString("base64url");
      sessions.set(id, { address, expires: time + SESSION_SECONDS * 1000 });
      visits.set(address, { count: (visits.get(address)?.count ?? 0) + 1, expires: time + VISIT_MS });
      return { id, data: account(id) };
    },
  };
}
