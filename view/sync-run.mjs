// Copy a theword run into view/assets/run so the Bones viewer can read it.
// Usage: node view/sync-run.mjs <run_dir>
// The folder is emptied first, so nothing from an earlier run stays behind.
import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync } from "node:fs";
import { join } from "node:path";

const run = process.argv[2];
if (!run) {
  console.error("usage: node view/sync-run.mjs <run_dir>");
  process.exit(2);
}
if (!existsSync(run)) {
  console.error(`no such run directory: ${run}`);
  process.exit(2);
}
const dest = join(import.meta.dirname, "assets", "run");
mkdirSync(dest, { recursive: true });
for (const name of readdirSync(dest)) rmSync(join(dest, name), { recursive: true, force: true });
let copied = 0;
let readable = false;
for (const name of [
  "material_pack.json",
  "events.jsonl",
  "state.json",
  "opening.json",
  "view_pack.json",
  "places.yaml",
  "roads.yaml",
  "af_world.yaml",
  "cards.yaml",
]) {
  const from = join(run, name);
  if (!existsSync(from)) continue;
  copyFileSync(from, join(dest, name));
  copied += 1;
  if (name === "material_pack.json" || name === "events.jsonl" || name === "state.json") readable = true;
  console.log(`copied ${name}`);
}
if (!readable) {
  console.error(`no material_pack.json, events.jsonl or state.json in ${run} (${copied} other files copied)`);
  process.exit(1);
}
