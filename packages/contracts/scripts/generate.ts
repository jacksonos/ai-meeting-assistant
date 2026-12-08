// Generates TypeScript types from schemas/contracts.schema.json (ADR-013).
// Rust types are generated at compile time by `typify` in ../rust.
// Usage: node scripts/generate.ts [--check]
import { readFile, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { compile, type JSONSchema } from "json-schema-to-typescript";
import { format, resolveConfig } from "prettier";

const root = fileURLToPath(new URL("..", import.meta.url));
const schemaPath = `${root}schemas/contracts.schema.json`;
const outPath = `${root}src/generated/contracts.ts`;
const check = process.argv.includes("--check");

const schema = JSON.parse(await readFile(schemaPath, "utf8")) as JSONSchema;

const raw = await compile(schema, "Contracts", {
  bannerComment:
    "/* eslint-disable */\n// GENERATED from schemas/contracts.schema.json. Do not edit: run `pnpm contracts:generate`.",
  unreachableDefinitions: true,
  additionalProperties: false,
  format: false,
});
// The root schema only holds definitions; drop its empty wrapper type.
const withoutRoot = raw.replace(
  /(\/\*\*(?:(?!\*\/)[\s\S])*\*\/\n)?export interface Contracts \{[^}]*\}\n?/,
  "",
);
const output = await format(withoutRoot, {
  ...(await resolveConfig(outPath)),
  parser: "typescript",
});

if (check) {
  const current = await readFile(outPath, "utf8").catch(() => "");
  if (current !== output) {
    console.error(`${outPath} is out of date. Run: pnpm contracts:generate`);
    process.exit(1);
  }
  console.log("contracts: generated types are up to date");
} else {
  await writeFile(outPath, output);
  console.log(`contracts: wrote ${outPath}`);
}
