// Shared helpers for the Pinshuo mini "cutaway" plates (epic-infographics, design language: cutaway).
// Every plate is generated for two languages (zh, en) from one script.
import { writeFileSync } from 'node:fs';

export const FONTS =
  '<link rel="preconnect" href="https://fonts.googleapis.com"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>' +
  '<link href="https://fonts.googleapis.com/css2?family=Bitter:wght@500;600;700;800&family=Source+Sans+3:ital,wght@0,400;0,600;0,700;1,400&display=swap" rel="stylesheet">';

const GRAIN =
  "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='240' height='240'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='0.9' numOctaves='2' stitchTiles='stitch'/%3E%3CfeColorMatrix type='matrix' values='0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0.6 0.6 0.6 0 0'/%3E%3C/filter%3E%3Crect width='240' height='240' filter='url(%23n)' opacity='0.28'/%3E%3C/svg%3E\")";

export function css(W, H) {
  return `
*,*::before,*::after{box-sizing:border-box;margin:0;padding:0}
:root{
  --bg:#FAF6EC;--surface:#F1EADA;--surface-2:#E4DBC4;--ink:#2B2A26;--ink-muted:#6E695D;
  --chart-1:#B5432F;--chart-2:#3E6DA6;--chart-3:#B57F1B;--chart-4:#0E8E76;--chart-5:#7B5397;
  --de-emphasis:#CFC7B2;
  --font-display:'Bitter','Noto Sans CJK SC',serif;--font-body:'Source Sans 3','Noto Sans CJK SC',sans-serif;
  --space-1:8px;--space-2:16px;--space-3:24px;--space-4:40px;--space-5:64px;--radius:0;
}
html,body{background:var(--bg)}
body{width:${W}px;font-family:var(--font-body);color:var(--ink)}
.canvas{position:relative;width:${W}px;height:${H}px;overflow:hidden;
  background:radial-gradient(ellipse 70% 60% at 50% 38%,#FDFAF1 0%,var(--bg) 55%,#F4EEDD 100%)}
.canvas>svg{position:absolute;inset:0;width:${W}px;height:${H}px}
.grain{position:absolute;inset:0;pointer-events:none;opacity:.55;mix-blend-mode:multiply;background-image:${GRAIN}}
text{font-family:var(--font-body)}
.d{font-family:var(--font-display);font-weight:800}
.m{fill:var(--ink-muted)}
.mono{font-family:ui-monospace,'DejaVu Sans Mono',monospace}
`;
}

export function doc({ title, lang, W, H, body, defs = '', extraCss = '', comment = '' }) {
  return `<!doctype html>
<html lang="${lang === 'zh' ? 'zh-CN' : 'en'}">
<head><meta charset="utf-8"><title>${title}</title>
${FONTS}
<style>${css(W, H)}${extraCss}</style></head>
<body>
<!-- ${comment} -->
<div class="canvas">
<svg viewBox="0 0 ${W} ${H}" xmlns="http://www.w3.org/2000/svg">
<defs>
<pattern id="hatch" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><line x1="0" y1="0" x2="0" y2="5" stroke="#2B2A26" stroke-opacity=".5" stroke-width="1"/></pattern>
<pattern id="grid" width="40" height="40" patternUnits="userSpaceOnUse"><path d="M40 0H0V40" fill="none" stroke="#2B2A26" stroke-opacity=".05" stroke-width="1"/></pattern>
<pattern id="ridge" width="14" height="14" patternUnits="userSpaceOnUse"><line x1="7" y1="0" x2="7" y2="14" stroke="#2B2A26" stroke-opacity=".10" stroke-width="2"/></pattern>
<marker id="arr" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="8" markerHeight="8" orient="auto-start-reverse"><path d="M0 1L9 5L0 9z" fill="#2B2A26"/></marker>
${defs}
</defs>
<rect width="${W}" height="${H}" fill="url(#grid)"/>
${body}
</svg>
<div class="grain"></div>
</div>
</body></html>`;
}

