// Plate: backend failure, degrade and recover. Story angle (recommended of 3): "the pipe breaks, typing never hangs -
// break -> degrade -> repair" (alternatives: "what the user sees", "what the Gateway remembers").
// Composition: Big Object (one three-act cutaway hall; the Gateway-backend pipe is whole, broken, then repaired).
// Design language: cutaway.
import { doc, T, TL, wall, gear, typist, walker, placard, frame, write, col } from './lib.mjs';
import { lab, cap2, sign, tw, slip, monitor, room, pipeV } from './helpers-fork.mjs';

const W = 1920, H = 1080;

const S = {
  zh: {
    title: '后端掉线,打字不卡', tag: '剖面图 · 断开、降级、恢复',
    stand: ['后端断开或超时,Gateway 先降级,', '恢复后再告诉前端旧组合已丢。'],
    heroUnit: 'ms', heroL: ['请求超时:', '拼音能力变为不可用'],
    acts: ['组合中 · 正常', '后端失败 · 降级', '恢复'],
    lanes: ['前端', 'Gateway', '后端'],
    pre: '预编辑', save: '保存组合', clearPre: '清空预编辑', returnKey: '按键交还应用', clearOld: '清空旧预编辑',
    okLamp: '拼音:可用', badLamp: '拼音:不可用',
    discard: '组合被丢弃', pending: '记下「待告知」',
    open: ['OpenSession 同样报错:', '不开会话,前端稍后重试'],
    broken: '连接断开 / 请求超时 500 ms', backOff: '退避重连 + GetHealth',
    down: '后端不可用', up: '后端恢复',
    probe: ['进入会话时如有组合:', '先做一次 GetHealth,比较', '连接代数;重建按丢失处理。'],
    s: [
      ['组合中', ['前端把按键交给 Gateway,', 'Gateway 保存组合 ni。']],
      ['断开或超时', ['请求超时 500 ms:拼音不可用,', '丢弃组合,记下「待告知」。']],
      ['报错,按键交还', ['返回 CAPABILITY_UNAVAILABLE;', '前端清空预编辑,交还按键。']],
      ['退避重连', ['Gateway 重连并 GetHealth,', '直到能力重新可用。']],
      ['恢复后第一个键', ['字母键 PinyinKey 走通,', '后端返回 COMPOSING。']],
      ['只带一次的标记', ['首个成功响应带一次', 'composition_lost = true,', '前端据此清旧预编辑。']],
      ['重启快于检查', ['进入会话有组合时,先探测', '一次 GetHealth,比较连接', '代数。']],
    ],
    foot: '依据:docs/architecture.md 2.4 · protocol/ · gateway/src/route.rs  ·  示意图',
  },
  en: {
    title: 'When the backend drops', tag: 'CROSS-SECTION · BREAK, DEGRADE, RECOVER',
    stand: ['When the backend drops, the Gateway degrades first,', 'then tells the frontend the old composition is gone.'],
    heroUnit: 'ms', heroL: ['request timeout:', 'pinyin becomes', 'unavailable'],
    acts: ['Composing · normal', 'Backend fails · degraded', 'Recovered'],
    lanes: ['Frontend', 'Gateway', 'Backend'],
    pre: 'preedit', save: 'kept composition', clearPre: 'preedit cleared', returnKey: 'key handed back to the app', clearOld: 'old preedit cleared',
    okLamp: 'pinyin: available', badLamp: 'pinyin: unavailable',
    discard: 'composition dropped', pending: 'note "to be told"',
    open: ['OpenSession fails the same way:', 'no session opens; retry later'],
    broken: 'connection lost / request timeout 500 ms', backOff: 'backoff reconnect + GetHealth',
    down: 'backend unavailable', up: 'backend back',
    probe: ['With a composition on entry:', 'one GetHealth probe; compare', 'connection generation. A rebuild', 'counts as composition lost.'],
    s: [
      ['Composing', ['The frontend hands keys to the', 'Gateway, which keeps composition ni.']],
      ['Drop or timeout', ['500 ms timeout: pinyin unavailable,', 'composition dropped, note kept.']],
      ['Error, key handed back', ['CAPABILITY_UNAVAILABLE returns;', 'the frontend clears and hands back.']],
      ['Backoff reconnect', ['The Gateway reconnects and runs', 'GetHealth until pinyin is back.']],
      ['First key after recovery', ['A letter PinyinKey goes through;', 'the backend returns COMPOSING.']],
      ['The one-time flag', ['The first good reply carries', 'composition_lost = true.']],
      ['Restart beats the check', ['With a composition: one', 'GetHealth probe compares', 'connection generation.']],
    ],
    foot: 'Sources: docs/architecture.md 2.4 · protocol/ · gateway/src/route.rs  ·  Schematic',
  },
};

