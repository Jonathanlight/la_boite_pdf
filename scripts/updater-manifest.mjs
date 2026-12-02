// Construit latest.json (manifeste du module de mise à jour de Tauri) à
// partir des paquets et de leurs signatures (.sig). Sans signature : échec,
// pas de manifeste (les mises à jour restent désactivées).
// Usage : node scripts/updater-manifest.mjs <dossier> <tag> <url de base>
import { readdirSync, readFileSync, statSync } from "node:fs";
import { basename, join } from "node:path";

const [dir, tag, base] = process.argv.slice(2);
const files = [];
const walk = (d) => {
  for (const f of readdirSync(d)) {
    const p = join(d, f);
    if (statSync(p).isDirectory()) walk(p);
    else files.push(p);
  }
};
walk(dir);

// Paquet de mise à jour par plateforme (archive de l'app macOS, NSIS, AppImage).
const targets = {
  "darwin-aarch64": (f) => f.endsWith(".app.tar.gz"),
  "windows-x86_64": (f) => f.endsWith("-setup.exe"),
  "linux-x86_64": (f) => f.endsWith(".AppImage"),
};
const platforms = {};
for (const [key, match] of Object.entries(targets)) {
  const pkg = files.find((f) => match(f) && files.includes(`${f}.sig`));
  if (pkg) platforms[key] = { signature: readFileSync(`${pkg}.sig`, "utf8").trim(), url: `${base}/${encodeURIComponent(basename(pkg))}` };
}
if (Object.keys(platforms).length === 0) {
  console.error("aucun paquet signé : pas de manifeste");
  process.exit(1);
}
console.log(JSON.stringify({ version: tag.replace(/^v/, ""), notes: "", pub_date: new Date().toISOString(), platforms }, null, 2));
