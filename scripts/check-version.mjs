// Fails when the app version differs between package.json, Cargo.toml and tauri.conf.json,
// or from the release tag passed as the first argument (e.g. v0.2.0).
import { readFileSync } from "node:fs";

const pkg = JSON.parse(readFileSync("package.json", "utf8")).version;
const conf = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8")).version;
const cargo = /^version\s*=\s*"([^"]+)"/m.exec(readFileSync("src-tauri/Cargo.toml", "utf8"))?.[1];
const tag = process.argv[2]?.replace(/^v/, "");

const found = { "package.json": pkg, "Cargo.toml": cargo, "tauri.conf.json": conf, ...(tag ? { tag } : {}) };
const unique = new Set(Object.values(found));
console.log(found);
if (unique.size !== 1) {
  console.error("Version mismatch");
  process.exit(1);
}
console.log(`OK: ${[...unique][0]}`);