const lamp = (x, y, c) => `<circle cx="${x}" cy="${y}" r="9" fill="${col(c)}" stroke="var(--ink)" stroke-width="1.4"/><circle cx="${x - 3}" cy="${y - 3}" r="2.5" fill="#fff" fill-opacity=".6"/>`;
const deadGear = (x, y, r, n) => gear(x, y, r, n, 3).replace(/var\(--chart-\d\)/, 'var(--de-emphasis)').replace('fill-opacity=".5"', 'fill-opacity=".95"');

function build(lang) {
  const t = S[lang];
  const o = [];
  o.push(frame(W, H, t.tag));

  // ---------- placard + hero ----------
  o.push(placard(64, 64, 1100, 184));
  o.push(T(92, 128, t.title, { size: lang === 'zh' ? 54 : 44, cls: 'd' }));
  o.push(TL(92, 172, t.stand, { size: 19, lh: 27, c: 'muted' }));
  o.push(T(92, 232, 'PINSHUO-ORG / PINSHUO-MINI', { size: 12.5, w: 600, c: 'muted', ls: 2 }));
  o.push(`<line x1="660" y1="84" x2="660" y2="228" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(`<text x="790" y="212" font-size="140" class="d" text-anchor="middle" style="fill:var(--chart-1)">500</text>`);
  o.push(T(928, 212, t.heroUnit, { size: 34, cls: 'd' }));
  o.push(TL(998, 142, t.heroL, { size: 17, lh: 23, w: 700 }));

  // ---------- hall ----------
  const HY = 296, HH = 520, HB = HY + HH;
  o.push('<g data-hero>');
  o.push(`<rect x="64" y="${HY}" width="1792" height="${HH}" fill="url(#hatch)" stroke="var(--ink)" stroke-width="3"/>`);
  const acts = [{ x: 76, w: 484, c: 4 }, { x: 580, w: 720, c: 1 }, { x: 1320, w: 524, c: 4 }];
  const lanes = [{ y: 336, h: 140, c: 4 }, { y: 492, h: 140, c: 3 }, { y: 648, h: 150, c: 1 }];
  acts.forEach((a, i) => {
    o.push(`<rect x="${a.x}" y="302" width="${a.w}" height="34" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.5"/><rect x="${a.x}" y="302" width="${a.w}" height="34" fill="${col(a.c)}" fill-opacity=".34"/>`);
    o.push(T(a.x + 16, 325, t.acts[i], { size: 18, w: 700 }));
    lanes.forEach((L, j) => {
      o.push(room(a.x, L.y, a.w, L.h, L.c, i === 1 && j === 2 ? 0.1 : 0.14));
      o.push(T(a.x + 16, L.y + 28, t.lanes[j], { size: j === 1 ? 19 : 17, w: 800, cls: 'd' }));
    });
  });
  o.push(wall(76, 476, 1768, 16));
  o.push(wall(76, 632, 1768, 16));
  [[560, 20], [1300, 20]].forEach(([x, w]) => o.push(wall(x, 336, w, 462)));

  // ===== Act 1 =====
  o.push(monitor(150, 372, 104, 72, 'ni'));
  o.push(typist(108, 470, 0.72));
  o.push(`<rect x="300" y="446" width="92" height="24" fill="${col(3)}" fill-opacity=".35" stroke="var(--ink)" stroke-width="1.4"/>`);
  o.push(slip(318, 418, 56, 26, 'ni'));
  o.push(T(346, 410, t.pre, { size: 13, w: 600, a: 'middle' }));
  o.push(pipeV(440, 436, 520, 22, 2));
  o.push(sign(458, 450, 92, 'PinyinKey', { size: 13 }));
  o.push(lamp(210, 521, 4));
  o.push(T(228, 526, t.okLamp, { size: 14, w: 700 }));
  o.push(`<rect x="100" y="590" width="96" height="22" fill="${col(3)}" fill-opacity=".35" stroke="var(--ink)" stroke-width="1.4"/>`);
  o.push(slip(116, 564, 56, 26, 'ni'));
  o.push(T(206, 606, t.save, { size: 13, w: 600 }));
  o.push(pipeV(440, 580, 706, 30, 2));
  o.push(sign(300, 548, 112, 'EngineService', { size: 13 }));
  o.push(gear(240, 742, 38, 10, 3));
  o.push(gear(312, 708, 21, 8, 1));
  o.push(lab('1', 104, 564, 4, 14));

  // ===== Act 2 =====
  o.push(pipeV(730, 436, 520, 22, 2));
  o.push(sign(748, 430, 92, 'PinyinKey', { size: 13 }));
  o.push(sign(748, 454, 252, 'error = CAPABILITY_UNAVAILABLE', { size: 13 }));
  o.push(lab('3', 1024, 465, 1, 14));
  o.push(`<path d="M760 394H1036" stroke="var(--ink)" stroke-width="1.4" stroke-dasharray="5 4" marker-end="url(#arr)"/>`);
  o.push(T(760, 386, t.returnKey, { size: 14, w: 700 }));
  o.push(monitor(1050, 362, 112, 74, ''));
  o.push(`<rect x="1150" y="446" width="92" height="24" fill="${col(3)}" fill-opacity=".35" stroke="var(--ink)" stroke-width="1.4"/>`);
  o.push(slip(1168, 418, 56, 26, 'ni', { struck: true }));
  o.push(T(1196, 410, t.clearPre, { size: 13, w: 600, a: 'middle' }));
  o.push(lamp(790, 521, 1));
  o.push(T(808, 526, t.badLamp, { size: 14, w: 700 }));
  o.push(`<rect x="600" y="590" width="72" height="22" fill="${col(3)}" fill-opacity=".35" stroke="var(--ink)" stroke-width="1.4"/>`);
  o.push(slip(608, 564, 56, 26, 'ni', { struck: true }));
  // flag + discarded note
  o.push(T(776, 590, t.discard, { size: 14, w: 700 }));
  o.push(`<path d="M742 616V600" stroke="var(--ink)" stroke-width="0"/>`);
  o.push(`<path d="M946 622V576" stroke="var(--ink)" stroke-width="2"/><path d="M946 576h30l-9 10l9 10h-30z" fill="${col(1)}" fill-opacity=".6" stroke="var(--ink)" stroke-width="1.3"/>`);
  o.push(T(990, 596, t.pending, { size: 14, w: 700 }));
  // OpenSession board
  o.push(`<rect x="1000" y="510" width="284" height="62" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.4"/><rect x="1000" y="510" width="284" height="8" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(1014, 540, t.open[0], { size: 14, w: 700 }));
  o.push(T(1014, 560, t.open[1], { size: 14 }));
  // broken pipe
  o.push(pipeV(730, 580, 638, 30, 2));
  o.push(pipeV(730, 662, 706, 30, 2));
  o.push(`<path d="M730 624l-18 22h18l-14 22l32 -32h-18l14 -12z" fill="${col(3)}" stroke="var(--ink)" stroke-width="1.3" stroke-linejoin="round"/>`);
  o.push(lab('2', 692, 650, 1, 14));
  const bw = tw(t.broken, 14, lang) + 20;
  o.push(sign(762, 656, bw, t.broken, { size: 14, mono: false }));
  o.push(deadGear(900, 748, 38, 10));
  o.push(deadGear(970, 714, 21, 8));
  o.push(T(1030, 724, t.down, { size: 15, w: 700 }));
  o.push(walker(1230, 790, 1.0, 2));

  // ===== Act 3 =====
  o.push(typist(1346, 470, 0.72));
  o.push(pipeV(1500, 436, 520, 22, 2));
  o.push(sign(1518, 430, 92, 'PinyinKey', { size: 13 }));
  o.push(lab('5', 1630, 441, 4, 14));
  o.push(sign(1518, 454, 276, 'COMPOSING + composition_lost = true', { size: 12.5 }));
  o.push(lab('6', 1816, 465, 4, 14));
  o.push(`<rect x="1384" y="446" width="76" height="24" fill="${col(3)}" fill-opacity=".35" stroke="var(--ink)" stroke-width="1.4"/>`);
  o.push(slip(1394, 418, 56, 26, 'ni', { struck: true }));
  o.push(T(1422, 408, t.clearOld, { size: 13, w: 600, a: 'middle' }));
  o.push(lamp(1346, 560, 4));
  o.push(T(1364, 565, t.okLamp, { size: 14, w: 700 }));
  // probe board
  o.push(`<rect x="1540" y="502" width="296" height="92" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.4"/><rect x="1540" y="502" width="296" height="8" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(`<path d="M1552 552H1560L1566 538L1574 566L1580 552H1590" fill="none" stroke="${col(1)}" stroke-width="2.4" stroke-linejoin="round"/>`);
  o.push(TL(1602, 532, t.probe, { size: 13, lh: 18 }));
  o.push(lab('7', 1540, 502, 5, 14));
  // repaired pipe
  o.push(pipeV(1500, 580, 706, 30, 2));
  o.push(`<rect x="1472" y="634" width="56" height="30" fill="${col(3)}" fill-opacity=".7" stroke="var(--ink)" stroke-width="1.6"/><circle cx="1480" cy="640" r="2.6" fill="var(--ink)"/><circle cx="1520" cy="640" r="2.6" fill="var(--ink)"/><circle cx="1480" cy="658" r="2.6" fill="var(--ink)"/><circle cx="1520" cy="658" r="2.6" fill="var(--ink)"/>`);
  o.push(lab('4', 1448, 650, 3, 14));
  const rw = tw(t.backOff, 14, lang) + 20;
  o.push(sign(1544, 656, rw, t.backOff, { size: 14, mono: false }));
  o.push(walker(1390, 790, 1.15, 2));
  o.push(`<path d="M1410 744l12 -10m-4 -8l8 8" stroke="var(--ink)" stroke-width="2.4" fill="none" stroke-linecap="round"/>`);
  o.push(gear(1660, 742, 40, 10, 3));
  o.push(gear(1732, 708, 22, 8, 1));
  o.push(T(1832, 790, t.up, { size: 15, w: 700, a: 'end' }));
  o.push('</g>');

  o.push(`<rect x="64" y="${HB}" width="1792" height="20" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1.5"/>`);

  // ---------- caption strip ----------
  o.push(`<path d="M64 896H1856" stroke="var(--ink)" stroke-width="1"/>`);
  const cc = [4, 1, 1, 3, 4, 4, 5];
  const cw = 257;
  t.s.forEach((c, i) => o.push(cap2(64 + i * cw, 920, String(i + 1), cc[i], c[0], c[1], { size: 14, lh: 20, leadSize: 15, r: 14 })));
  o.push(T(64, 1056, t.foot, { size: 12.5, c: 'muted' }));

  return doc({ title: t.title, lang, W, H, body: o.join('\n'), comment: 'Composition: Big Object (three-act cutaway hall, pipe whole/broken/repaired). Angle: break, degrade, repair - typing never hangs. Design: cutaway.' });
}

for (const lang of ['zh', 'en']) write(`out/mini-fallback.${lang}.html`, build(lang));
console.log('built mini-fallback');
