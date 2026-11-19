// Builds design/gallery.html from tokens.json, tokens.css, pip.svg and the menu-bar glyphs.
// Usage: node design/build-gallery.mjs
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const R = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const tokens = JSON.parse(fs.readFileSync(R+'/design/tokens.json','utf8'));
const tokensCss = fs.readFileSync(R+'/design/tokens.css','utf8').replace(/^\/\*[\s\S]*?\*\/\s*/,'');
const pipSrc = fs.readFileSync(R+'/design/pip/pip.svg','utf8');
const pipStyle = pipSrc.match(/<style>([\s\S]*?)<\/style>/)[1];
const pipBody = pipSrc
  .replace(/<style>[\s\S]*?<\/style>\s*/,'')
  .replace(/<title>[\s\S]*?<\/title>\s*/,'')
  .replace(/<!--[\s\S]*?-->\s*/g,'')
  .replace(/\n\s*\n/g,'\n');
const pip = (mood, size, extra='') => pipBody.replace(/<svg\b[^>]*>/, `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 160" width="${size}" height="${size}" class="pip" data-mood="${mood}" ${extra}>`);
const glyph = n => fs.readFileSync(R+`/design/pip/menubar/${n}.svg`,'utf8').replace(/<!--[\s\S]*?-->\s*/g,'').replace(/<title>[\s\S]*?<\/title>\s*/,'').replace(/width="22" height="22"/,'width="22" height="22" aria-hidden="true" focusable="false"').replace(/ role="img" aria-label="[^"]*"/,'').replace(/"#000"/g,'"currentColor"');

const ICON = {
  'idle': '<path d="M1.5 8s2.4-4.5 6.5-4.5S14.5 8 14.5 8 12.1 12.5 8 12.5 1.5 8 1.5 8Z"/><circle cx="8" cy="8" r="2"/>',
  'working': '<circle cx="3.5" cy="8" r="1.1" class="dot"/><circle cx="8" cy="8" r="1.1" class="dot"/><circle cx="12.5" cy="8" r="1.1" class="dot"/>',
  'needs-permission': '<path d="M6 3.5a2 2 0 0 1 4 0"/><rect x="4.5" y="4.5" width="7" height="8.5" rx="1.8"/><path d="M8 7v3"/><path d="M5 15h6"/>',
  'asking': '<circle cx="8" cy="8" r="6.5"/><path d="M6.2 6.3a1.9 1.9 0 1 1 2.6 1.8c-.5.2-.8.6-.8 1.2v.4"/><circle cx="8" cy="11.6" r=".6" class="dot"/>',
  'plan-review': '<path d="M4 2.5h8.5v9a2 2 0 0 1-2 2H3.5"/><path d="M4 2.5a1.5 1.5 0 0 0-1.5 1.5v1.5H4"/><path d="M3.5 13.5a2 2 0 0 0 2-2V2.5"/><path d="M7.5 6h3M7.5 8.5h3"/>',
  'done': '<path d="M3 8.5l3.2 3L13 4.5"/>',
  'denied': '<path d="M5 8V3.5a1 1 0 0 1 2 0V7M7 7V2.5a1 1 0 0 1 2 0V7M9 7V3.5a1 1 0 0 1 2 0V9c0 3-1.8 5-4.3 5-2 0-3-1.2-4-3l-1-2a1 1 0 0 1 1.7-1L5 9.5"/>',
  'timeout': '<path d="M4 1.5h8M4 14.5h8"/><path d="M5 1.5v2.5L8 8 5 12v2.5M11 1.5v2.5L8 8l3 4v2.5"/>',
  'error': '<path d="M8 2 14.5 13.5h-13Z"/><path d="M8 6.5v3"/><circle cx="8" cy="11.6" r=".6" class="dot"/>',
  'offline': '<path d="M2 14c1.5 0 2-2 3.5-2"/><rect x="5.5" y="9.5" width="3" height="5" rx="1" transform="rotate(-45 7 12)"/><path d="M9.5 8.5l1.5-1.5M10.8 4.8 12.5 3M11.2 9.2 13 7.5"/><path d="M9 3.5 12.5 7"/>',
  'no-sessions': '<path d="M13 9.5A5.5 5.5 0 0 1 6.5 3a5.5 5.5 0 1 0 6.5 6.5Z"/>',
};
const icon = (s) => `<svg class="ico" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true" focusable="false">${ICON[s]}</svg>`;