// ---------- primitives ----------
const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
export const col = (n) => `var(--chart-${n})`;

/** single-line text */
export function T(x, y, s, o = {}) {
  const { size = 15, w = 400, c = 'ink', a = 'start', cls = '', italic = false, ls } = o;
  const fill = c === 'ink' ? 'var(--ink)' : c === 'muted' ? 'var(--ink-muted)' : c;
  return `<text x="${x}" y="${y}" font-size="${size}" font-weight="${w}" text-anchor="${a}" fill="${fill}"${
    italic ? ' font-style="italic"' : ''}${ls ? ` letter-spacing="${ls}"` : ''}${cls ? ` class="${cls}"` : ''}>${esc(s)}</text>`;
}
/** multi-line text; lines is an array; lh = line height px */
export function TL(x, y, lines, o = {}) {
  const { size = 14, lh = size * 1.4, w = 400, c = 'ink', a = 'start', cls = '' } = o;
  const fill = c === 'ink' ? 'var(--ink)' : c === 'muted' ? 'var(--ink-muted)' : c;
  return `<text x="${x}" y="${y}" font-size="${size}" font-weight="${w}" text-anchor="${a}" fill="${fill}"${cls ? ` class="${cls}"` : ''}>${lines
    .map((l, i) => `<tspan x="${x}" dy="${i === 0 ? 0 : lh}">${esc(l)}</tspan>`)
    .join('')}</text>`;
}

