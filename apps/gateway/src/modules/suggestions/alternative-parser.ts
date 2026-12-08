import type { SuggestionAlternative } from "@copilot/contracts";

const ALT_MARKER = /\[ALT\s*([1-3])\]/gi;

/**
 * Extracts up to 3 ranked alternatives from `[ALT 1] ... [ALT 2] ... [ALT 3] ...`
 * text as it streams in. Falls back gracefully to a single alternative if markers
 * have not appeared yet.
 */
export function parseAlternatives(rawText: string): SuggestionAlternative[] {
  const trimmed = rawText.trim();
  if (trimmed.length === 0) return [];

  const matches = [...trimmed.matchAll(ALT_MARKER)];
  if (matches.length === 0) {
    return [{ rank: 1, label: "Opción 1", text: trimmed }];
  }

  const out: SuggestionAlternative[] = [];
  for (let i = 0; i < matches.length && out.length < 3; i++) {
    const m = matches[i]!;
    const rank = Number(m[1]) || i + 1;
    const start = (m.index ?? 0) + m[0].length;
    const end = i + 1 < matches.length ? (matches[i + 1]!.index ?? trimmed.length) : trimmed.length;
    const text = trimmed.slice(start, end).trim();
    out.push({
      rank,
      label: `Opción ${rank}`,
      text,
    });
  }
  return out;
}
