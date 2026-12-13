// Plate: frontend states. Story angle (recommended of 3): "two rooms, seven passages - every way out of Composing
// leads back to Idle" (alternatives: "what each key does", "what the app sees").
// Composition: Big Object (a two-room cutaway hall joined by a lobby of passages = the state machine).
// Design language: cutaway.
import { doc, T, TL, wall, gear, typist, walker, pipeH, placard, frame, write, col } from './lib.mjs';
import { lab, cap2, sign, tw, slip, monitor, room } from './helpers-fork.mjs';

const W = 1920, H = 1080;

const S = {
  zh: {
    title: '前端状态机', tag: '剖面图 · 两个房间,七条通道',
    stand: ['只有空闲和组合中两个状态:', '组合结束的四种方式,都回到空闲。'],
    heroL: ['条转换,', '只有两个状态'],
    idle: '空闲', idleSub: '聚焦时不做任何事', comp: '组合中', compSub: '预编辑 + 候选(每页 5 个)',
    p1: ['字母键', 'COMPOSING'],
    p2: ['其他键', 'UNHANDLED · 按键交还应用'],
    p3: ['字母 / 退格 / 翻页 / 上下', 'COMPOSING'],
    p4: ['空格或数字选词', 'COMMITTED · 先上屏'],
    p5: ['Esc', 'CANCELLED · 不上屏'],
    p6: ['焦点离开 / 应用重置', 'PinyinReset(如有组合)'],
    p7: ['CAPABILITY_UNAVAILABLE', '组合丢失 · 按键交还应用'],
    s: [
      ['空闲 → 组合中', ['字母键进来,Gateway 返回', 'COMPOSING,开始组合。']],
      ['空闲里的其他键', ['没有组合时的空格、数字、翻页', '等键:UNHANDLED,交还应用。']],
      ['留在组合中', ['字母、退格、翻页、上下键,', '都返回 COMPOSING。']],
      ['选词上屏', ['空格或数字选词:COMMITTED,', '先上屏,再刷新。']],
      ['Esc 取消', ['Esc:CANCELLED,', '清空预编辑,不上屏。']],
      ['焦点离开 / 重置', ['组合清空,回到空闲;', '离开时会话也关闭。']],
      ['后端失败', ['CAPABILITY_UNAVAILABLE:', '组合丢失,按键交还应用。']],
    ],
    foot: '依据:docs/architecture.md 第 3 节 · frontends/core/README.md  ·  示意图',
  },
  en: {
    title: 'Frontend states', tag: 'CROSS-SECTION · TWO ROOMS, SEVEN PASSAGES',
    stand: ['Only two states: Idle and Composing.', 'Four different ways to finish all lead back to Idle.'],
    heroL: ['transitions,', 'two states'],
    idle: 'Idle', idleSub: 'does nothing on focus', comp: 'Composing', compSub: 'preedit + candidates (5 per page)',
    p1: ['letter key', 'COMPOSING'],
    p2: ['any other key', 'UNHANDLED · key handed back'],
    p3: ['letter / backspace / paging / up-down', 'COMPOSING'],
    p4: ['space or digit to select', 'COMMITTED · commit first'],
    p5: ['Esc', 'CANCELLED · nothing committed'],
    p6: ['focus leaves / app reset', 'PinyinReset (if composing)'],
    p7: ['CAPABILITY_UNAVAILABLE', 'composition lost · key handed back'],
    s: [
      ['Idle to Composing', ['A letter key arrives; the Gateway', 'answers COMPOSING.']],
      ['Other keys in Idle', ['Space, digits, paging keys with no', 'composition: UNHANDLED, handed back.']],
      ['Stay in Composing', ['Letters, backspace, paging, up/down', 'all return COMPOSING.']],
      ['Select and commit', ['Space or a digit selects: COMMITTED,', 'committed first, refreshed after.']],
      ['Esc cancels', ['Esc returns CANCELLED:', 'preedit cleared, nothing committed.']],
      ['Focus leaves / reset', ['The composition is cleared and the', 'state returns to Idle.']],
      ['Backend failure', ['CAPABILITY_UNAVAILABLE:', 'composition lost, key', 'handed back to the app.']],
    ],
    foot: 'Sources: docs/architecture.md section 3 · frontends/core/README.md  ·  Schematic',
  },
};

