// Plate: reset vs. leave. Story angle (recommended of 3): "two ways out - one keeps the session, one closes it,
// and the order of operations is the whole story" (alternatives: "what gets cleared", "who calls whom").
// Composition: Big Object (a two-lane cutaway hall). Design language: cutaway.
import { doc, T, TL, R, wall, gear, typist, walker, pipeH, placard, frame, write, col } from './lib.mjs';
import { lab, cap2, sign, tw, slip, ticket, padlock, resetIcon, monitor, room } from './helpers-fork.mjs';

const W = 1920, H = 1080;

const S = {
  zh: {
    title: '重置与离开', tag: '剖面图 · 收尾的顺序',
    stand: ['应用重置输入框,会话保留;', '焦点离开,先清组合再关会话。'],
    heroL: ['种收尾:', '保留会话', '或关闭会话'],
    laneA: 'A · 应用重置输入框(会话保留)', laneB: 'B · 焦点离开 / 切换输入法 / 销毁(会话关闭)',
    fe: '前端核心控制器', gw: 'Gateway', be: '万象后端',
    chips: ['焦点离开', '切换输入法', '销毁'],
    table: '会话表', tableB: '会话表(本会话已移出)',
    ifc: '如有组合', pre: '预编辑',
    cleared: '组合清空', hold: '后端占用', release: '释放占用', bin: '移出',
    s: {
      a1: ['应用重置输入框', ['前端发 PinyinReset,', '只在有组合时才发。']],
      a2: ['Gateway 转给后端', ['后端收到 PinyinReset,', '组合清空。']],
      a3: ['会话保留', ['不发 CloseSession,', '会话留在会话表里。']],
      b1: ['离开 / 切换 / 销毁', ['同样先发 PinyinReset,', '同样只在有组合时。']],
      b2: ['Gateway 转给后端', ['PinyinReset 送到', '万象后端。']],
      b3: ['前端发 CloseSession', ['再通知 Gateway,', '会话到此结束。']],
      b4: ['先移出,再释放', ['Gateway 先把会话从会话表', '移出,再释放后端占用。']],
    },
    foot: '依据:docs/architecture.md 2.3 · protocol/ · gateway/src/frontend/pinyin.rs  ·  示意图',
  },
  en: {
    title: 'Reset, or leave', tag: 'CROSS-SECTION · ORDER OF CLEAN-UP',
    stand: ['An app reset keeps the session;', 'leaving clears the composition, then closes it.'],
    heroL: ['ways out:', 'keep it or', 'close it'],
    laneA: 'A · The app resets the text box (session kept)', laneB: 'B · Focus leaves, IME switches or the app is destroyed (session closed)',
    fe: 'Frontend core controller', gw: 'Gateway', be: 'Wanxiang backend',
    chips: ['focus leaves', 'IME switch', 'destroy'],
    table: 'session table', tableB: 'session table (this one removed)',
    ifc: 'if composing', pre: 'preedit',
    cleared: 'composition cleared', hold: 'backend hold', release: 'release hold', bin: 'removed',
    s: {
      a1: ['App resets the box', ['The frontend sends PinyinReset,', 'only if there is a composition.']],
      a2: ['Gateway passes it on', ['The backend gets PinyinReset', 'and clears the composition.']],
      a3: ['Session kept', ['No CloseSession is sent; the', 'session stays in the table.']],
      b1: ['Leave / switch / destroy', ['PinyinReset goes first,', 'again only if composing.']],
      b2: ['Gateway passes it on', ['PinyinReset reaches the', 'Wanxiang backend.']],
      b3: ['Frontend sends CloseSession', ['It tells the Gateway the', 'session is over.']],
      b4: ['Remove, then release', ['The Gateway drops the session from', 'the table, then frees the backend.']],
    },
    foot: 'Sources: docs/architecture.md 2.3 · protocol/ · gateway/src/frontend/pinyin.rs  ·  Schematic',
  },
};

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
  o.push(`<text x="680" y="212" font-size="168" class="d" text-anchor="middle" style="fill:var(--chart-1)">2</text>`);
  o.push(TL(742, 146, t.heroL, { size: 17, lh: 23, w: 700 }));

  // ---------- hall ----------
  const HY = 296, HH = 520, HB = HY + HH;
  o.push('<g data-hero>');
  o.push(`<rect x="64" y="${HY}" width="1792" height="${HH}" fill="url(#hatch)" stroke="var(--ink)" stroke-width="3"/>`);
  // lane geometry
  const lanes = [
    { y: 302, hh: 34, ry: 336, rh: 208, c: 2, label: t.laneA, k: 'A', floor: 534 },
    { y: 564, hh: 34, ry: 598, rh: 200, c: 5, label: t.laneB, k: 'B', floor: 788 },
  ];
  const cols = [{ x: 76, w: 484 }, { x: 580, w: 660 }, { x: 1260, w: 584 }];
  lanes.forEach((L) => {
    // lane header ribbon
    o.push(`<rect x="76" y="${L.y}" width="1768" height="${L.hh}" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.5"/>`);
    o.push(`<rect x="76" y="${L.y}" width="1768" height="${L.hh}" fill="${col(L.c)}" fill-opacity=".34"/>`);
    o.push(T(92, L.y + 23, L.label, { size: 18, w: 700 }));
    cols.forEach((cl, i) => o.push(room(cl.x, L.ry, cl.w, L.rh, [4, 3, 1][i], 0.14)));
  });
  // lane divider wall
  o.push(wall(76, 544, 1768, 20));
  // vertical walls between rooms, both lanes
  lanes.forEach((L) => [[560, 20], [1240, 20]].forEach(([x, w]) => o.push(wall(x, L.ry, w, L.rh))));

  // ======= Lane A =======
  const A = lanes[0], B = lanes[1];
  // front room A
  o.push(T(92, 364, t.fe, { size: 19, w: 800, cls: 'd' }));
  o.push(`<rect x="96" y="${A.floor - 52}" width="250" height="10" fill="${col(3)}" fill-opacity=".55" stroke="var(--ink)" stroke-width="1.5"/><path d="M108 ${A.floor - 42}V${A.floor}M334 ${A.floor - 42}V${A.floor}" stroke="var(--ink)" stroke-width="3"/>`);
  o.push(monitor(196, 380, 118, 84, 'ni'));
  o.push(resetIcon(322, 392, 11, 1));
  o.push(typist(124, A.floor, 0.9));
  // preedit tray
  o.push(`<rect x="372" y="460" width="104" height="44" fill="${col(3)}" fill-opacity=".35" stroke="var(--ink)" stroke-width="1.4"/>`);
  o.push(slip(388, 450, 56, 26, 'ni'));
  o.push(T(424, 524, t.pre + ' (' + t.ifc + ')', { size: 13, w: 600, a: 'middle' }));
  // pipe A1
  const pa = 440;
  o.push(pipeH(486, 650, pa, 22, 2));
  // gateway room A
  o.push(T(596, 364, t.gw, { size: 22, w: 800, cls: 'd' }));
  o.push(T(700, 400, t.table, { size: 15, w: 700 }));
  for (let i = 0; i < 4; i++) {
    const x = 700 + i * 84;
    o.push(`<rect x="${x}" y="412" width="70" height="84" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.4"/><rect x="${x}" y="412" width="70" height="8" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
    if (i === 1) o.push(ticket(x + 12, 428, 4, true));
    else o.push(`<path d="M${x + 14} 440h42M${x + 14} 452h30" stroke="var(--ink-muted)" stroke-width="2" stroke-opacity=".3" stroke-dasharray="3 4"/>`);
  }
  o.push(`<rect x="700" y="496" width="322" height="8" fill="${col(3)}" fill-opacity=".6" stroke="var(--ink)" stroke-width="1.2"/>`);
  o.push(walker(1100, A.floor, 1.0, 2));
  // pipe A2
  o.push(pipeH(1166, 1330, pa, 22, 2));
  // backend room A
  o.push(T(1276, 364, t.be, { size: 22, w: 800, cls: 'd' }));
  o.push(`<rect x="1350" y="460" width="120" height="44" fill="${col(3)}" fill-opacity=".35" stroke="var(--ink)" stroke-width="1.4"/>`);
  o.push(slip(1382, 450, 56, 26, 'ni', { struck: true }));
  o.push(T(1410, 524, t.cleared, { size: 13, w: 600, a: 'middle' }));
  o.push(gear(1640, 450, 38, 11, 3));
  o.push(gear(1708, 410, 22, 8, 1));
  o.push(gear(1700, 492, 18, 8, 2));
  // signs + labels A
  o.push(sign(526, 396, 118, 'PinyinReset'));
  o.push(sign(1198, 396, 118, 'PinyinReset'));
    o.push(lab('A1', 506, 407, 2));
  o.push(lab('A2', 1178, 407, 2));
  o.push(lab('A3', 788, 420, 2));

  // ======= Lane B =======
  o.push(T(92, 626, t.fe, { size: 19, w: 800, cls: 'd' }));
  // chips
  let cx = 92;
  const chipY = 636;
  t.chips.forEach((c) => {
    const w = tw(c, 14, lang) + 22;
    o.push(`<rect x="${cx}" y="${chipY}" width="${w}" height="24" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.2"/>`);
    o.push(T(cx + w / 2, chipY + 17, c, { size: 14, w: 600, a: 'middle' }));
    cx += w + 10;
  });
  // dark monitor + walker leaving
  o.push(`<rect x="96" y="${B.floor - 52}" width="190" height="10" fill="${col(3)}" fill-opacity=".55" stroke="var(--ink)" stroke-width="1.5"/><path d="M108 ${B.floor - 42}V${B.floor}M274 ${B.floor - 42}V${B.floor}" stroke="var(--ink)" stroke-width="3"/>`);
  o.push(monitor(150, 686, 100, 62, '', { dark: true }));
  o.push(walker(336, B.floor, 1.05, 1));
  o.push(`<path d="M364 ${B.floor - 40}H400" stroke="var(--ink)" stroke-width="1.3" stroke-dasharray="4 4" marker-end="url(#arr)"/>`);
  // pipes B1 / B3
  const pb1 = 694, pb3 = 756;
  o.push(pipeH(420, 650, pb1, 22, 2));
  o.push(pipeH(420, 650, pb3, 22, 3));
  // gateway room B
  o.push(T(596, 626, t.gw, { size: 22, w: 800, cls: 'd' }));
  o.push(T(700, 660, t.tableB, { size: 15, w: 700 }));
  for (let i = 0; i < 4; i++) {
    const x = 700 + i * 84;
    o.push(`<rect x="${x}" y="672" width="70" height="84" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.4"${i === 1 ? ' stroke-dasharray="5 4"' : ''}/><rect x="${x}" y="672" width="70" height="8" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
    if (i !== 1) o.push(`<path d="M${x + 14} 700h42M${x + 14} 712h30" stroke="var(--ink-muted)" stroke-width="2" stroke-opacity=".3" stroke-dasharray="3 4"/>`);
  }
  o.push(`<rect x="700" y="756" width="322" height="8" fill="${col(3)}" fill-opacity=".6" stroke="var(--ink)" stroke-width="1.2"/>`);
  // ticket pulled out and dropped into bin
  o.push(`<path d="M784 700V732" stroke="var(--ink)" stroke-width="1.2" stroke-dasharray="4 3" marker-end="url(#arr)" transform="translate(0 0)"/>`);
  o.push(`<rect x="1040" y="716" width="96" height="50" fill="${col(3)}" fill-opacity=".35" stroke="var(--ink)" stroke-width="1.4"/>`);
  o.push(ticket(1064, 690, 1, false));
  o.push(T(1088, 784, t.bin, { size: 13, w: 600, a: 'middle' }));
  o.push(`<path d="M1010 716H1040" stroke="var(--ink)" stroke-width="1.2" stroke-dasharray="4 3" marker-end="url(#arr)"/>`);
    // pipe B2 (GW -> BE) and release link
  o.push(pipeH(1166, 1330, pb1, 22, 2));
  o.push(`<path d="M1186 ${pb3}H1316" stroke="var(--ink)" stroke-width="2" stroke-dasharray="7 5" marker-end="url(#arr)"/>`);
  // backend room B
  o.push(T(1276, 626, t.be, { size: 22, w: 800, cls: 'd' }));
  o.push(`<rect x="1350" y="718" width="120" height="44" fill="${col(3)}" fill-opacity=".35" stroke="var(--ink)" stroke-width="1.4"/>`);
  o.push(T(1410, 786, t.cleared, { size: 13, w: 600, a: 'middle' }));
  o.push(slip(1382, 690, 56, 26, 'ni', { struck: true }));
  o.push(`<path d="M1520 756V732" stroke="var(--ink)" stroke-width="2"/>`);
  o.push(`<rect x="1500" y="716" width="60" height="16" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1.3"/>`);
  o.push(padlock(1523, 690, true));
  o.push(T(1590, 706, t.hold, { size: 14, w: 700 }));
  o.push(gear(1720, 700, 34, 10, 3));
  o.push(gear(1782, 664, 18, 8, 1));
  // signs + labels B
  o.push(sign(526, 662, 118, 'PinyinReset'));
  o.push(sign(520, 724, 124, 'CloseSession'));
  o.push(sign(1198, 662, 118, 'PinyinReset'));
  o.push(`<rect x="1178" y="${pb3 - 34}" width="${tw(t.release, 14, lang) + 20}" height="22" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>${T(1178 + (tw(t.release, 14, lang) + 20) / 2, pb3 - 18, t.release, { size: 14, w: 700, a: 'middle' })}`);
    o.push(lab('B1', 506, 673, 5));
  o.push(lab('B2', 1178, 673, 5));
  o.push(lab('B3', 500, 735, 5));
  o.push(lab('B4', 1056, 700, 5));
  o.push('</g>');

  // ground
  o.push(`<rect x="64" y="${HB}" width="1792" height="20" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1.5"/>`);

  // ---------- caption strip (7 columns) ----------
  o.push(`<path d="M64 896H1856" stroke="var(--ink)" stroke-width="1"/>`);
  const caps = [['A1', 2, t.s.a1], ['A2', 2, t.s.a2], ['A3', 2, t.s.a3], ['B1', 5, t.s.b1], ['B2', 5, t.s.b2], ['B3', 5, t.s.b3], ['B4', 5, t.s.b4]];
  const cw = 257;
  caps.forEach((c, i) => o.push(cap2(64 + i * cw, 920, c[0], c[1], c[2][0], c[2][1], { size: 14, lh: 20, leadSize: 15, r: 14 })));
  o.push(`<path d="M${64 + 3 * cw - 10} 912V1030" stroke="var(--ink)" stroke-width="1" stroke-dasharray="4 4"/>`);
  o.push(T(64, 1056, t.foot, { size: 12.5, c: 'muted' }));

  return doc({ title: t.title, lang, W, H, body: o.join('\n'), comment: 'Composition: Big Object (two-lane cutaway hall). Angle: two ways out, the order is the story. Design: cutaway.' });
}

for (const lang of ['zh', 'en']) write(`out/mini-reset.${lang}.html`, build(lang));
console.log('built mini-reset');