/** hand-tinted fill + ink outline rectangle */
export function R(x, y, w, h, { c = 'surface', op = 1, stroke = 1.5, dash = '', r = 0 } = {}) {
  const fill = /^\d$/.test(String(c)) ? `var(--chart-${c})` : `var(--${c})`;
  return `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${fill}" fill-opacity="${op}" stroke="var(--ink)" stroke-width="${stroke}"${dash ? ` stroke-dasharray="${dash}"` : ''}/>`;
}
/** hatched wall band (wall thickness) */
export function wall(x, y, w, h) {
  return `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1.5"/>`;
}
/** numbered callout circle */
export function callout(n, x, y, c = 1, r = 13) {
  return `<g><circle cx="${x}" cy="${y}" r="${r}" fill="${col(c)}" stroke="var(--bg)" stroke-width="2"/><text x="${x}" y="${y + 5}" font-size="14" font-weight="700" text-anchor="middle" fill="#FAF6EC">${n}</text></g>`;
}
/** leader line: points [[x,y],...] ending in a 4px open circle */
export function leader(pts, { end = true } = {}) {
  const d = pts.map((p, i) => `${i ? 'L' : 'M'}${p[0]} ${p[1]}`).join(' ');
  const [lx, ly] = pts[pts.length - 1];
  return `<path d="${d}" fill="none" stroke="var(--ink)" stroke-width="1"/>${end ? `<circle cx="${lx}" cy="${ly}" r="4" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>` : ''}`;
}
/** gear polygon */
export function gear(cx, cy, r, teeth = 10, c = 3, hole = 0.28) {
  const ro = r, ri = r * 0.8;
  let d = '';
  const n = teeth * 4;
  for (let i = 0; i < n; i++) {
    const ang = (i / n) * Math.PI * 2;
    const rr = i % 4 === 0 || i % 4 === 1 ? ro : ri;
    d += `${i ? 'L' : 'M'}${(cx + rr * Math.cos(ang)).toFixed(1)} ${(cy + rr * Math.sin(ang)).toFixed(1)} `;
  }
  return `<path d="${d}Z" fill="${col(c)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.3"/><circle cx="${cx}" cy="${cy}" r="${r * hole}" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.2"/>`;
}
/** tiny seated typist (ink line figure), facing right. (x,y) = seat position on floor line */
export function typist(x, y, s = 1) {
  return `<g transform="translate(${x} ${y}) scale(${s})" fill="none" stroke="var(--ink)" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
<circle cx="0" cy="-74" r="9" fill="var(--surface-2)"/>
<path d="M-2 -64 L-6 -34" /><path d="M-6 -34 L8 -34 L10 -8"/><path d="M8 -34 L24 -30"/>
<path d="M-2 -60 L14 -48 L30 -46" /><path d="M-6 -34 L-4 -4" />
<path d="M-6 -78 q4 -8 12 -3" stroke-width="2"/>
<rect x="-16" y="-34" width="14" height="4" fill="var(--chart-1)" fill-opacity=".5"/>
</g>`;
}
/** standing figure for scale */
export function walker(x, y, s = 1, c = 2) {
  return `<g transform="translate(${x} ${y}) scale(${s})" fill="none" stroke="var(--ink)" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
<circle cx="0" cy="-48" r="6" fill="var(--surface-2)"/>
<path d="M0 -41 L0 -22"/><path d="M0 -22 L-5 0"/><path d="M0 -22 L5 0"/>
<path d="M0 -38 L-8 -28"/><path d="M0 -38 L8 -30"/>
<rect x="-5" y="-40" width="10" height="16" fill="${col(c)}" fill-opacity=".45" stroke="none"/>
</g>`;
}
/** pipe segment (horizontal). */
export function pipeH(x1, x2, y, th = 22, c = 2) {
  return `<g><rect x="${x1}" y="${y - th / 2}" width="${x2 - x1}" height="${th}" fill="${col(c)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.4"/>
<line x1="${x1}" y1="${y - th / 2 + 5}" x2="${x2}" y2="${y - th / 2 + 5}" stroke="#fff" stroke-opacity=".35" stroke-width="2"/>
<rect x="${x1 - 5}" y="${y - th / 2 - 4}" width="8" height="${th + 8}" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1.3"/>
<rect x="${x2 - 3}" y="${y - th / 2 - 4}" width="8" height="${th + 8}" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1.3"/></g>`;
}
/** museum placard */
export function placard(x, y, w, h) {
  return `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="var(--surface)" stroke="var(--ink)" stroke-width="2"/><rect x="${x + 5}" y="${y + 5}" width="${w - 10}" height="${h - 10}" fill="none" stroke="var(--ink)" stroke-width="0.8"/>`;
}
/** plate frame with registration crosses */
export function frame(W, H, tag) {
  const cross = (x, y) => `<path d="M${x - 9} ${y}H${x + 9}M${x} ${y - 9}V${y + 9}" stroke="var(--ink)" stroke-width="1"/><circle cx="${x}" cy="${y}" r="5" fill="none" stroke="var(--ink)" stroke-width="1"/>`;
  return `<rect x="18" y="18" width="${W - 36}" height="${H - 36}" fill="none" stroke="var(--ink)" stroke-width="2"/>
<rect x="26" y="26" width="${W - 52}" height="${H - 52}" fill="none" stroke="var(--ink)" stroke-width="0.8"/>
${cross(18, 18)}${cross(W - 18, 18)}${cross(18, H - 18)}${cross(W - 18, H - 18)}
${tag ? T(W - 44, 54, tag, { size: 13, w: 600, c: 'muted', a: 'end', ls: 1.5 }) : ''}`;
}
/** caption block in a margin column: numbered circle + bold lead-in + body lines */
export function caption(x, y, n, c, lead, lines, { size = 14, lh = 19.5, leadSize = 15.5 } = {}) {
  return `${callout(n, x + 13, y + 11, c)}${T(x + 36, y + 16, lead, { size: leadSize, w: 700 })}${TL(x + 36, y + 16 + lh + 2, lines, { size, lh })}`;
}
/** dimension line with arrows at both ends (horizontal) */
export function dimH(x1, x2, y) {
  return `<path d="M${x1} ${y}H${x2}" stroke="var(--ink)" stroke-width="1" marker-start="url(#arr)" marker-end="url(#arr)"/><path d="M${x1} ${y - 6}V${y + 6}M${x2} ${y - 6}V${y + 6}" stroke="var(--ink)" stroke-width="1"/>`;
}
export function write(path, s) {
  writeFileSync(path, s);
}
