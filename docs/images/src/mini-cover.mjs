// Plate: mini-cover (share / cover image). Story angle (recommended): "the shortest path: pinyin only, one engine, frontend -> Gateway -> backend".
// Composition: Big Object (a compact three-room cross-section, the Wanxiang cartridge pulled out above the backend room). Design language: cutaway.
import { doc, T, TL, R, wall, callout, leader, gear, typist, pipeH, placard, frame, caption, write, col } from './lib.mjs';
import { icons, cabin, cartridge, cyl } from './helpers-overview.mjs';

const W = 1200, H = 630;

const S = {
  zh: {
    title: '拼说mini', tagline: '只做拼音的输入法', sub: 'IBus · fcitx5 · TSF · 万象拼音',
    rooms: ['前端', 'Gateway', '万象后端'], cart: '万象', cartTag: '默认引擎', data: '方案数据',
    caps: [['前端', '装在系统里的输入法'], ['Gateway', '会话、翻页、选词、健康检查、超时降级'], ['万象后端', '后台容器里的万象拼音,只接这一个']],
  },
  en: {
    title: 'Pinshuo mini', tagline: 'A pinyin-only input method', sub: 'IBus · fcitx5 · TSF · Wanxiang',
    rooms: ['Frontend', 'Gateway', 'Wanxiang backend'], cart: 'Wanxiang', cartTag: 'default engine', data: 'schema data',
    caps: [['Frontend', 'The input method on your system'], ['Gateway', 'Sessions, paging, health checks, fallback'], ['Wanxiang backend', 'One engine, in a container']],
  },
};

function build(lang) {
  const t = S[lang];
  const o = [];
  o.push(frame(W, H, ''));

  // placard
  o.push(placard(40, 40, 600, 190));
  o.push(T(68, 124, t.title, { size: lang === 'zh' ? 78 : 64, cls: 'd' }));
  o.push(T(68, 166, t.tagline, { size: 23, w: 700 }));
  o.push(T(68, 200, t.sub, { size: 15.5, c: 'muted' }));

  // exploded cartridge
  const cx = 1000;
  o.push(T(cx, 66, t.cartTag, { size: 15, w: 700, a: 'middle' }));
  o.push(cartridge(cx, 78, 164, 72, t.cart, '', lang === 'zh' ? 26 : 22));
  o.push(`<path d="M${cx} 160V318" stroke="var(--ink)" stroke-width="1.2" stroke-dasharray="6 5" marker-end="url(#arr)"/>`);

  // hall
  const HY = 270, HH = 230, IY = HY + 12, IH = HH - 24, floor = HY + HH - 12;
  o.push('<g data-hero>');
  o.push(`<rect x="40" y="${HY}" width="1120" height="${HH}" fill="url(#hatch)" stroke="var(--ink)" stroke-width="3"/>`);
  const rooms = [{ x: 52, w: 414, c: 4 }, { x: 476, w: 274, c: 3 }, { x: 760, w: 388, c: 1 }];
  rooms.forEach((r) => {
    o.push(`<rect x="${r.x}" y="${IY}" width="${r.w}" height="${IH}" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.5"/>`);
    o.push(`<rect x="${r.x}" y="${IY}" width="${r.w}" height="${IH}" fill="${col(r.c)}" fill-opacity=".16"/>`);
    o.push(`<path d="M${r.x} ${floor}H${r.x + r.w}" stroke="var(--ink)" stroke-width="2"/>`);
  });
  o.push(`<rect x="476" y="${IY}" width="672" height="18" fill="url(#ridge)"/>`);
  rooms.forEach((r, i) => o.push(T(r.x + 44, IY + 34, t.rooms[i], { size: lang === 'zh' ? 24 : 22, cls: 'd' })));

  // room 1: frontend
  ['IBus', 'fcitx5', 'TSF'].forEach((n, i) => o.push(cabin(62 + i * 132, 326, 124, 62, n, 4, 16)));
  o.push(typist(92, floor, 0.6));
  o.push(R(132, 438, 120, 26, { c: 'surface', op: 1 }));
  o.push(T(142, 457, 'ni', { size: 14, w: 700, cls: 'mono' }));
  o.push(`<rect x="162" y="444" width="1.8" height="14" fill="var(--ink)"/>`);
  // room 2: gateway
  [icons.session, icons.health, icons.fuse].forEach((f, i) => {
    const x = 524 + i * 80;
    o.push(`<rect x="${x - 32}" y="328" width="68" height="46" fill="var(--bg)" fill-opacity=".75" stroke="var(--ink)" stroke-width="1"/>`);
    o.push(f(x + 2, 351));
  });
  for (let i = 0; i < 5; i++) {
    const x = 502 + i * 36;
    o.push(`<rect x="${x}" y="394" width="30" height="62" fill="${i === 0 ? col(1) : 'var(--surface-2)'}" fill-opacity="${i === 0 ? 0.55 : 0.85}" stroke="var(--ink)" stroke-width="1.3"/>`);
    o.push(T(x + 15, 418, String(i + 1), { size: 15, w: 700, a: 'middle' }));
    o.push(`<path d="M${x + 6} 432h18M${x + 6} 442h14" stroke="var(--ink-muted)" stroke-width="2" stroke-opacity=".5"/>`);
  }
  // room 3: backend
  o.push(`<rect x="${cx - 82}" y="326" width="164" height="62" fill="${col(3)}" fill-opacity=".10" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="6 4"/>`);
  o.push(gear(840, 436, 34, 12, 3));
  o.push(gear(898, 412, 19, 8, 1));
  o.push(gear(902, 462, 13, 7, 2));
  o.push(cyl(1020, 404, 110, 52, 5, t.data, '', 13));
  // sockets
  o.push(pipeH(252, 492, 478, 14, 2));
  o.push(pipeH(740, 800, 478, 14, 2));
  [466, 750].forEach((x) => o.push(wall(x, HY, x === 466 ? 10 : 10, HH)));
  o.push('</g>');
  o.push(`<rect x="40" y="${HY + HH}" width="1120" height="16" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1.5"/>`);

  // callouts + captions
  [4, 3, 1].forEach((c, i) => {
    o.push(callout(i + 1, rooms[i].x + 20, IY + 25, c));
    o.push(caption(52 + i * 368, 524, i + 1, c, t.caps[i][0], [t.caps[i][1]], { size: 14.5, lh: 20 }));
  });

  return doc({ title: t.title, lang, W, H, body: o.join('\n'), comment: 'Story: the shortest path. Composition: Big Object (three-room cutaway). Design language: cutaway.' });
}

for (const lang of ['zh', 'en']) write(`out/mini-cover.${lang}.html`, build(lang));
console.log('built mini-cover');