const STATES = [
 ['idle','Watching','fog','Claude is idle in api-service. Nothing needs you.'],
 ['working','Working','dawn','Claude is working in api-service.'],
 ['needs-permission','Needs your OK','lantern','Claude wants to run a command in api-service.'],
 ['asking','Has a question','lantern','Codex has a question about web-app: Which database should I use?'],
 ['plan-review','Plan ready for review','lantern','Claude has a plan for api-service. Take a look before it starts.'],
 ['done','Done','green','Claude finished in api-service.'],
 ['denied','Denied','red','You said no. Claude won’t run that command.'],
 ['timeout','Timed out','fog','No answer after 2 minutes, so the question went back to your terminal.'],
 ['error','Something went wrong','red','Picket couldn’t read this session. Your terminal still works as usual.'],
 ['offline','Picket is offline','fog','Picket’s background service isn’t running. Questions go to your terminal until it’s back.'],
 ['no-sessions','No sessions','fog','No coding agents are running. Start one in your terminal and Pip will keep watch.'],
];

// contrast
const lum=h=>{const n=[1,3,5].map(i=>parseInt(h.slice(i,i+2),16)/255).map(v=>v<=0.03928?v/12.92:((v+0.055)/1.055)**2.4);return 0.2126*n[0]+0.7152*n[1]+0.0722*n[2]};
const ratio=(a,b)=>{const[x,y]=[lum(a),lum(b)].sort((p,q)=>q-p);return (x+0.05)/(y+0.05)};
const C=tokens.color, g=p=>p.split('.').reduce((o,k)=>o[k],C);
const cr=(f,b,m)=>ratio(g(f)[m],g(b)[m]).toFixed(2);
const SW = [
 ['ink','900','Ink 900','Deep navy base'],
 ['fog','page','Fog page','Page background'],
 ['fog','surface','Fog surface','Cards, popover'],
 ['fog','raised','Fog raised','Hover, chips'],
 ['lantern','fill','Lantern','Needs you'],
 ['signal-green','fill','Signal green','Done, allowed'],
 ['signal-red','fill','Signal red','Denied, error'],
 ['dawn','fill','Dawn','Info, working'],
];
const swatch = ([r,k,name,use]) => {
  const v=C[r][k];
  let pair, note;
  if (r==='ink') { pair=['lantern.fill','ink.900']; note='lantern on ink'; }
  else if (r==='fog') { pair=['text.primary',`${r}.${k}`]; note='primary text on it'; }
  else { pair=[`${r}.on`,`${r}.fill`]; note='label on fill'; }
  const extra = r==='ink' ? `<li><span>dawn on ink (non-text, 3:1)</span><b>${cr('dawn.fill','ink.900','light')} / ${cr('dawn.fill','ink.900','dark')}</b></li>` : (r!=='fog') ? `<li><span>${r}.text on surface</span><b>${cr(r+'.text','fog.surface','light')} / ${cr(r+'.text','fog.surface','dark')}</b></li>` : `<li><span>secondary text on it</span><b>${cr('text.secondary',`${r}.${k}`,'light')} / ${cr('text.secondary',`${r}.${k}`,'dark')}</b></li>`;
  return `<article class="swatch">
  <div class="chip" style="background:var(--color-${r}-${k})"><span style="color:var(--color-${pair[0].replace('.','-')})">Aa</span></div>
  <div class="sw-meta"><h3>${name}</h3><p class="muted">${use}</p>
  <p class="mono small">--color-${r}-${k}<br>${v.light} / ${v.dark}</p>
  <ul class="ratios"><li><span>${note}</span><b>${cr(pair[0],pair[1],'light')} / ${cr(pair[0],pair[1],'dark')}</b></li>${extra}</ul></div></article>`;
};

const stateCard = ([s,label,tone,copy]) => `<article class="state-card" data-tone="${tone}">
  <div class="state-art">
    ${pip(s,160,'aria-hidden="true" focusable="false"')}
    <div class="state-small">${pip(s,48,'aria-hidden="true" focusable="false"')}<span class="muted caption">48px</span></div>
  </div>
  <div class="state-text">
    <p class="badge">${icon(s)}<span>${label}</span></p>
    <p class="copy">${copy}</p>
    <p class="mono small muted">data-mood="${s}"</p>
  </div>
</article>`;

