// Génère crates/pdf-core/src/metrics.rs à partir des métriques des polices
// standard embarquées dans pdf.js (Apache-2.0).
// Usage : node scripts/gen-font-metrics.mjs
import { readFileSync, writeFileSync } from "node:fs";

const src = readFileSync("node_modules/pdfjs-dist/build/pdf.worker.mjs", "utf8");
const encMatch = /const WinAnsiEncoding = \[([\s\S]*?)\];/.exec(src);
if (!encMatch) throw new Error("WinAnsiEncoding introuvable");
const enc = JSON.parse(`[${encMatch[1]}]`.replace(/,\s*]$/, "]"));

function table(name) {
  const start = src.indexOf(`t${name.includes("-") ? `["${name}"]` : `.${name}`} = getLookupTableFactory(function (t) {`, src.indexOf("const getMetrics"));
  if (start < 0) throw new Error(`métriques ${name} introuvables`);
  const end = src.indexOf("});", start);
  const widths = {};
  for (const m of src.slice(start, end).matchAll(/t(?:\.([A-Za-z0-9_]+)|\["([^"]+)"\]) = (\d+);/g)) {
    widths[m[1] ?? m[2]] = Number(m[3]);
  }
  return enc.map((g) => (g ? widths[g] ?? 0 : 0));
}

const fonts = ["Helvetica", "Helvetica-Bold", "Times-Roman", "Times-Bold"];
let out = `//! Largeurs des glyphes des polices standard PDF (1/1000 d'em), indexées
//! par code WinAnsi. Générées par \`scripts/gen-font-metrics.mjs\` à partir des
//! métriques Adobe Core14 reprises par pdf.js (Apache-2.0). Ne pas modifier.

`;
for (const f of fonts) {
  const id = f.toUpperCase().replace("-", "_");
  out += `pub const ${id}: [u16; 256] = [${table(f).join(", ")}];\n`;
}
writeFileSync("crates/pdf-core/src/metrics.rs", out);
console.log("metrics.rs écrit");