/** pipe with arrowhead; dir 'r' = points right (tip at x2), 'l' = points left (tip at x1) */
function passage(x1, x2, y, dir, c, th = 18) {
  const tip = dir === 'r'
    ? `<path d="M${x2 + 5} ${y - 14}L${x2 + 30} ${y}L${x2 + 5} ${y + 14}z" fill="${col(c)}" fill-opacity=".85" stroke="var(--ink)" stroke-width="1.4"/>`
    : `<path d="M${x1 - 5} ${y - 14}L${x1 - 30} ${y}L${x1 - 5} ${y + 14}z" fill="${col(c)}" fill-opacity=".85" stroke="var(--ink)" stroke-width="1.4"/>`;
  return pipeH(x1, x2, y, th, c) + tip;
}
/** looping arrow (self-transition) */
function loop(cx, cy, r, c) {
  return `<circle cx="${cx}" cy="${cy}" r="${r * 0.42}" fill="${col(c)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.3"/>` +
    `<path d="M${cx - r * 0.62} ${cy - r * 0.78} A${r} ${r} 0 1 0 ${cx + r * 0.62} ${cy - r * 0.78}" fill="none" stroke="var(--ink)" stroke-width="2.4" marker-end="url(#arr)"/>`;
}

function build(lang) {
  const t = S[lang];
  const o = [];
  o.push(frame(W, H, t.tag));

  // ---------- placard + hero ----------
  o.push(placard(64, 64, 820, 184));
  o.push(T(92, 128, t.title, { size: lang === 'zh' ? 54 : 46, cls: 'd' }));
  o.push(TL(92, 172, t.stand, { size: 19, lh: 27, c: 'muted' }));
  o.push(T(92, 232, 'PINSHUO-ORG / PINSHUO-MINI', { size: 12.5, w: 600, c: 'muted', ls: 2 }));
  o.push(`<line x1="610" y1="84" x2="610" y2="228" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(`<text x="680" y="212" font-size="168" class="d" text-anchor="middle" style="fill:var(--chart-1)">7</text>`);
  o.push(TL(742, 158, t.heroL, { size: 17, lh: 23, w: 700 }));

  // ---------- hall ----------
  const HY = 296, HH = 520, HB = HY + HH;
  o.push('<g data-hero>');
  o.push(`<rect x="64" y="${HY}" width="1792" height="${HH}" fill="url(#hatch)" stroke="var(--ink)" stroke-width="3"/>`);
  const IY = 302, IH = 496;
  o.push(room(76, IY, 484, IH, 2, 0.16));      // Idle
  o.push(room(580, IY, 560, IH, 3, 0.07));     // lobby
  o.push(room(1160, IY, 684, IH, 3, 0.2));     // Composing
  [[560, 20], [1140, 20]].forEach(([x, w]) => o.push(wall(x, IY, w, IH)));
  o.push(`<rect x="580" y="${IY}" width="560" height="22" fill="url(#ridge)"/>`);

  // ----- Idle room -----
  o.push(T(100, 362, t.idle, { size: 40, cls: 'd' }));
  o.push(T(100, 388, t.idleSub, { size: 15, c: 'muted' }));
  const fl = 780;
  o.push(`<rect x="124" y="${fl - 100}" width="240" height="10" fill="${col(3)}" fill-opacity=".55" stroke="var(--ink)" stroke-width="1.5"/><path d="M136 ${fl - 90}V${fl}M352 ${fl - 90}V${fl}" stroke="var(--ink)" stroke-width="3"/>`);
  o.push(monitor(210, 590, 120, 76, ''));
  o.push(typist(96, fl, 1.0));
  // loop 2
  o.push(loop(176, 480, 36, 2));
  o.push(sign(232, 450, tw(t.p2[0], 14, lang) + 22, t.p2[0], { size: 14, mono: false }));
  o.push(T(232, 490, t.p2[1], { size: 13, w: 600 }));
  o.push(lab('2', 120, 476, 2, 14));

  // ----- Composing room -----
  o.push(T(1184, 362, t.comp, { size: 40, cls: 'd' }));
  o.push(T(1184, 388, t.compSub, { size: 15, c: 'muted' }));
  o.push(`<rect x="1320" y="${fl - 100}" width="240" height="10" fill="${col(3)}" fill-opacity=".55" stroke="var(--ink)" stroke-width="1.5"/><path d="M1332 ${fl - 90}V${fl}M1548 ${fl - 90}V${fl}" stroke="var(--ink)" stroke-width="3"/>`);
  o.push(monitor(1406, 590, 120, 76, 'ni'));
  o.push(typist(1298, fl, 1.0));
  // candidate panel (5 rows)
  o.push(`<rect x="1580" y="560" width="190" height="156" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.5"/><rect x="1580" y="560" width="190" height="26" fill="${col(3)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(T(1592, 579, 'ni', { size: 14, w: 700, cls: 'mono' }));
  for (let i = 0; i < 5; i++) {
    const y = 598 + i * 23;
    o.push(`<circle cx="1598" cy="${y + 6}" r="8" fill="${i === 0 ? col(1) : 'var(--surface-2)'}" fill-opacity="${i === 0 ? 0.6 : 1}" stroke="var(--ink)" stroke-width="1"/>${T(1598, y + 10.5, String(i + 1), { size: 12, w: 700, a: 'middle' })}<path d="M1616 ${y + 6}h${96 - (i % 3) * 14}" stroke="var(--ink-muted)" stroke-width="2.4" stroke-opacity=".55"/>`);
  }
  // loop 3
  o.push(loop(1252, 480, 36, 2));
  o.push(sign(1308, 450, tw(t.p3[0], 14, lang) + 22, t.p3[0], { size: 14, mono: false }));
  o.push(T(1308, 490, t.p3[1], { size: 13, w: 600, cls: 'mono' }));
  o.push(lab('3', 1204, 476, 2, 14));

  // ----- lobby: passages -----
  const pys = [{ y: 420, dir: 'r', c: 4, p: t.p1, n: '1', nc: 4 },
    { y: 530, dir: 'l', c: 1, p: t.p4, n: '4', nc: 1 },
    { y: 610, dir: 'l', c: 1, p: t.p5, n: '5', nc: 1 },
    { y: 690, dir: 'l', c: 1, p: t.p6, n: '6', nc: 1 },
    { y: 770, dir: 'l', c: 1, p: t.p7, n: '7', nc: 1 }];
  pys.forEach((q) => {
    o.push(passage(520, 1200, q.y, q.dir, q.c));
    const sw = tw(q.p[0], 13.5, lang) + 22;
    const mono = /^[A-Za-z_ ]+$/.test(q.p[0]) && q.p[0] !== 'Esc' ? true : q.p[0] === 'Esc';
    const sz = mono ? 13 : 14;
    const ww = mono ? Math.ceil(q.p[0].length * 7.9) + 20 : sw;
    o.push(sign(628, q.y - 36, ww, q.p[0], { size: sz, mono }));
    o.push(T(628 + ww + 12, q.y - 20, q.p[1], { size: 13.5, w: 600, cls: /^[A-Z]+$/.test(q.p[1]) ? 'mono' : '' }));
    o.push(lab(q.n, 606, q.y - 25, q.nc, 14));
  });
  // lobby props
  o.push(`<path d="M860 324V352" stroke="var(--ink)" stroke-width="1.2"/><path d="M846 372L860 352L874 372Z" fill="${col(3)}" fill-opacity=".6" stroke="var(--ink)" stroke-width="1.2"/>`);
  o.push(walker(1040, 412, 0.85, 5));
  o.push('</g>');
  o.push(`<rect x="64" y="${HB}" width="1792" height="20" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1.5"/>`);

  // ---------- caption strip ----------
  o.push(`<path d="M64 896H1856" stroke="var(--ink)" stroke-width="1"/>`);
  const cc = [4, 2, 2, 1, 1, 1, 1];
  const cw = 257;
  t.s.forEach((c, i) => o.push(cap2(64 + i * cw, 920, String(i + 1), cc[i], c[0], c[1], { size: 14, lh: 20, leadSize: 15, r: 14 })));
  o.push(T(64, 1056, t.foot, { size: 12.5, c: 'muted' }));

  return doc({ title: t.title, lang, W, H, body: o.join('\n'), comment: 'Composition: Big Object (two-room cutaway; lobby passages = transitions). Angle: two rooms, seven passages, every exit leads back to Idle. Design: cutaway.' });
}

for (const lang of ['zh', 'en']) write(`out/mini-states.${lang}.html`, build(lang));
console.log('built mini-states');
