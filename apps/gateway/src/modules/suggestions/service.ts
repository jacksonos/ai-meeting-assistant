import { randomUUID } from "node:crypto";
import type {
  CopilotEvent,
  ModelProfile,
  Question,
  Suggestion,
  SuggestionDepth,
  SuggestionStyle,
  TranscriptionLanguageMode,
} from "@copilot/contracts";
import type { RealtimeHub } from "../../infrastructure/websocket/realtime-gateway.ts";
import { buildSuggestionPrompt } from "../context/context-builder.ts";
import type { UserKnowledgeStore } from "../context/knowledge-store.ts";
import type { LlmRouter } from "../llm-router/router.ts";
import type { SessionStore } from "../sessions/store.ts";
import { parseAlternatives } from "./alternative-parser.ts";
import type { QuestionDetector } from "./question-detector.ts";

export interface SuggestionPreferences {
  style: SuggestionStyle;
  depth: SuggestionDepth;
  language: TranscriptionLanguageMode;
  modelProfile: ModelProfile;
}

export interface RequestSuggestionInput {
  sessionId: string;
  question?: string | undefined;
  style?: SuggestionStyle | undefined;
  depth?: SuggestionDepth | undefined;
  language?: TranscriptionLanguageMode | undefined;
  modelProfile?: ModelProfile | undefined;
}

interface ActiveGeneration {
  id: string;
  sessionId: string;
  questionId: string;
  requestId: string;
  abort: AbortController;
}

const DEFAULT_PREFS: SuggestionPreferences = {
  style: "technical",
  depth: "medium",
  language: "auto",
  modelProfile: "ultra_fast",
};

export class SuggestionService {
  private readonly sessions: SessionStore;
  private readonly knowledge: UserKnowledgeStore;
  private readonly router: LlmRouter;
  private readonly detector: QuestionDetector;
  private readonly hub: RealtimeHub;
  private readonly now: () => number;
  private readonly prefsBySubject = new Map<string, SuggestionPreferences>();
  private readonly activeBySession = new Map<string, ActiveGeneration>();

  constructor(options: {
    sessions: SessionStore;
    knowledge: UserKnowledgeStore;
    router: LlmRouter;
    detector: QuestionDetector;
    hub: RealtimeHub;
    now?: () => number;
  }) {
    this.sessions = options.sessions;
    this.knowledge = options.knowledge;
    this.router = options.router;
    this.detector = options.detector;
    this.hub = options.hub;
    this.now = options.now ?? (() => Date.now());
  }

  getPreferences(subject: string): SuggestionPreferences {
    return this.prefsBySubject.get(subject) ?? { ...DEFAULT_PREFS };
  }

  setPreferences(
    subject: string,
    patch: Partial<SuggestionPreferences>,
  ): SuggestionPreferences {
    const next: SuggestionPreferences = {
      ...this.getPreferences(subject),
      ...patch,
    };
    this.prefsBySubject.set(subject, next);
    return next;
  }

  handleTranscriptEvent(
    subject: string,
    event: Extract<CopilotEvent, { type: "transcript.delta" | "transcript.final" }>,
  ): void {
    if (event.type !== "transcript.final") return;
    const question = this.detector.detect(event.payload);
    if (!question) return;

    this.hub.broadcast(subject, { type: "question.detected", payload: question });
    void this.runGeneration(subject, question, this.getPreferences(subject));
  }

  async cancelActive(subject: string, sessionId: string): Promise<boolean> {
    const active = this.activeBySession.get(sessionId);
    if (!active) return false;
    this.activeBySession.delete(sessionId);
    active.abort.abort();
    await this.router.cancel(active.requestId);
    this.hub.broadcast(subject, {
      type: "suggestion.cancelled",
      payload: {
        id: active.id,
        sessionId,
        questionId: active.questionId,
      },
    });
    return true;
  }

