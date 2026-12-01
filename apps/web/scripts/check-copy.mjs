// Fails when website source contains an em dash (U+2014). House style: use . , : or "and".
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

const EM_DASH = "—";
const hits = [];

function walk(dir) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path);
    else if (/\.(tsx?|css|mdx?|json|txt)$/.test(name)) {
      readFileSync(path, "utf8")
        .split("\n")
        .forEach((line, i) => line.includes(EM_DASH) && hits.push(`${path}:${i + 1}: ${line.trim()}`));
    }
  }
}

walk("src");
if (hits.length) {
  console.error(`Em dashes are not allowed in website copy (${hits.length}):\n${hits.join("\n")}`);
  process.exit(1);
}
console.log("check-copy: no em dashes");
