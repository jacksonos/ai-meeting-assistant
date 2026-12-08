import { randomUUID } from "node:crypto";
import type { SessionInfo, TranscriptSegment } from "@copilot/contracts";

const MAX_SEGMENTS_PER_SESSION = 500;

interface StoredSession {
  id: string;
  subject: string;
  status: "active" | "finished";
  startedAt: number;
  endedAt?: number | undefined;
  segments: TranscriptSegment[];
}

function toSessionInfo(s: StoredSession): SessionInfo {
  return {
    id: s.id,
    status: s.status,
    startedAt: s.startedAt,
    ...(s.endedAt !== undefined ? { endedAt: s.endedAt } : {}),
    segmentCount: s.segments.length,
  };
}

/**
 * In-memory active session and working-memory transcript store.
 * Clears transcript segments from RAM when a session finishes (security-privacy.md).
 */
export class SessionStore {
  private readonly sessions = new Map<string, StoredSession>();
  private readonly now: () => number;

  constructor(now: () => number = () => Date.now()) {
    this.now = now;
  }

  create(subject: string, requestedId?: string): SessionInfo {
    const id = requestedId && requestedId.trim().length > 0 ? requestedId.trim() : randomUUID();
    const existing = this.sessions.get(id);
    if (existing && existing.subject === subject) {
      return toSessionInfo(existing);
    }
    const created: StoredSession = {
      id,
      subject,
      status: "active",
      startedAt: this.now(),
      segments: [],
    };
    this.sessions.set(id, created);
    return toSessionInfo(created);
  }

  get(subject: string, id: string): SessionInfo | undefined {
    const found = this.sessions.get(id);
    if (!found || found.subject !== subject) return undefined;
    return toSessionInfo(found);
  }

  finish(subject: string, id: string): SessionInfo | undefined {
    const found = this.sessions.get(id);
    if (!found || found.subject !== subject) return undefined;
    if (found.status !== "finished") {
      found.status = "finished";
      found.endedAt = this.now();
      found.segments = [];
    }
    return toSessionInfo(found);
  }

  upsertTranscript(subject: string, segment: TranscriptSegment): void {
    let session = this.sessions.get(segment.sessionId);
    if (!session) {
      session = {
        id: segment.sessionId,
        subject,
        status: "active",
        startedAt: this.now(),
        segments: [],
      };
      this.sessions.set(segment.sessionId, session);
    } else if (session.subject !== subject || session.status === "finished") {
      return;
    }

    const idx = session.segments.findIndex((s) => s.id === segment.id);
    if (idx >= 0) {
      session.segments[idx] = segment;
    } else {
      session.segments.push(segment);
      if (session.segments.length > MAX_SEGMENTS_PER_SESSION) {
        session.segments.shift();
      }
    }
  }

  getTranscript(sessionId: string): TranscriptSegment[] {
    return [...(this.sessions.get(sessionId)?.segments ?? [])];
  }
}
