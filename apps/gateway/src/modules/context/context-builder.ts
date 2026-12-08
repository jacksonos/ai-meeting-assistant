import type {
  SuggestionDepth,
  SuggestionStyle,
  TranscriptSegment,
  TranscriptionLanguageMode,
} from "@copilot/contracts";
import type { UserKnowledgeItem } from "./knowledge-store.ts";

export interface ContextBuildInput {
  segments: TranscriptSegment[];
  knowledge: UserKnowledgeItem[];
  questionText: string;
  style: SuggestionStyle;
  depth: SuggestionDepth;
  language: TranscriptionLanguageMode;
}

export interface BuiltPrompt {
  systemPrompt: string;
  userPrompt: string;
}

const STYLE_INSTRUCTIONS: Record<SuggestionStyle, string> = {
  technical: "Prioritize concrete architecture, trade-offs, and technical precision.",
  executive: "Prioritize business impact, risk, timeline, and clear decisions.",
  brief: "Be concise, natural, and conversational so it can be spoken verbatim.",
  explanatory: "Explain clearly step by step with concrete rationale.",
};

const DEPTH_INSTRUCTIONS: Record<SuggestionDepth, string> = {
  short: "Keep each alternative to 1-2 short sentences.",
  medium: "Keep each alternative to 2-3 sentences.",
  deep: "Provide 3-5 sentences per alternative with supporting detail.",
};

const LANGUAGE_INSTRUCTIONS: Record<TranscriptionLanguageMode, string> = {
  auto: "Reply in the same language as the question (Spanish or English).",
  es: "Reply in Spanish.",
  en: "Reply in English.",
};

/**
 * Builds the 3-level context prompt (Working Memory + Session Memory + User Knowledge)
 * requesting 3 structured alternatives (`[ALT 1]`, `[ALT 2]`, `[ALT 3]`).
 */
export function buildSuggestionPrompt(input: ContextBuildInput): BuiltPrompt {
  const recentSegments = input.segments.slice(-20);
  const workingLines = recentSegments.map(
    (s) => `[${s.source === "system" ? "Interlocutor" : "Usuario"}] ${s.text}`,
  );

  const knowledgeLines = input.knowledge.map((k) => `- (${k.category}) ${k.content}`);

  const systemPrompt = [
    "You are an AI Meeting Copilot assisting the user live during a meeting.",
    STYLE_INSTRUCTIONS[input.style],
    DEPTH_INSTRUCTIONS[input.depth],
    LANGUAGE_INSTRUCTIONS[input.language],
    "Provide exactly 3 distinct, ready-to-say response alternatives formatted strictly as:",
    "[ALT 1] <first alternative>",
    "[ALT 2] <second alternative>",
    "[ALT 3] <third alternative>",
  ].join("\n");

  const sections: string[] = [];
  if (knowledgeLines.length > 0) {
    sections.push(`User Knowledge:\n${knowledgeLines.join("\n")}`);
  }
  if (workingLines.length > 0) {
    sections.push(`Recent Transcript (Working Memory):\n${workingLines.join("\n")}`);
  }
  sections.push(`Current Question / Request:\n${input.questionText}`);

  return {
    systemPrompt,
    userPrompt: sections.join("\n\n"),
  };
}
