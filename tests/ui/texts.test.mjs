/** Each literal text of the window has a Turkish translation. Run: node --test tests/ui/texts.test.mjs */
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

test("no translation is missing", () => {
  const dir = join(import.meta.dirname, "../../app/ui/src");
  const tr = JSON.parse(readFileSync(join(dir, "tr.json")));
  const texts = readdirSync(dir).filter((f) => /\.tsx?$/.test(f)).flatMap((f) => [...readFileSync(join(dir, f), "utf8").matchAll(/\bt\("((?:[^"\\]|\\.)+)"/g)].map((m) => m[1]));
  assert.ok(texts.length > 200);
  assert.deepEqual([...new Set(texts.filter((x) => !tr[x]))], []);
});
