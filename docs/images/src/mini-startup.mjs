// Plate 02: startup — capability discovery and health check.
// Story angle (picked, recommended): "the Gateway asks before it trusts" — connect (backing off), ask what the backend can do, route only if exactly one fits, then keep checking its health every second.
// Composition: Big Object (cutaway hall: config -> connect (backoff staircase) -> ask + route -> backend) + a health-loop sub-zone below. Design language: cutaway.
import { doc, T, TL, R, wall, callout, gear, typist, walker, placard, frame, caption, write, col } from './lib.mjs';
import { lane, stepBox, arrowH } from './helpers-seq.mjs';

const W = 1920, H = 1080;

const S = {
  zh: {
    title: '启动与健康检查', tag: '剖面图 · 能力发现与健康检查',
    stand: ['Gateway 启动后先连后端、问能力、定路由,', '然后每秒查一次健康。'],
    heroL: ['每 1 秒一次', 'GetHealth'],
    ctr: '容器编排 · deploy/compose.yaml',
    aT: 'Gateway 启动', toml: 'gateway.toml', stamp: ['已登记', 'wanxiang'],
    bT: '连接后端', bSub: '每次最多等 1 s,连不上就退避重连', bNote: '起 200 ms,每次翻倍,上限 5 s', timeout: '连接超时 1 s', cap: '5 s(上限)', door: '后端',
    cT: 'Gateway:问能力,定路由', askL: ['GetCapabilities', '问后端能做什么'], respL: '← 协议版本、引擎标识、拼音能力',
    rT: '路由判定', rule: ['恰好一个后端声明拼音,', '且 major 版本兼容'], ok: ['路由到它', '拼音可用'], no: ['否则', '拼音不可用'],
    dT: '万象后端', dSub: 'EngineService', dFile: 'backends/wanxiang',
    cardT: 'GetCapabilities 的回答', card: ['协议版本', '引擎标识', '拼音能力声明'],
    hT: '之后一直在做:每 1 s 一次 GetHealth', dial: '每 1 s', hReq: 'GetHealth →', hResp: '← 就绪 / 降级 / 不可用 + 原因',
    lampT: '万象后端', lamps: ['就绪', '降级', '不可用'], reason: ['+ 原因'], tl: '每秒一次,一直重复', tlUnit: 's',
    caps: [
      ['读配置,登记后端', ['Gateway 读 gateway.toml,', '把后端 wanxiang 登记下来。']],
      ['连不上就退避重连', ['从 200 ms 起,每次翻倍,上限 5 s;', '每次连接最多等 1 s。']],
      ['问能力', ['连接建立后,Gateway 先调用', 'GetCapabilities,问后端能做什么。']],
      ['后端回答', ['协议版本、引擎标识、拼音能力', '声明。']],
      ['路由:恰好一个', ['恰好一个后端声明拼音且 major', '版本兼容,就路由到它;', '否则拼音不可用。']],
      ['每 1 s 查一次健康', ['之后 Gateway 每秒调一次 GetHealth,', '后端答就绪、降级或不可用,', '并附上原因。']],
    ],
    foot: '依据:docs/architecture.md 2.1 · protocol/engine/engine.proto · gateway/src/route.rs  ·  示意图,只有阶梯的高度按比例',
  },
  en: {
    title: 'Startup and health', tag: 'CROSS-SECTION · DISCOVERY AND HEALTH CHECK',
    stand: ['After starting, the Gateway connects, asks what', 'the backend can do, routes, then keeps watching.'],
    heroL: ['one GetHealth', 'every second'],
    ctr: 'Containers · deploy/compose.yaml',
    aT: 'Gateway starts', toml: 'gateway.toml', stamp: ['registered', 'wanxiang'],
    bT: 'Connect', bSub: 'waits 1 s per try; backs off on failure', bNote: 'from 200 ms, doubling, capped at 5 s', timeout: 'connect timeout 1 s', cap: '5 s (cap)', door: 'backend',
    cT: 'Gateway: ask, then route', askL: ['GetCapabilities', 'what can it do?'], respL: '← version, engine ID, pinyin capability',
    rT: 'Routing rule', rule: ['exactly one backend declares', 'pinyin, major version compatible'], ok: ['route to it', 'pinyin works'], no: ['otherwise', 'pinyin unavailable'],
    dT: 'Wanxiang backend', dSub: 'EngineService', dFile: 'backends/wanxiang',
    cardT: 'The GetCapabilities answer', card: ['protocol version', 'engine ID', 'pinyin capability'],
    hT: 'Then, forever: GetHealth once a second', dial: 'every 1 s', hReq: 'GetHealth →', hResp: '← ready / degraded / unavailable + reason',
    lampT: 'Wanxiang backend', lamps: ['ready', 'degraded', 'unavailable'], reason: ['+ reason'], tl: 'once a second, on repeat', tlUnit: 's',
    caps: [
      ['Read config, register', ['The Gateway reads gateway.toml and', 'registers the backend wanxiang.']],
      ["Can't connect? Back off", ['Retry from 200 ms, doubling up to 5 s;', 'each attempt waits at most 1 s.']],
      ['Ask: GetCapabilities', ['Once connected, the Gateway first asks', 'what the backend can do.']],
      ['The backend answers', ['Protocol version, engine ID and its', 'pinyin capability declaration.']],
      ['Route: exactly one', ['If exactly one backend declares pinyin', 'with a compatible major version, route', 'to it. Otherwise pinyin is unavailable.']],
      ['Health check every 1 s', ['After that the Gateway calls GetHealth', 'each second; the backend answers ready,', 'degraded or unavailable, plus a reason.']],
    ],
    foot: 'Sources: docs/architecture.md 2.1 · protocol/engine/engine.proto · gateway/src/route.rs  ·  Schematic; only the step heights are to scale',
  },
};

