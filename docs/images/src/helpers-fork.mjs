// Extra drawing helpers for the reset / fallback / states plates (do not edit lib.mjs).
import { T, TL, col, callout } from './lib.mjs';

/** circle label with arbitrary short text (e.g. "A1") */
export function lab(label, x, y, c = 1, r = 15) {
  return `<g><circle cx="${x}" cy="${y}" r="${r}" fill="${col(c)}" stroke="var(--bg)" stroke-width="2"/><text x="${x}" y="${y + 4.5}" font-size="13" font-weight="700" text-anchor="middle" fill="#FAF6EC">${label}</text></g>`;
}
/** caption block with a text label circle */
export function cap2(x, y, label, c, lead, lines, { size = 14, lh = 19.5, leadSize = 15.5, r = 15 } = {}) {
  return `${lab(label, x + r, y + 11, c, r)}${T(x + r * 2 + 8, y + 16, lead, { size: leadSize, w: 700 })}${TL(x + r * 2 + 8, y + 16 + lh + 2, lines, { size, lh })}`;
}
/** small hanging sign (mono text) */
export function sign(x, y, w, text, { size = 14, mono = true, h = 22 } = {}) {
  return `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>${T(x + w / 2, y + h - 6.5, text, { size, w: 700, a: 'middle', cls: mono ? 'mono' : '' })}`;
}
/** width estimate for a chip / sign text */
export const tw = (s, size = 14, lang = 'zh') => {
  let w = 0;
  for (const ch of s) w += /[　-鿿＀-￯]/.test(ch) ? size : size * 0.56;
  return Math.ceil(w);
};
/** paper slip with text (preedit) */
export function slip(x, y, w, h, text, { struck = false, c = 'var(--bg)' } = {}) {
  return `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${c}" stroke="var(--ink)" stroke-width="1.3"/>${text ? T(x + w / 2, y + h / 2 + 5, text, { size: 15, w: 700, a: 'middle', cls: 'mono' }) : ''}${
    struck ? `<path d="M${x - 4} ${y + h + 3}L${x + w + 4} ${y - 3}" stroke="${col(1)}" stroke-width="2.4"/>` : ''}`;
}
/** session ticket */
export function ticket(x, y, c = 4, check = false, text = '') {
  return `<path d="M${x} ${y}h46v62l-8 -7l-8 7l-8 -7l-8 7l-8 -7l-6 7z" fill="${col(c)}" fill-opacity=".55" stroke="var(--ink)" stroke-width="1.4"/>${
    text ? T(x + 23, y + 20, text, { size: 12.5, w: 700, a: 'middle' }) : ''}${
    check ? `<path d="M${x + 11} ${y + 36}l8 9l16 -18" fill="none" stroke="var(--ink)" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/>` : ''}`;
}
/** padlock */
export function padlock(x, y, open = false, c = 3) {
  return `<g><rect x="${x}" y="${y}" width="26" height="20" fill="${col(c)}" fill-opacity=".6" stroke="var(--ink)" stroke-width="1.4"/><circle cx="${x + 13}" cy="${y + 10}" r="2.5" fill="var(--ink)"/>${
    open ? `<path d="M${x + 5} ${y}V${y - 12}a8 8 0 0 1 16 0V${y - 7}" fill="none" stroke="var(--ink)" stroke-width="2.2"/>` : `<path d="M${x + 5} ${y}V${y - 6}a8 8 0 0 1 16 0V${y}" fill="none" stroke="var(--ink)" stroke-width="2.2"/>`}</g>`;
}
/** circular reset arrow icon */
export function resetIcon(x, y, r = 12, c = 1) {
  return `<circle cx="${x}" cy="${y}" r="${r + 7}" fill="${col(c)}" fill-opacity=".45" stroke="var(--ink)" stroke-width="1.3"/><path d="M${x - r * 0.75} ${y + r * 0.35}A${r * 0.85} ${r * 0.85} 0 1 1 ${x + r * 0.25} ${y + r * 0.85}" fill="none" stroke="var(--ink)" stroke-width="2.2"/><path d="M${x + r * 0.25} ${y + r * 0.85}l-7 -1l4 -7z" fill="var(--ink)" stroke="var(--ink)" stroke-width="1"/>`;
}
/** monitor with text field */
export function monitor(x, y, w, h, text = '', { dark = false } = {}) {
  return `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.8"/>
<rect x="${x + 7}" y="${y + 7}" width="${w - 14}" height="${h - 14}" fill="${dark ? 'var(--surface-2)' : 'var(--bg)'}" stroke="var(--ink)" stroke-width="1"/>
${dark ? '' : `<rect x="${x + 13}" y="${y + 17}" width="${w - 26}" height="20" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1"/>${text ? T(x + 19, y + 32, text, { size: 14, w: 700, cls: 'mono' }) : ''}<path d="M${x + 14} ${y + 52}h${w - 36}M${x + 14} ${y + 64}h${w - 52}" stroke="var(--ink-muted)" stroke-width="2" stroke-opacity=".5"/>`}
<path d="M${x + w / 2} ${y + h}v14M${x + w / 2 - 22} ${y + h + 14}h44" stroke="var(--ink)" stroke-width="2"/>`;
}
/** tinted room (paper base + tint) */
export function room(x, y, w, h, c, op = 0.14) {
  return `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.5"/><rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${col(c)}" fill-opacity="${op}"/>`;
}
/** vertical pipe */
export function pipeV(x, y1, y2, th = 20, c = 2) {
  return `<g><rect x="${x - th / 2}" y="${y1}" width="${th}" height="${y2 - y1}" fill="${col(c)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.4"/>
<line x1="${x - th / 2 + 5}" y1="${y1}" x2="${x - th / 2 + 5}" y2="${y2}" stroke="#fff" stroke-opacity=".35" stroke-width="2"/>
<rect x="${x - th / 2 - 4}" y="${y1 - 3}" width="${th + 8}" height="8" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1.3"/>
<rect x="${x - th / 2 - 4}" y="${y2 - 5}" width="${th + 8}" height="8" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1.3"/></g>`;
}
