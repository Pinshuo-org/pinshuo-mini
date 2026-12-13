// Extra drawing helpers used by mini-overview, mini-install-flow, mini-cover.
import { T, R, col, gear } from './lib.mjs';

/** station icons, centered on (x,y). */
export const icons = {
  session: (x, y) => `<circle cx="${x}" cy="${y}" r="10" fill="${col(1)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.3"/><path d="M${x + 10} ${y}H${x + 24}M${x + 19} ${y}V${y + 7}" stroke="var(--ink)" stroke-width="1.5" fill="none"/>`,
  paging: (x, y) => [0, 1, 2, 3, 4].map((i) => `<rect x="${x - 20 + i * 8}" y="${y - 12}" width="7" height="24" fill="${i === 0 ? col(1) : 'var(--surface-2)'}" fill-opacity="${i === 0 ? 0.6 : 0.9}" stroke="var(--ink)" stroke-width="1"/>`).join(''),
  select: (x, y) => `<rect x="${x - 18}" y="${y - 12}" width="36" height="8" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1"/><rect x="${x - 18}" y="${y - 2}" width="36" height="8" fill="${col(4)}" fill-opacity=".6" stroke="var(--ink)" stroke-width="1"/><rect x="${x - 18}" y="${y + 8}" width="36" height="8" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1"/>`,
  health: (x, y) => `<path d="M${x - 18} ${y}H${x - 8}L${x - 3} ${y - 11}L${x + 4} ${y + 11}L${x + 9} ${y}H${x + 20}" fill="none" stroke="${col(1)}" stroke-width="2.4" stroke-linejoin="round"/>`,
  fuse: (x, y) => `<rect x="${x - 10}" y="${y - 7}" width="20" height="14" fill="${col(3)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.3"/><path d="M${x - 10} ${y}H${x - 18}M${x + 10} ${y}H${x + 18}" stroke="var(--ink)" stroke-width="1.5"/><path d="M${x - 3} ${y - 5}L${x + 3} ${y + 5}" stroke="var(--ink)" stroke-width="1.3"/>`,
};

/** small IM-framework cabin with candidate window. (x,y)=top-left, w x h */
export function cabin(x, y, w, h, name, c = 2, size = 16) {
  const cw = Math.min(46, w * 0.34);
  return `${R(x, y, w, h, { c, op: 0.4 })}<rect x="${x}" y="${y}" width="${w}" height="8" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>
${T(x + 10, y + h / 2 + 8, name, { size, w: 700 })}
<rect x="${x + w - cw - 8}" y="${y + 16}" width="${cw}" height="${h - 24}" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>
<rect x="${x + w - cw - 8}" y="${y + 16}" width="${cw}" height="10" fill="${col(2)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1"/>
<path d="M${x + w - cw - 2} ${y + 36}h${cw * 0.5}M${x + w - cw - 2} ${y + 44}h${cw * 0.7}" stroke="var(--ink-muted)" stroke-width="2" stroke-opacity=".6"/>`;
}

/** cartridge (swappable backend). (cx, y) = top center, width w */
export function cartridge(cx, y, w, h, label, sub, size = 26) {
  const x = cx - w / 2;
  let s = R(x, y + 16, w, h - 16, { c: 3, op: 0.5 }) + R(x, y, w, 16, { c: 3, op: 0.8 });
  for (let i = 0; i < 7; i++) s += `<rect x="${x + 16 + i * ((w - 32) / 7)}" y="${y + h - 8}" width="9" height="8" fill="var(--ink)" fill-opacity=".55"/>`;
  s += T(cx, y + 16 + (h - 16) / 2 + 4, label, { size, cls: 'd', a: 'middle' });
  if (sub) s += T(cx, y + h - 14, sub, { size: 12.5, a: 'middle', cls: 'mono' });
  return s;
}

/** data cylinder (x,y = top-left of body) */
export function cyl(x, y, w, h, c, lab, sub, lsize = 14) {
  return `<ellipse cx="${x + w / 2}" cy="${y + h}" rx="${w / 2}" ry="12" fill="${col(c)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.5"/>
<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${col(c)}" fill-opacity=".38" stroke="none"/>
<path d="M${x} ${y}V${y + h}M${x + w} ${y}V${y + h}" stroke="var(--ink)" stroke-width="1.5"/>
<ellipse cx="${x + w / 2}" cy="${y}" rx="${w / 2}" ry="12" fill="${col(c)}" fill-opacity=".62" stroke="var(--ink)" stroke-width="1.5"/>
${T(x + w / 2, y + 34, lab, { size: lsize, w: 700, a: 'middle' })}${sub ? T(x + w / 2, y + 52, sub, { size: 12.5, a: 'middle' }) : ''}`;
}

/** shipping-container box (side view). (x,y) top-left */
export function container(x, y, w, h, c, label, size = 15) {
  let s = `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${col(c)}" fill-opacity=".45" stroke="var(--ink)" stroke-width="1.6"/>`;
  s += `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="url(#ridge)"/>`;
  s += `<rect x="${x}" y="${y}" width="${w}" height="8" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`;
  s += `<rect x="${x + 6}" y="${y + h / 2 - 12}" width="${w - 12}" height="26" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>`;
  s += T(x + w / 2, y + h / 2 + 6, label, { size, w: 700, a: 'middle' });
  return s;
}

/** clock face with hands (x,y center) */
export function clock(x, y, r = 22) {
  return `<circle cx="${x}" cy="${y}" r="${r}" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.6"/>
<path d="M${x} ${y - r * 0.7}V${y}L${x + r * 0.5} ${y + r * 0.3}" fill="none" stroke="var(--ink)" stroke-width="1.8" stroke-linecap="round"/>
${[0, 90, 180, 270].map((a) => `<path d="M${x + Math.cos((a * Math.PI) / 180) * (r - 1)} ${y + Math.sin((a * Math.PI) / 180) * (r - 1)}L${x + Math.cos((a * Math.PI) / 180) * (r - 5)} ${y + Math.sin((a * Math.PI) / 180) * (r - 5)}" stroke="var(--ink)" stroke-width="1.4"/>`).join('')}`;
}

/** refresh arrow icon (x,y center) */
export function refresh(x, y, r = 16) {
  return `<path d="M${x - r} ${y}A${r} ${r} 0 1 1 ${x - r * 0.3} ${y + r * 0.95}" fill="none" stroke="var(--ink)" stroke-width="2.4"/><path d="M${x - r * 0.3} ${y + r * 0.95}l-9 -1l5 -8z" fill="var(--ink)" stroke="var(--ink)" stroke-width="1.2" stroke-linejoin="round"/>`;
}

/** vertical down-pipe through a slab: x center, y1..y2 */
export function pipeV(x, y1, y2, c = 2, th = 18) {
  return `<g><rect x="${x - th / 2}" y="${y1}" width="${th}" height="${y2 - y1}" fill="${col(c)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.4"/>
<line x1="${x - th / 2 + 4}" y1="${y1}" x2="${x - th / 2 + 4}" y2="${y2}" stroke="#fff" stroke-opacity=".35" stroke-width="2"/>
<rect x="${x - th / 2 - 4}" y="${y1 - 3}" width="${th + 8}" height="7" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1.2"/>
<rect x="${x - th / 2 - 4}" y="${y2 - 4}" width="${th + 8}" height="7" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1.2"/></g>`;
}

export { gear };