function build(lang) {
  const t = S[lang];
  const o = [];
  o.push(frame(W, H, t.tag));

  // ---------- placard + hero ----------
  o.push(placard(64, 64, 820, 184));
  o.push(T(92, 128, t.title, { size: lang === 'zh' ? 50 : 44, cls: 'd' }));
  o.push(TL(92, 172, t.stand, { size: 19, lh: 27, c: 'muted' }));
  o.push(T(92, 230, 'PINSHUO-ORG / PINSHUO-MINI', { size: 12.5, w: 600, c: 'muted', ls: 2 }));
  o.push(`<line x1="610" y1="84" x2="610" y2="228" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(`<text x="650" y="212" font-size="168" class="d" text-anchor="middle" style="fill:var(--chart-1)">1</text>`);
  o.push(`<text x="696" y="212" font-size="56" class="d" style="fill:var(--chart-1)">s</text>`);
  o.push(TL(750, 158, t.heroL, { size: 17, lh: 23, w: 700 }));

  // ---------- exploded capability card (top right) ----------
  const cx = 1670;
  o.push(T(cx, 92, t.cardT, { size: 15, w: 700, a: 'middle' }));
  o.push(R(cx - 130, 104, 260, 148, { c: 'bg', op: 1, stroke: 1.8 }));
  o.push(`<rect x="${cx - 130}" y="104" width="260" height="22" fill="${col(1)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.8"/>`);
  o.push(T(cx - 118, 120, 'GetCapabilities', { size: 13, w: 700, cls: 'mono' }));
  t.card.forEach((c, i) => {
    const y = 152 + i * 32;
    o.push(`<circle cx="${cx - 108}" cy="${y - 5}" r="6" fill="${col([3, 4, 2][i])}" fill-opacity=".7" stroke="var(--ink)" stroke-width="1.2"/>`);
    o.push(T(cx - 92, y, c, { size: 15, w: 700 }));
  });
  o.push(callout(4, cx - 130, 104, 1));

  // ---------- the hall ----------
  o.push('<g data-hero>');
  const HY = 300, HH = 350, HB = HY + HH, IY = HY + 12, IH = HH - 24, floor = HB - 12;
  o.push(`<rect x="64" y="${HY}" width="1792" height="${HH}" fill="url(#hatch)" stroke="var(--ink)" stroke-width="3"/>`);
  const rooms = [{ x: 76, w: 300, c: 5 }, { x: 386, w: 470, c: 3 }, { x: 866, w: 490, c: 3 }, { x: 1366, w: 478, c: 1 }];
  rooms.forEach((r) => {
    o.push(`<rect x="${r.x}" y="${IY}" width="${r.w}" height="${IH}" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.5"/>`);
    o.push(`<rect x="${r.x}" y="${IY}" width="${r.w}" height="${IH}" fill="${col(r.c)}" fill-opacity=".14"/>`);
  });
  o.push(`<rect x="76" y="${IY}" width="1280" height="26" fill="url(#ridge)"/>`);
  o.push(`<rect x="76" y="${HY - 30}" width="${lang === 'zh' ? 300 : 280}" height="26" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(T(90, HY - 12, t.ctr, { size: 15, w: 700 }));

  // --- A: config ---
  o.push(T(92, 336, t.aT, { size: 19, w: 800, cls: 'd' }));
  o.push(T(92, 356, t.toml, { size: 13, cls: 'mono' }));
  o.push(`<rect x="100" y="372" width="136" height="132" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.6"/>`);
  o.push(`<path d="M236 372l-22 0l0 22z" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1.2"/>`);
  [394, 414, 454, 474].forEach((y, i) => o.push(`<path d="M112 ${y}h${[70, 96, 82, 60][i]}" stroke="var(--ink)" stroke-opacity=".35" stroke-width="3"/>`));
  o.push(`<rect x="108" y="426" width="120" height="20" fill="${col(3)}" fill-opacity=".55" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(114, 441, 'wanxiang', { size: 12.5, w: 700, cls: 'mono' }));
  o.push(`<rect x="84" y="${floor - 120}" width="284" height="12" fill="${col(3)}" fill-opacity=".55" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(`<path d="M96 ${floor - 108}V${floor}M356 ${floor - 108}V${floor}" stroke="var(--ink)" stroke-width="3"/>`);
  o.push(typist(124, floor, 1.0));
  // ledger + stamp
  o.push(`<rect x="238" y="${floor - 132}" width="86" height="12" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.4"/>`);
  o.push(`<circle cx="294" cy="470" r="40" fill="${col(1)}" fill-opacity=".18" stroke="${col(1)}" stroke-width="2.5" stroke-dasharray="4 3"/>`);
  o.push(T(294, 466, t.stamp[0], { size: 13, w: 700, a: 'middle' }));
  o.push(T(294, 484, t.stamp[1], { size: 12.5, w: 700, a: 'middle', cls: 'mono' }));
  o.push(`<path d="M340 520H412" stroke="var(--ink)" stroke-width="1.6" stroke-dasharray="5 4" marker-end="url(#arr)"/>`);
  o.push(`<path d="M76 ${floor}H376" stroke="var(--ink)" stroke-width="2"/>`);

  // --- B: connect + backoff staircase (heights truthful: 0.04 px per ms) ---
  o.push(T(402, 336, t.bT, { size: 19, w: 800, cls: 'd' }));
  o.push(T(402, 356, t.bSub, { size: 13, c: 'muted' }));
  const base = 612, k = 0.04, bx = 410, bw = 52, bg = 8;
  const delays = [200, 400, 800, 1600, 3200, 5000];
  const lab = ['200 ms', '400 ms', '800 ms', '1.6 s', '3.2 s', t.cap];
  o.push(`<path d="M${bx - 4} ${base}H${bx + 6 * (bw + bg)}" stroke="var(--ink)" stroke-width="2"/>`);
  delays.forEach((v, i) => {
    const h = v * k, x = bx + i * (bw + bg);
    o.push(`<rect x="${x}" y="${base - h}" width="${bw}" height="${h}" fill="${col(i === 5 ? 1 : 3)}" fill-opacity="${i === 5 ? 0.6 : 0.5}" stroke="var(--ink)" stroke-width="1.4"/>`);
    o.push(`<text x="${x + bw / 2}" y="${base - h - 6}" font-size="12.5" font-weight="700" text-anchor="middle" fill="var(--ink)" stroke="#FAF6EC" stroke-width="3.5" paint-order="stroke" stroke-linejoin="round">${lab[i]}</text>`);
  });
  // 1 s connect-timeout line (1000 ms = 40 px)
  o.push(`<path d="M${bx} ${base - 40}H${bx + 6 * (bw + bg) - 8}" stroke="var(--ink)" stroke-width="1.3" stroke-dasharray="6 4"/>`);
  o.push(T(bx, base - 46, t.timeout, { size: 13, w: 700 }));
  o.push(T(bx + 28, 398, t.bNote, { size: 13.5, w: 700 }));
  // door + knocker
  o.push(`<rect x="806" y="540" width="40" height="${floor - 540}" fill="${col(1)}" fill-opacity=".35" stroke="var(--ink)" stroke-width="1.6"/>`);
  o.push(`<circle cx="814" cy="590" r="3" fill="var(--ink)"/>`);
  o.push(T(826, 532, t.door, { size: 13, w: 700, a: 'middle' }));
  o.push(walker(784, floor, 0.9, 3));
  o.push(`<path d="M386 ${floor}H856" stroke="var(--ink)" stroke-width="2"/>`);

  // --- C: ask + route ---
  o.push(T(882, 336, t.cT, { size: 19, w: 800, cls: 'd' }));
  o.push(R(882, 372, 160, 66, { c: 3, op: 0.4 }));
  o.push(`<rect x="882" y="372" width="160" height="9" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(894, 404, t.askL[0], { size: 13, w: 700, cls: 'mono' }));
  o.push(T(894, 424, t.askL[1], { size: 13 }));
  o.push(T(1060, 450, t.respL, { size: 13, w: 700 }));
  // machine
  o.push(R(882, 482, 464, 144, { c: 3, op: 0.42, stroke: 1.8 }));
  o.push(`<rect x="882" y="482" width="464" height="9" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(898, 516, t.rT, { size: 17, w: 800, cls: 'd' }));
  o.push(TL(898, 542, t.rule, { size: 13.5, lh: 19, w: 600 }));
  o.push(stepBox(1150, 498, 184, 52, 4, t.ok, { size: 13 }));
  o.push(stepBox(1150, 560, 184, 52, 1, t.no, { size: 13 }));
  o.push(`<path d="M1120 524H1146" stroke="var(--ink)" stroke-width="1.5" marker-end="url(#arr)"/>`);
  o.push(`<path d="M1120 586H1146" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="4 3" marker-end="url(#arr)"/>`);
  o.push(`<path d="M1334 429V480" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="4 3" marker-end="url(#arr)"/>`);
  o.push(`<path d="M866 ${floor}H1356" stroke="var(--ink)" stroke-width="2"/>`);

  // --- D: backend ---
  o.push(T(1382, 336, t.dT, { size: 22, w: 800, cls: 'd' }));
  o.push(T(1382, 356, t.dSub, { size: 13, cls: 'mono' }));
  o.push(`<rect x="1580" y="376" width="180" height="104" fill="${col(1)}" fill-opacity=".10" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="6 4"/>`);
  o.push(R(1396, 500, 300, 126, { c: 1, op: 0.38, stroke: 1.8 }));
  o.push(`<rect x="1396" y="500" width="300" height="9" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(1412, 534, t.dFile, { size: 13, w: 700, cls: 'mono' }));
  o.push(gear(1500, 584, 32, 11, 3));
  o.push(gear(1566, 560, 20, 9, 1));
  o.push(gear(1580, 604, 14, 8, 2));
  o.push(walker(1790, floor, 0.9, 1));
  o.push(`<path d="M1366 ${floor}H1844" stroke="var(--ink)" stroke-width="2"/>`);

  [[376, 10], [856, 10], [1356, 10]].forEach(([x, w]) => o.push(wall(x, HY, w, HH)));
  // capability lanes (request lower label in asker; response teal)
  o.push(lane(1042, 1580, 396, 2, 'r'));
  o.push(lane(1042, 1580, 422, 4, 'l'));
  // callouts on hall
  o.push(callout(1, 100, 372, 5));
  o.push(callout(2, 418, 398, 3));
  o.push(callout(3, 1200, 396, 2));
  o.push(callout(5, 882, 482, 3));
  o.push('</g>');

  o.push(`<path d="M${cx} 252V370" stroke="var(--ink)" stroke-width="1.2" stroke-dasharray="6 5" marker-end="url(#arr)"/>`);
  // ---------- captions ----------
  o.push(`<path d="M64 ${HB + 14}H1856" stroke="var(--ink)" stroke-width="1"/>`);
  const ccols = [5, 3, 2, 1, 3, 4];
  t.caps.forEach((c, i) => o.push(caption(64 + i * 298, HB + 28, i + 1, ccols[i], c[0], c[1], { size: 14, lh: 19.5 })));

  // ---------- health loop yard ----------
  o.push(R(64, 786, 1792, 232, { c: 'surface', op: 0.6, stroke: 1.8 }));
  o.push(callout(6, 86, 808, 4));
  o.push(T(110, 814, t.hT, { size: 19, w: 800, cls: 'd' }));
  // stopwatch: 60 ticks, 1 s wedge highlighted
  const dx = 190, dy = 912, dr = 62;
  o.push(`<circle cx="${dx}" cy="${dy}" r="${dr}" fill="var(--bg)" stroke="var(--ink)" stroke-width="2.2"/>`);
  o.push(`<path d="M${dx} ${dy}L${dx} ${dy - dr + 3}A${dr - 3} ${dr - 3} 0 0 1 ${(dx + (dr - 3) * Math.sin(Math.PI / 30)).toFixed(1)} ${(dy - (dr - 3) * Math.cos(Math.PI / 30)).toFixed(1)}Z" fill="${col(1)}" fill-opacity=".6"/>`);
  for (let i = 0; i < 60; i++) {
    const a = (i / 60) * Math.PI * 2, r1 = i % 5 === 0 ? dr - 12 : dr - 7, r2 = dr - 2;
    o.push(`<path d="M${(dx + r1 * Math.sin(a)).toFixed(1)} ${(dy - r1 * Math.cos(a)).toFixed(1)}L${(dx + r2 * Math.sin(a)).toFixed(1)} ${(dy - r2 * Math.cos(a)).toFixed(1)}" stroke="var(--ink)" stroke-width="${i % 5 === 0 ? 1.6 : 1}"/>`);
  }
  o.push(`<path d="M${dx} ${dy}L${(dx + (dr - 14) * Math.sin(Math.PI / 30)).toFixed(1)} ${(dy - (dr - 14) * Math.cos(Math.PI / 30)).toFixed(1)}" stroke="var(--ink)" stroke-width="2.2"/><circle cx="${dx}" cy="${dy}" r="4" fill="var(--ink)"/>`);
  o.push(`<rect x="${dx - 8}" y="${dy - dr - 12}" width="16" height="10" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(T(dx, 1000, t.dial, { size: 15, w: 700, a: 'middle' }));
  // lanes
  o.push(lane(262, 712, 888, 2, 'r'));
  o.push(lane(712, 262, 940, 4, 'l'));
  o.push(T(290, 876, t.hReq, { size: 13.5, w: 700, cls: 'mono' }));
  o.push(T(290, 968, t.hResp, { size: 13.5, w: 700 }));
  // backend lamp board
  o.push(R(716, 826, 540, 176, { c: 1, op: 0.28, stroke: 1.8 }));
  o.push(`<rect x="716" y="826" width="540" height="9" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(734, 862, t.lampT, { size: 17, w: 800, cls: 'd' }));
  [[790, 4], [930, 3], [1070, 1]].forEach(([x, c], i) => {
    o.push(`<circle cx="${x}" cy="918" r="24" fill="${col(c)}" fill-opacity=".75" stroke="var(--ink)" stroke-width="1.8"/>`);
    o.push(`<path d="M${x - 12} 908a14 14 0 0 1 12 -8" stroke="#fff" stroke-opacity=".5" stroke-width="3" fill="none"/>`);
    o.push(T(x, 968, t.lamps[i], { size: 14, w: 700, a: 'middle' }));
  });
  o.push(R(1146, 892, 98, 52, { c: 'bg', op: 1, stroke: 1.4 }));
  o.push(T(1156, 914, t.reason[0], { size: 14, w: 700 }));
  o.push(`<path d="M1156 928h70" stroke="var(--ink)" stroke-opacity=".4" stroke-width="3"/>`);
  // timeline of pings: 100 px = 1 s
  const tx0 = 1330, ty = 930;
  o.push(T(1310, 846, t.tl, { size: 15, w: 700 }));
  o.push(`<path d="M1310 ${ty}H1834" stroke="var(--ink)" stroke-width="2"/>`);
  for (let i = 0; i < 5; i++) {
    const x = tx0 + i * 100;
    o.push(`<path d="M${x} ${ty}V${ty - 50}" stroke="var(--ink)" stroke-width="1.5"/><circle cx="${x}" cy="${ty - 56}" r="9" fill="${col(2)}" fill-opacity=".7" stroke="var(--ink)" stroke-width="1.5"/>`);
    o.push(`<path d="M${x} ${ty}V${ty + 8}" stroke="var(--ink)" stroke-width="1.5"/>`);
    o.push(T(x, ty + 26, i === 0 ? '0' : `${i} ${t.tlUnit}`, { size: 13, a: 'middle' }));
  }
  o.push(T(1790, ty - 50, '…', { size: 24, w: 700, a: 'middle' }));
  o.push(walker(1812, 1010, 0.85, 4));

  o.push(T(64, 1042, t.foot, { size: 12.5, c: 'muted' }));
  return doc({ title: t.title, lang, W, H, body: o.join('\n'), comment: 'Story: the Gateway asks before it trusts. Composition: Big Object (cutaway hall) + health-loop sub-zone. Design language: cutaway.' });
}

for (const lang of ['zh', 'en']) write(`out/mini-startup.${lang}.html`, build(lang));
console.log('built mini-startup');