  async requestSuggestion(
    subject: string,
    input: RequestSuggestionInput,
  ): Promise<Suggestion> {
    const prefs = this.getPreferences(subject);
    const resolvedPrefs: SuggestionPreferences = {
      style: input.style ?? prefs.style,
      depth: input.depth ?? prefs.depth,
      language: input.language ?? prefs.language,
      modelProfile: input.modelProfile ?? prefs.modelProfile,
    };

    const transcript = this.sessions.getTranscript(input.sessionId);
    const fallbackQuestion =
      transcript
        .slice()
        .reverse()
        .find((s) => s.source === "system")?.text ??
      transcript[transcript.length - 1]?.text ??
      "Resume el punto actual y sugiere la mejor respuesta.";

    const questionText =
      input.question && input.question.trim().length > 0
        ? input.question.trim()
        : fallbackQuestion;

    const question: Question = {
      id: `q-${randomUUID()}`,
      sessionId: input.sessionId,
      text: questionText,
      source: "system",
      timestamp: this.now(),
    };

    this.hub.broadcast(subject, { type: "question.detected", payload: question });
    return this.runGeneration(subject, question, resolvedPrefs);
  }

  private async runGeneration(
    subject: string,
    question: Question,
    prefs: SuggestionPreferences,
  ): Promise<Suggestion> {
    await this.cancelActive(subject, question.sessionId);

    const id = `sug-${randomUUID()}`;
    const requestId = `llm-${randomUUID()}`;
    const abort = new AbortController();
    const active: ActiveGeneration = {
      id,
      sessionId: question.sessionId,
      questionId: question.id,
      requestId,
      abort,
    };
    this.activeBySession.set(question.sessionId, active);

    const candidate = this.router.resolveCandidates(prefs.modelProfile)[0];
    const modelId = candidate ? `${candidate.provider}:${candidate.model}` : "unknown";

    const started: Suggestion = {
      id,
      sessionId: question.sessionId,
      questionId: question.id,
      style: prefs.style,
      depth: prefs.depth,
      modelId,
      status: "streaming",
      alternatives: [],
      timestamp: this.now(),
    };
    this.hub.broadcast(subject, { type: "suggestion.started", payload: started });

    const prompt = buildSuggestionPrompt({
      segments: this.sessions.getTranscript(question.sessionId),
      knowledge: this.knowledge.list(subject),
      questionText: question.text,
      style: prefs.style,
      depth: prefs.depth,
      language: prefs.language,
    });

    let accumulated = "";
    try {
      for await (const ev of this.router.generate({
        requestId,
        subject,
        profile: prefs.modelProfile,
        systemPrompt: prompt.systemPrompt,
        messages: [{ role: "user", content: prompt.userPrompt }],
        signal: abort.signal,
      })) {
        if (abort.signal.aborted) {
          return { ...started, status: "cancelled" };
        }
        if (ev.type === "delta") {
          accumulated += ev.text;
          this.hub.broadcast(subject, {
            type: "suggestion.delta",
            payload: {
              id,
              sessionId: question.sessionId,
              questionId: question.id,
              delta: ev.text,
              text: accumulated,
              alternatives: parseAlternatives(accumulated),
            },
          });
        } else if (ev.type === "completed") {
          const completed: Suggestion = {
            ...started,
            status: "completed",
            alternatives: parseAlternatives(ev.text || accumulated),
            timestamp: this.now(),
          };
          this.hub.broadcast(subject, { type: "suggestion.completed", payload: completed });
          return completed;
        } else if (ev.type === "error") {
          this.hub.broadcast(subject, {
            type: "error",
            payload: { code: ev.code, message: ev.message, retryable: ev.retryable },
          });
          return {
            ...started,
            status: "cancelled",
            alternatives: parseAlternatives(accumulated),
          };
        }
      }
    } finally {
      if (this.activeBySession.get(question.sessionId)?.id === id) {
        this.activeBySession.delete(question.sessionId);
      }
    }

    return {
      ...started,
      status: abort.signal.aborted ? "cancelled" : "completed",
      alternatives: parseAlternatives(accumulated),
    };
  }
}
