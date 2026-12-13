// helpers shared by the typing/startup plates (fork-local; lib.mjs untouched)
import { T, TL, R, col } from './lib.mjs';

/** conveyor lane (pipe) with direction chevrons. dir 'r' or 'l'. */
export function lane(x1, x2, y, c = 2, dir = 'r', th = 14) {
  let ch = '';
  for (let x = x1 + 22; x < x2 - 16; x += 34) {
    ch += dir === 'r'
      ? `<path d="M${x - 4} ${y - 4}L${x + 3} ${y}L${x - 4} ${y + 4}" fill="none" stroke="var(--ink)" stroke-width="1.3"/>`
      : `<path d="M${x + 4} ${y - 4}L${x - 3} ${y}L${x + 4} ${y + 4}" fill="none" stroke="var(--ink)" stroke-width="1.3"/>`;
  }
  return `<rect x="${x1}" y="${y - th / 2}" width="${x2 - x1}" height="${th}" fill="${col(c)}" fill-opacity=".55" stroke="var(--ink)" stroke-width="1.3"/>${ch}`;
}
/** keycap */
export function keycap(x, y, k, s = 22) {
  return `<rect x="${x}" y="${y}" width="${s}" height="${s}" rx="3" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.5"/><rect x="${x + 3}" y="${y + 3}" width="${s - 6}" height="${s - 8}" rx="2" fill="none" stroke="var(--ink)" stroke-opacity=".35" stroke-width="1"/><text x="${x + s / 2}" y="${y + s / 2 + 5}" font-size="14" font-weight="700" text-anchor="middle" class="mono" fill="var(--ink)">${k}</text>`;
}
/** candidate slips in a row. n slips; lit = how many highlighted (numbered). */
export function slips(x, y, n, lit, { w = 26, h = 54, gap = 4, c = 1 } = {}) {
  let s = '';
  for (let i = 0; i < n; i++) {
    const xx = x + i * (w + gap);
    const on = i < lit;
    s += `<rect x="${xx}" y="${y}" width="${w}" height="${h}" fill="${on ? col(c) : 'var(--surface-2)'}" fill-opacity="${on ? 0.55 : 0.85}" stroke="var(--ink)" stroke-width="1.3"/>`;
    if (on) s += `<text x="${xx + w / 2}" y="${y + 20}" font-size="15" font-weight="700" text-anchor="middle" fill="var(--ink)">${i + 1}</text>`;
    s += `<path d="M${xx + 5} ${y + h - 22}h${w - 10}M${xx + 5} ${y + h - 13}h${w - 16}" stroke="var(--ink)" stroke-opacity=".4" stroke-width="2"/>`;
  }
  return s;
}
/** a labelled step box: lines array, tint c; ghost = dashed unused. returns svg */
export function stepBox(x, y, w, h, c, lines, { ghost = false, size = 13, tag = '' } = {}) {
  let s = `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${ghost ? 'var(--de-emphasis)' : col(c)}" fill-opacity="${ghost ? 0.35 : 0.34}" stroke="var(--ink)" stroke-width="1.4"${ghost ? ' stroke-dasharray="5 4"' : ''}/>`;
  if (!ghost) s += `<rect x="${x}" y="${y}" width="${w}" height="8" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`;
  const lh = size * 1.38;
  const startY = y + 8 + (h - 8 - lines.length * lh) / 2 + size * 0.95;
  s += TL(x + w / 2, startY, lines, { size, lh, a: 'middle', w: 600 });
  return s;
}
/** horizontal arrow */
export function arrowH(x1, x2, y) {
  return `<path d="M${x1} ${y}H${x2}" stroke="var(--ink)" stroke-width="1.5" marker-end="url(#arr)"/>`;
}