const html = `<title>Picket Night Watch</title>
<meta name="claude:viewport-fit-sides" content="cover">
<style>
/* ---- design/tokens.css (generated from design/tokens.json), inlined ---- */
${tokensCss}
/* ---- gallery-only tokens (fixed menu-bar strip colours, same in both themes) ---- */
:root {
  --gallery-strip-light: #E8EBF1;
  --gallery-strip-light-text: #2A3449;
  --gallery-glyph-on-light: #000000;
  --gallery-strip-dark: #1E2433;
  --gallery-strip-dark-text: #D5DCE8;
  --gallery-glyph-on-dark: #FFFFFF;
}
@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) { --gallery-strip-light: #E8EBF1; --gallery-strip-dark: #1E2433; }
}
:root[data-theme="dark"] { --gallery-strip-light: #E8EBF1; --gallery-strip-dark: #1E2433; }

/* ---- design/pip/pip.svg embedded style (shared by every inline Pip) ---- */
${pipStyle}

/* ---- page ---- */
*, *::before, *::after { box-sizing: border-box; }
html { -webkit-text-size-adjust: 100%; }
body {
  margin: 0;
  background: var(--color-fog-page);
  color: var(--color-text-primary);
  font-family: var(--font-ui);
  font-size: var(--type-body-size);
  line-height: var(--type-body-line);
  padding-left: max(16px, env(safe-area-inset-left, 0px));
  padding-right: max(16px, env(safe-area-inset-right, 0px));
  padding-block: var(--space-8) var(--space-16);
  overflow-wrap: break-word;
}
.wrap { max-width: 1120px; margin: 0 auto; }
h1, h2, h3 { margin: 0; letter-spacing: var(--type-tracking-tight); }
h1 { font-size: var(--type-display-size); line-height: var(--type-display-line); font-weight: var(--font-weight-bold); }
h2 { font-size: var(--type-heading-size); line-height: var(--type-heading-line); font-weight: var(--font-weight-semibold); }
h3 { font-size: var(--type-title-size); line-height: var(--type-title-line); font-weight: var(--font-weight-semibold); }
p { margin: 0; }
.muted { color: var(--color-text-secondary); }
.caption { font-size: var(--type-caption-size); line-height: var(--type-caption-line); }
.small { font-size: var(--type-caption-size); line-height: var(--type-caption-line); }
.mono { font-family: var(--font-mono); }
.eyebrow { font-size: var(--type-caption-size); line-height: var(--type-caption-line); letter-spacing: var(--type-tracking-caps); text-transform: uppercase; color: var(--color-text-secondary); font-weight: var(--font-weight-semibold); }
section { margin-top: var(--space-16); }
section > header { display: grid; gap: var(--space-2); margin-bottom: var(--space-6); max-width: 68ch; }
:focus-visible { outline: 2px solid var(--color-focus-ring); outline-offset: 2px; }
button { font: inherit; }

.ico { width: 16px; height: 16px; flex: none; fill: none; stroke: currentColor; stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; }
.ico .dot { fill: currentColor; stroke: none; }

/* hero */
.hero { display: grid; gap: var(--space-8); grid-template-columns: repeat(auto-fit, minmax(min(100%, 320px), 1fr)); align-items: center; }
.hero-intro { display: grid; gap: var(--space-4); }
.hero-intro p { max-width: 56ch; }
.theme-toggle { display: inline-flex; flex-wrap: wrap; gap: var(--space-1); padding: var(--space-1); border-radius: var(--radius-pill); background: var(--color-fog-raised); width: fit-content; }
.theme-toggle button { border: 0; background: transparent; color: var(--color-text-secondary); padding: var(--space-1) var(--space-3); border-radius: var(--radius-pill); cursor: pointer; min-height: 28px; transition: background var(--motion-duration-fast) var(--motion-ease-standard), color var(--motion-duration-fast) var(--motion-ease-standard); }
.theme-toggle button[aria-pressed="true"] { background: var(--color-fog-surface); color: var(--color-text-primary); box-shadow: var(--elevation-1); }
.stage { background: var(--color-fog-surface); border: 1px solid var(--color-fog-border); border-radius: var(--radius-xl); box-shadow: var(--elevation-2); padding: var(--space-6); display: grid; gap: var(--space-4); justify-items: center; }
.stage .pip { width: min(100%, 220px); height: auto; }
.stage-label { display: flex; align-items: center; gap: var(--space-2); min-height: 28px; }
.switcher { display: flex; flex-wrap: wrap; gap: var(--space-2); justify-content: center; }
.switcher button { border: 1px solid var(--color-fog-border); background: var(--color-fog-page); color: var(--color-text-primary); font-size: var(--type-label-size); line-height: var(--type-label-line); padding: var(--space-1) var(--space-3); border-radius: var(--radius-pill); cursor: pointer; min-height: 28px; transition: background var(--motion-duration-fast) var(--motion-ease-standard), border-color var(--motion-duration-fast) var(--motion-ease-standard); }
.switcher button:hover { background: var(--color-fog-raised); }
.switcher button[aria-pressed="true"] { background: var(--color-ink-800); border-color: var(--color-ink-800); color: var(--color-text-inverse); }
:root[data-theme="dark"] .switcher button[aria-pressed="true"] { background: var(--color-text-primary); border-color: var(--color-text-primary); color: var(--color-text-inverse); }
@media (prefers-color-scheme: dark) { :root:not([data-theme="light"]) .switcher button[aria-pressed="true"] { background: var(--color-text-primary); border-color: var(--color-text-primary); color: var(--color-text-inverse); } }

/* state grid */
.grid { display: grid; gap: var(--space-4); grid-template-columns: repeat(auto-fill, minmax(min(100%, 300px), 1fr)); }
.state-card { background: var(--color-fog-surface); border: 1px solid var(--color-fog-border); border-radius: var(--radius-lg); box-shadow: var(--elevation-1); padding: var(--space-4); display: grid; gap: var(--space-3); align-content: start; }
.state-art { display: flex; align-items: flex-end; justify-content: space-between; gap: var(--space-2); }
.state-art > .pip { width: 160px; height: 160px; max-width: 72%; }
.state-small { display: grid; justify-items: center; gap: var(--space-1); padding: var(--space-2); border-radius: var(--radius-md); background: var(--color-fog-raised); }
.state-text { display: grid; gap: var(--space-2); }
.badge { display: inline-flex; align-items: center; gap: var(--space-2); width: fit-content; padding: 2px var(--space-3) 2px var(--space-2); border-radius: var(--radius-pill); font-size: var(--type-label-size); line-height: var(--type-label-line); font-weight: var(--font-weight-semibold); }
[data-tone="fog"] .badge { background: var(--color-fog-raised); color: var(--color-text-secondary); }
[data-tone="dawn"] .badge { background: var(--color-dawn-soft); color: var(--color-dawn-text); }
[data-tone="lantern"] .badge { background: var(--color-lantern-soft); color: var(--color-lantern-text); box-shadow: inset 0 0 0 1px var(--color-lantern-edge); }
[data-tone="green"] .badge { background: var(--color-signal-green-soft); color: var(--color-signal-green-text); }
[data-tone="red"] .badge { background: var(--color-signal-red-soft); color: var(--color-signal-red-text); }
.copy { font-size: var(--type-body-size); line-height: var(--type-body-line); }

/* sample cards */
.samples { display: grid; gap: var(--space-4); grid-template-columns: repeat(auto-fill, minmax(min(100%, 340px), 1fr)); align-items: start; }
.card { background: var(--color-fog-surface); border: 1px solid var(--color-fog-border); border-radius: var(--radius-lg); box-shadow: var(--elevation-2); padding: var(--space-4); display: grid; gap: var(--space-3); }
.card-head { display: flex; gap: var(--space-3); align-items: flex-start; }
.card-head .pip { width: 48px; height: 48px; flex: none; }
.card-head div { display: grid; gap: var(--space-1); min-width: 0; }
.card-title { font-size: var(--type-title-size); line-height: var(--type-title-line); font-weight: var(--font-weight-semibold); }
.cmd { margin: 0; font-family: var(--font-mono); font-size: var(--type-mono-size); line-height: var(--type-mono-line); background: var(--color-fog-code); color: var(--color-text-code); border: 1px solid var(--color-fog-border); border-radius: var(--radius-md); padding: var(--space-2) var(--space-3); white-space: pre-wrap; overflow-wrap: anywhere; }
.cmd .prompt { color: var(--color-text-secondary); user-select: none; }
.actions { display: flex; flex-wrap: wrap; gap: var(--space-2); }
.btn { border-radius: var(--radius-md); padding: var(--space-2) var(--space-4); font-weight: var(--font-weight-semibold); font-size: var(--type-body-size); line-height: var(--type-body-line); border: 1px solid transparent; cursor: pointer; min-height: 32px; transition: filter var(--motion-duration-fast) var(--motion-ease-standard), background var(--motion-duration-fast) var(--motion-ease-standard); }
.btn-allow { background: var(--color-signal-green-fill); color: var(--color-signal-green-on); }
.btn-deny { background: var(--color-fog-surface); color: var(--color-signal-red-text); border-color: var(--color-fog-border-strong); }
.btn-quiet { background: transparent; color: var(--color-dawn-text); }
.btn-option { background: var(--color-fog-raised); color: var(--color-text-primary); border-color: var(--color-fog-border); text-align: left; }
.btn:hover { filter: brightness(0.96); }
.meta { display: flex; flex-wrap: wrap; gap: var(--space-1) var(--space-3); font-size: var(--type-caption-size); line-height: var(--type-caption-line); color: var(--color-text-secondary); }
.row { display: flex; align-items: center; gap: var(--space-3); padding: var(--space-2) var(--space-3); border-radius: var(--radius-md); }
.row + .row { border-top: 1px solid var(--color-fog-border); border-radius: 0; }
.row .pip { width: 32px; height: 32px; flex: none; }
.row .grow { flex: 1; min-width: 0; display: grid; }
.row .badge { padding-block: 0; }

/* palette */
.palette { display: grid; gap: var(--space-4); grid-template-columns: repeat(auto-fill, minmax(min(100%, 250px), 1fr)); }
.swatch { background: var(--color-fog-surface); border: 1px solid var(--color-fog-border); border-radius: var(--radius-lg); overflow: hidden; }
.swatch .chip { height: 84px; display: flex; align-items: flex-end; padding: var(--space-3); border-bottom: 1px solid var(--color-fog-border); }
.swatch .chip span { font-size: var(--type-heading-size); font-weight: var(--font-weight-semibold); }
.sw-meta { padding: var(--space-3); display: grid; gap: var(--space-1); }
.ratios { list-style: none; margin: var(--space-2) 0 0; padding: 0; display: grid; gap: var(--space-1); font-size: var(--type-caption-size); line-height: var(--type-caption-line); }
.ratios li { display: flex; justify-content: space-between; gap: var(--space-2); color: var(--color-text-secondary); }
.ratios b { font-family: var(--font-mono); font-weight: var(--font-weight-medium); color: var(--color-text-primary); white-space: nowrap; }
.note { margin-top: var(--space-4); padding: var(--space-3) var(--space-4); border-radius: var(--radius-md); background: var(--color-lantern-soft); color: var(--color-text-primary); border-left: 3px solid var(--color-lantern-edge); max-width: 72ch; }

/* type */
.type-list { background: var(--color-fog-surface); border: 1px solid var(--color-fog-border); border-radius: var(--radius-lg); padding: var(--space-2) var(--space-4); }
.type-row { display: grid; grid-template-columns: minmax(0, 120px) minmax(0, 1fr); gap: var(--space-4); align-items: baseline; padding: var(--space-3) 0; }
.type-row + .type-row { border-top: 1px solid var(--color-fog-border); }
@media (max-width: 480px) { .type-row { grid-template-columns: minmax(0, 1fr); gap: var(--space-1); } }

/* menu bar */
.strips { display: grid; gap: var(--space-4); grid-template-columns: repeat(auto-fill, minmax(min(100%, 320px), 1fr)); }
.strip { border-radius: var(--radius-lg); padding: var(--space-4); display: grid; gap: var(--space-3); }
.strip.light { background: var(--gallery-strip-light); color: var(--gallery-strip-light-text); }
.strip.dark { background: var(--gallery-strip-dark); color: var(--gallery-strip-dark-text); }
.strip.light .glyph svg { color: var(--gallery-glyph-on-light); }
.strip.dark .glyph svg { color: var(--gallery-glyph-on-dark); }
.glyph-row { display: flex; flex-wrap: wrap; gap: var(--space-6); align-items: flex-end; }
.glyph { display: grid; justify-items: center; gap: var(--space-2); font-size: var(--type-caption-size); line-height: var(--type-caption-line); }
.glyph-sizes { display: flex; gap: var(--space-2); align-items: flex-end; }
.glyph-sizes svg:nth-child(1) { width: 16px; height: 16px; }
.glyph-sizes svg:nth-child(2) { width: 18px; height: 18px; }
.glyph-sizes svg:nth-child(3) { width: 22px; height: 22px; }
.glyph-sizes svg:nth-child(4) { width: 44px; height: 44px; }

/* motion */
.motion-list { display: grid; gap: var(--space-2); padding: 0; margin: 0; list-style: none; max-width: 72ch; }
.motion-list li { padding: var(--space-3) var(--space-4); background: var(--color-fog-surface); border: 1px solid var(--color-fog-border); border-radius: var(--radius-md); }
footer { margin-top: var(--space-16); padding-top: var(--space-6); border-top: 1px solid var(--color-fog-border); color: var(--color-text-secondary); font-size: var(--type-caption-size); line-height: var(--type-caption-line); display: grid; gap: var(--space-2); max-width: 80ch; }
.sr-only { position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
/* Only the most urgent Pip on screen loops: small Pips in rows and thumbnails stay still. */
.row .pip *, .state-small .pip *, .card-still .pip * { animation: none !important; }
@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after { transition-duration: 1ms !important; animation-duration: 1ms !important; animation-iteration-count: 1 !important; }
}
</style>
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700&amp;family=JetBrains+Mono:wght@400;500&amp;display=swap">

<div class="wrap">
  <div class="hero">
    <div class="hero-intro">
      <p class="eyebrow">Picket design standard</p>
      <h1>Night Watch</h1>
      <p>A calm, focused theme for a tool that sits quietly until it needs you. Pip, the meerkat sentry, stands watch over your coding-agent sessions and calls out only when a session needs your OK, has a question or has a plan ready.</p>
      <p class="muted">Every state below pairs Pip with a text label and an icon. The face is never the only signal.</p>
      <div class="theme-toggle" role="group" aria-label="Theme">
        <button type="button" data-theme-set="auto" aria-pressed="true">Auto</button>
        <button type="button" data-theme-set="light" aria-pressed="false">Light</button>
        <button type="button" data-theme-set="dark" aria-pressed="false">Dark</button>
      </div>
    </div>
    <div class="stage" data-tone="lantern" id="stage">
      ${pip('needs-permission',220,'id="stage-pip" aria-hidden="true" focusable="false"')}
      <p class="stage-label badge" id="stage-label" aria-live="polite">${icon('needs-permission')}<span>Needs your OK</span></p>
      <div class="switcher" role="group" aria-label="Pip state">
        ${STATES.map(([s])=>`<button type="button" data-mood-set="${s}" aria-pressed="${s==='needs-permission'}">${s}</button>`).join('\n        ')}
      </div>
    </div>
  </div>

  <section aria-labelledby="h-cards">
    <header><p class="eyebrow">In use</p><h2 id="h-cards">Popover cards</h2>
    <p class="muted">Plain, user-side copy. The exact command is shown in mono and never paraphrased. Deny is never the primary style and Allow is not pre-focused.</p></header>
    <div class="samples">
      <article class="card" data-tone="lantern" aria-label="Permission request">
        <div class="card-head">${pip('needs-permission',48,'aria-hidden="true" focusable="false"')}
          <div><p class="badge">${icon('needs-permission')}<span>Needs your OK</span></p>
          <p class="card-title">Claude wants to run a command in api-service</p></div></div>
        <pre class="cmd"><span class="prompt">$ </span>npm test -- --runInBand --coverage=false</pre>
        <p class="meta"><span>Terminal: iTerm2, tab 3</span><span>Waiting 12s</span></p>
        <div class="actions"><button type="button" class="btn btn-allow">Allow</button><button type="button" class="btn btn-deny">Deny</button><button type="button" class="btn btn-quiet">Open terminal</button></div>
        <p class="caption muted">If you don’t answer in 2 minutes, the question goes back to your terminal. Nothing runs without you.</p>
      </article>

      <article class="card card-still" data-tone="lantern" aria-label="Question">
        <div class="card-head">${pip('asking',48,'aria-hidden="true" focusable="false"')}
          <div><p class="badge">${icon('asking')}<span>Has a question</span></p>
          <p class="card-title">Codex has a question about web-app</p></div></div>
        <p>Which database should I use for the session store?</p>
        <div class="actions" style="display:grid">
          <button type="button" class="btn btn-option">Postgres (already in docker-compose.yml)</button>
          <button type="button" class="btn btn-option">SQLite file in <span class="mono">./data</span></button>
          <button type="button" class="btn btn-quiet" style="justify-self:start">Answer in terminal</button>
        </div>
      </article>

      <article class="card" aria-label="Sessions list">
        <p class="eyebrow">Sessions</p>
        <div>
          <div class="row" data-tone="lantern">${pip('plan-review',32,'aria-hidden="true" focusable="false"')}<div class="grow"><b>api-service</b><span class="caption muted">Claude Code</span></div><span class="badge">${icon('plan-review')}<span>Plan ready</span></span></div>
          <div class="row" data-tone="dawn">${pip('working',32,'aria-hidden="true" focusable="false"')}<div class="grow"><b>web-app</b><span class="caption muted">Codex</span></div><span class="badge">${icon('working')}<span>Working</span></span></div>
          <div class="row" data-tone="green">${pip('done',32,'aria-hidden="true" focusable="false"')}<div class="grow"><b>docs-site</b><span class="caption muted">Claude Code</span></div><span class="badge">${icon('done')}<span>Done</span></span></div>
          <div class="row" data-tone="fog">${pip('timeout',32,'aria-hidden="true" focusable="false"')}<div class="grow"><b>infra</b><span class="caption muted">Claude Code</span></div><span class="badge">${icon('timeout')}<span>Timed out</span></span></div>
        </div>
        <p class="caption muted">Rows use 32px Pips, held still. Only the most urgent Pip on screen animates.</p>
      </article>
    </div>
  </section>

  <section aria-labelledby="h-states">
    <header><p class="eyebrow">Standard</p><h2 id="h-states">States, moods and labels</h2>
    <p class="muted">Eleven frozen states. Each shows Pip at 160px and 48px, the required label and icon, and a copy example. The UI only sets <span class="mono">data-mood</span>.</p></header>
    <div class="grid">
${STATES.map(stateCard).join('\n')}
    </div>
  </section>

  <section aria-labelledby="h-palette">
    <header><p class="eyebrow">Colour</p><h2 id="h-palette">Palette and contrast</h2>
    <p class="muted">Values shown as light / dark. Ratios are WCAG 2.x contrast, light / dark. Body text needs 4.5:1; non-text UI needs 3:1.</p></header>
    <div class="palette">
${SW.map(swatch).join('\n')}
    </div>
    <p class="note">Lantern amber is a decorative fill in the light theme (${cr('lantern.fill','fog.surface','light')}:1 on white). When amber must read as a boundary it gets a <span class="mono">lantern-edge</span> outline (${cr('lantern.edge','fog.surface','light')}:1). Text on amber always uses ink (<span class="mono">lantern-on</span>, ${cr('lantern.on','lantern.fill','light')}:1).</p>
  </section>

  <section aria-labelledby="h-type">
    <header><p class="eyebrow">Type</p><h2 id="h-type">Type scale</h2>
    <p class="muted">Inter for the interface, JetBrains Mono for commands and tool input. Both fall back to system fonts.</p></header>
    <div class="type-list">
      <div class="type-row"><span class="mono small muted">display 28/34</span><span style="font-size:var(--type-display-size);line-height:var(--type-display-line);font-weight:700;letter-spacing:var(--type-tracking-tight)">Pip is on watch</span></div>
      <div class="type-row"><span class="mono small muted">heading 20/28</span><span style="font-size:var(--type-heading-size);line-height:var(--type-heading-line);font-weight:600">2 sessions need you</span></div>
      <div class="type-row"><span class="mono small muted">title 16/22</span><span style="font-size:var(--type-title-size);line-height:var(--type-title-line);font-weight:600">Claude wants to run a command in api-service</span></div>
      <div class="type-row"><span class="mono small muted">body 14/20</span><span>If you don’t answer, the question goes back to your terminal.</span></div>
      <div class="type-row"><span class="mono small muted">label 13/18</span><span style="font-size:var(--type-label-size);line-height:var(--type-label-line);font-weight:600">Needs your OK</span></div>
      <div class="type-row"><span class="mono small muted">mono 13/20</span><span class="mono" style="font-size:var(--type-mono-size);line-height:var(--type-mono-line)">git push origin feature/login</span></div>
      <div class="type-row"><span class="mono small muted">caption 12/16</span><span class="caption muted">Claude Code · iTerm2, tab 3 · waiting 12s</span></div>
    </div>
  </section>

  <section aria-labelledby="h-menubar">
    <header><p class="eyebrow">macOS</p><h2 id="h-menubar">Menu-bar glyphs</h2>
    <p class="muted">Template images: black plus alpha only, tinted by macOS. Shown at 16, 18, 22 and 44px. On the dark strip the glyphs are drawn white to simulate macOS template tinting. PNG @1x/@2x export happens later in the app build.</p></header>
    <div class="strips">
      ${['light','dark'].map(t=>`<div class="strip ${t}"><p class="eyebrow" style="color:inherit">${t} menu bar</p><div class="glyph-row">
        ${[['idle','Watching'],['attention','Needs you'],['sleeping','No sessions']].map(([n,l])=>`<div class="glyph"><div class="glyph-sizes">${glyph(n)}${glyph(n)}${glyph(n)}${glyph(n)}</div><span>${n}.svg · ${l}</span></div>`).join('\n        ')}
      </div></div>`).join('\n      ')}
    </div>
  </section>

  <section aria-labelledby="h-motion">
    <header><p class="eyebrow">Motion</p><h2 id="h-motion">Motion rules</h2></header>
    <ul class="motion-list">
      <li>Short and gentle: 140ms hover, 220ms state crossfade, 360ms popover. Standard easing <span class="mono small">cubic-bezier(0.2, 0, 0, 1)</span>. No bounce, wiggle, shake or flashing.</li>
      <li>Only <b>needs-permission</b> pulses: a soft 2.4s glow on Pip’s lantern. Never pulse a card, a button or the menu-bar glyph.</li>
      <li>Only the most urgent Pip on screen loops. Rows and small Pips stay still.</li>
      <li>Every pose is static first, so a frozen frame says the same thing.</li>
      <li>With <span class="mono small">prefers-reduced-motion: reduce</span>, all Pip motion stops, duration tokens drop to 0 to 1ms, and state changes swap instantly.</li>
    </ul>
  </section>

  <footer>
    <p>Picket “Night Watch” theme, draft 0.1. Source of truth: <span class="mono">design/tokens.json</span>, <span class="mono">design/pip/pip.svg</span>, <span class="mono">spec/ui-guidelines.md</span>.</p>
    <p>Licensing, proposed and pending owner decision: Pip artwork and tokens under CC BY 4.0; the Picket name and logo reserved; code under Apache-2.0.</p>
  </footer>
</div>

<script>
(function () {
  var LABELS = ${JSON.stringify(Object.fromEntries(STATES.map(([s,l,t])=>[s,[l,t]])))};
  var ICONS = ${JSON.stringify(Object.fromEntries(STATES.map(([s])=>[s,icon(s)])))};
  var pipEl = document.getElementById('stage-pip');
  var stage = document.getElementById('stage');
  var label = document.getElementById('stage-label');
  var moodButtons = document.querySelectorAll('[data-mood-set]');
  moodButtons.forEach(function (b) {
    b.addEventListener('click', function () {
      var m = b.getAttribute('data-mood-set');
      pipEl.setAttribute('data-mood', m);
      stage.setAttribute('data-tone', LABELS[m][1]);
      label.innerHTML = ICONS[m] + '<span>' + LABELS[m][0] + '</span>';
      moodButtons.forEach(function (o) { o.setAttribute('aria-pressed', String(o === b)); });
    });
  });
  var themeButtons = document.querySelectorAll('[data-theme-set]');
  themeButtons.forEach(function (b) {
    b.addEventListener('click', function () {
      var t = b.getAttribute('data-theme-set');
      if (t === 'auto') document.documentElement.removeAttribute('data-theme');
      else document.documentElement.setAttribute('data-theme', t);
      themeButtons.forEach(function (o) { o.setAttribute('aria-pressed', String(o === b)); });
    });
  });
})();
</script>
`;
fs.writeFileSync(R+'/design/gallery.html', html);
console.log('gallery bytes', html.length);
