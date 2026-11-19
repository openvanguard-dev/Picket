// Builds the Picket app icon (design/app-icon/app-icon.png, 1024×1024) from Pip.
//
// Usage: node design/app-icon/build-icon.mjs [chrome-path]
// Then:  cd apps/picket-app && pnpm tauri icon ../../design/app-icon/app-icon.png
//
// Pip raising his lantern on a Night Watch navy rounded square, on Apple's macOS icon
// grid (824 pt body inside a 1024 canvas). Rendered with headless Chrome so the icon
// always matches design/pip/pip.svg.
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const CHROME = process.argv[2] ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const OUT = path.join(HERE, "app-icon.png");

const pip = readFileSync(path.join(HERE, "../pip/pip.svg"), "utf8")
  .replace(/<title>[\s\S]*?<\/title>/, "")
  .replace(/<!--[\s\S]*?-->/g, "")
  .replace(
    /<svg\b[^>]*>/,
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 160" class="pip" data-skin="nightwatch" data-mood="needs-permission" x="132" y="150" width="760" height="760">',
  );

const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <defs>
    <clipPath id="body"><rect x="100" y="100" width="824" height="824" rx="185"/></clipPath>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#2E4166"/>
      <stop offset="1" stop-color="#16233A"/>
    </linearGradient>
    <radialGradient id="glow" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0" stop-color="#FFE3A3" stop-opacity="0.55"/>
      <stop offset="1" stop-color="#FFE3A3" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <g clip-path="url(#body)">
    <rect x="100" y="100" width="824" height="824" fill="url(#sky)"/>
    <g fill="#FFF8EA">
      <circle cx="232" cy="236" r="9" opacity="0.9"/>
      <circle cx="318" cy="182" r="5" opacity="0.7"/>
      <circle cx="196" cy="356" r="5" opacity="0.6"/>
      <path d="M842 196 q0 26 26 26 q-26 0 -26 26 q0 -26 -26 -26 q26 0 26 -26 Z" opacity="0.85"/>
    </g>
    <circle cx="742" cy="478" r="230" fill="url(#glow)"/>
    ${pip}
  </g>
  <rect x="100.5" y="100.5" width="823" height="823" rx="184.5" fill="none" stroke="#0B1220" stroke-opacity="0.35"/>
</svg>`;

const html = `<!doctype html><html><head><style>
  html, body { margin: 0; background: transparent; }
  svg.pip * { animation: none !important; }
</style></head><body>${svg}</body></html>`;

const dir = mkdtempSync(path.join(tmpdir(), "picket-icon-"));
try {
  const page = path.join(dir, "icon.html");
  writeFileSync(page, html);
  execFileSync(CHROME, [
    "--headless=new",
    "--disable-gpu",
    "--hide-scrollbars",
    "--force-device-scale-factor=1",
    "--default-background-color=00000000",
    "--window-size=1024,1024",
    `--user-data-dir=${path.join(dir, "profile")}`,
    `--screenshot=${OUT}`,
    `file://${page}`,
  ], { stdio: "ignore" });
  writeFileSync(path.join(HERE, "app-icon.svg"), svg + "\n");
  console.log(`wrote ${path.relative(process.cwd(), OUT)}`);
} finally {
  rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
