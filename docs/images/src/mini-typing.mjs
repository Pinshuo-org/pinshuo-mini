// Plate 03: one complete input (typing "ni", picking a word).
// Story angle (picked, recommended): "one road, three endings" — the key goes to the backend and back through five rooms; the Gateway alone pages (5 per page), and the road splits into pick / page / cancel.
// Composition: Big Object (cutaway hall with a request lane + response lane) + a rail-yard sub-zone below. Design language: cutaway.
import { doc, T, TL, R, wall, callout, gear, typist, walker, placard, frame, caption, write, col } from './lib.mjs';
import { lane, keycap, slips, stepBox, arrowH } from './helpers-seq.mjs';

const W = 1920, H = 1080;

const S = {
  zh: {
    title: '一次完整的打字', tag: '剖面图 · 输入 ni,选词上屏',
    stand: ['跟着 n 这个键走到后端再回来,', '再看它之后可以怎样结束。'],
    heroNum: '5', heroL: ['每页 5 个,', '只回第 1 页'],
    host: '用户的桌面(宿主机)', ctr: '容器 · deploy/compose.yaml',
    app: '应用 · 文本框', fw: '输入法框架', fwSub: 'IBus / fcitx5 / TSF',
    cb: '按键回调', cbSub: 'process_key_event', win: '候选窗(框架自带)',
    fe: '拼说mini 前端', ad: '适配层', adSub: 'frontends/*', core: '前端核心', coreSub: 'PinyinController',
    ticket: ['会话 ID', '首次按键才开'],
    gw: 'Gateway', table: '候选全表(已保存)', page1: '第 1 页 · 每页 5 个',
    keeps: ['保存:组合、', '全表、高亮'],
    respG: '← COMPOSING + 预编辑 + 第 1 页(5 个)', reqF: 'PinyinKey(会话, VK_N) →', reqB: 'PinyinKey(n, 页大小 5) →',
    be: '万象后端', beSub: 'EngineService', full: '候选全表 + 预编辑 + 快照', lib: 'librime',
    beNote: ['只做转换,', '不分页、', '不管会话'],
    lensT: '全表', lensP: '第 1 页:5 个',
    legend: '图例', lgReq: '请求:前端 → 后端', lgResp: '响应:后端 → 前端', lgKey: '按键',
    jLead: '再按 i', jBody: ['同一条路,后端返回', 'COMPOSING(ni)'], jEnd: '之后有三种结局 →',
    aT: '空格或数字 1–5:选词上屏', aB: [['前端', 'PinyinKey', '(空格/数字)'], ['Gateway', '页内下标换成', '全表下标'], ['后端', 'PinyinSelect', '(下标, 快照)'], ['后端 →', 'COMMITTED', '+ commit_text']],
    aN: ['前端先上屏,后刷新,', '再清空预编辑和候选。'],
    bT: 'PgDn:翻页', bB: [['前端', 'PinyinKey', '(VK_NEXT)'], ['Gateway', '自己翻页'], ['返回', 'COMPOSING', '第 2 页']], bG: ['后端', '没有被调用'],
    cT: 'Esc:取消', cB: [['前端', 'PinyinKey', '(VK_ESCAPE)'], ['后端', '返回', 'CANCELLED'], ['前端', '清空预编辑', '不上屏']], cN: ['不上屏任何文字。'],
    dT: '不处理的键', dTxt: ['没有组合时的空格、', '数字、翻页、上下键,', '以及带修饰键的键:'], dBox: 'UNHANDLED', dBack: ['按键', '交还应用'],
    caps: [
      ['按下 n', ['应用把按键交给框架,框架调用', '适配层的按键回调(IBus 里是', 'process_key_event)。']],
      ['懒打开会话', ['聚焦时什么都不做,第一个字母', '才发 OpenSession,换回会话 ID。']],
      ['PinyinKey 进 Gateway', ['前端发 PinyinKey(会话, VK_N),', 'Gateway 转给后端,页大小 5。']],
      ['后端出全表', ['返回 COMPOSING、预编辑、候选', '全表和快照。']],
      ['Gateway 只回第 1 页', ['保存组合、全表和高亮,只取', '第 1 页(5 个)返回。']],
      ['刷新,返回「已消费」', ['前端更新预编辑和候选,交给框架', '自带候选窗,并返回「已消费」。']],
    ],
    foot: '依据:docs/architecture.md 2.2 · protocol/ · gateway/src/frontend/pinyin.rs  ·  示意图,尺寸不按比例',
  },
  en: {
    title: 'One full keystroke', tag: 'CROSS-SECTION · TYPING NI, PICKING A WORD',
    stand: ['Follow the n key to the backend and back,', 'then see the three ways it can end.'],
    heroNum: '5', heroL: ['5 per page,', 'page 1 returned'],
    host: 'Your desktop (host)', ctr: 'Containers · deploy/compose.yaml',
    app: 'App · text box', fw: 'IM framework', fwSub: 'IBus / fcitx5 / TSF',
    cb: 'Key callback', cbSub: 'process_key_event', win: 'Candidate window (own)',
    fe: 'Pinshuo mini frontend', ad: 'Adapter', adSub: 'frontends/*', core: 'Frontend core', coreSub: 'PinyinController',
    ticket: ['Session ID', 'opens on first key'],
    gw: 'Gateway', table: 'Full candidate table (kept)', page1: 'Page 1 · 5 per page',
    keeps: ['Keeps: composition,', 'table, highlight'],
    respG: '← COMPOSING + preedit + page 1 (5)', reqF: 'PinyinKey(session, VK_N) →', reqB: 'PinyinKey(n, page size 5) →',
    be: 'Wanxiang backend', beSub: 'EngineService', full: 'Full table + preedit + snapshot', lib: 'librime',
    beNote: ['Converts only:', 'no paging,', 'no sessions'],
    lensT: 'full table', lensP: 'page 1: 5',
    legend: 'Key', lgReq: 'Request: frontend → backend', lgResp: 'Response: backend → frontend', lgKey: 'key press',
    jLead: 'Press i', jBody: ['Same road; backend', 'returns COMPOSING (ni)'], jEnd: 'Then three endings →',
    aT: 'Space or 1–5: pick and commit', aB: [['Frontend', 'PinyinKey', '(space / digit)'], ['Gateway', 'page index →', 'table index'], ['Backend', 'PinyinSelect', '(index, snapshot)'], ['Backend →', 'COMMITTED', '+ commit_text']],
    aN: ['The frontend commits first, then', 'refreshes and clears the preedit.'],
    bT: 'PgDn: page', bB: [['Frontend', 'PinyinKey', '(VK_NEXT)'], ['Gateway', 'pages itself'], ['Returns', 'COMPOSING', 'page 2']], bG: ['Backend', 'not called'],
    cT: 'Esc: cancel', cB: [['Frontend', 'PinyinKey', '(VK_ESCAPE)'], ['Backend', 'returns', 'CANCELLED'], ['Frontend', 'clears preedit,', 'no commit']], cN: ['Nothing is committed.'],
    dT: 'Keys not handled', dTxt: ['Space, digits, paging, arrows', 'with no composition, and any', 'key with a modifier:'], dBox: 'UNHANDLED', dBack: ['key goes', 'back to app'],
    caps: [
      ['Press n', ['The app passes the key to the framework,', "which calls the adapter's key callback", '(process_key_event in IBus).']],
      ['Session opens lazily', ['Nothing happens on focus. Only the first', 'letter sends OpenSession and gets a', 'session ID back.']],
      ['PinyinKey into the Gateway', ['The frontend sends PinyinKey(session,', 'VK_N); the Gateway forwards it to the', 'backend with page size 5.']],
      ['The backend returns it all', ['COMPOSING, preedit, the full candidate', 'table and a snapshot.']],
      ['Gateway returns page 1 only', ['It keeps composition, table and', 'highlight, and sends back only page 1', '(5 candidates).']],
      ['Refresh, then "consumed"', ['The frontend updates preedit and', "candidates in the framework's own", 'window and answers "consumed".']],
    ],
    foot: 'Sources: docs/architecture.md 2.2 · protocol/ · gateway/src/frontend/pinyin.rs  ·  Schematic, not to scale',
  },
};

function build(lang) {
  const t = S[lang];
  const o = [];
  o.push(frame(W, H, t.tag));

  // ---------- placard + hero ----------
  o.push(placard(64, 64, 820, 184));
  o.push(T(92, 128, t.title, { size: lang === 'zh' ? 54 : 44, cls: 'd' }));
  o.push(TL(92, 172, t.stand, { size: 19, lh: 27, c: 'muted' }));
  o.push(T(92, 230, 'PINSHUO-ORG / PINSHUO-MINI', { size: 12.5, w: 600, c: 'muted', ls: 2 }));
  o.push(`<line x1="610" y1="84" x2="610" y2="228" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(`<text x="680" y="212" font-size="168" class="d" text-anchor="middle" style="fill:var(--chart-1)">${t.heroNum}</text>`);
  o.push(TL(742, 158, t.heroL, { size: 17, lh: 23, w: 700 }));

  // ---------- detail lens (top, over the Gateway table) ----------
  const lx = 1040, ly = 166, lr = 96;
  o.push(`<path d="M961 221L930 374M1119 221L1320 374" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(`<defs><clipPath id="lensclip"><circle cx="${lx}" cy="${ly}" r="${lr - 2}"/></clipPath></defs>`);
  o.push(`<circle cx="${lx}" cy="${ly}" r="${lr}" fill="var(--surface)" stroke="var(--ink)" stroke-width="2.5"/>`);
  o.push(`<g clip-path="url(#lensclip)">`);
  o.push(T(lx, 108, t.lensT, { size: 13, w: 700, a: 'middle' }));
  o.push(slips(965, 116, 7, 0, { w: 18, h: 40, gap: 4 }));
  o.push(T(lx, 176, t.lensP, { size: 13, w: 700, a: 'middle' }));
  o.push(slips(987, 184, 5, 5, { w: 18, h: 40, gap: 4 }));
  o.push('</g>');

  // ---------- legend (top right) ----------
  o.push(R(1480, 84, 340, 152, { c: 'surface', op: 0.8, stroke: 1.5 }));
  o.push(T(1498, 112, t.legend, { size: 15, w: 800, cls: 'd' }));
  o.push(lane(1498, 1552, 140, 2, 'r'));
  o.push(T(1566, 145, t.lgReq, { size: 13.5 }));
  o.push(lane(1498, 1552, 172, 4, 'l'));
  o.push(T(1566, 177, t.lgResp, { size: 13.5 }));
  o.push(keycap(1514, 192, 'n', 22));
  o.push(T(1566, 209, t.lgKey, { size: 13.5 }));

  // ---------- the hall ----------
  o.push('<g data-hero>');
  const HY = 290, HH = 330, HB = HY + HH, IY = HY + 12, IH = HH - 24, floor = HB - 12;
  o.push(`<rect x="64" y="${HY}" width="1792" height="${HH}" fill="url(#hatch)" stroke="var(--ink)" stroke-width="3"/>`);
  const rooms = [
    { x: 76, w: 224, c: 5 }, { x: 310, w: 200, c: 2 }, { x: 520, w: 380, c: 4 }, { x: 910, w: 504, c: 3 }, { x: 1424, w: 420, c: 1 },
  ];
  rooms.forEach((r) => {
    o.push(`<rect x="${r.x}" y="${IY}" width="${r.w}" height="${IH}" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.5"/>`);
    o.push(`<rect x="${r.x}" y="${IY}" width="${r.w}" height="${IH}" fill="${col(r.c)}" fill-opacity=".14"/>`);
  });
  o.push(`<rect x="910" y="${IY}" width="934" height="26" fill="url(#ridge)"/>`);
  o.push(`<rect x="76" y="${HY - 30}" width="320" height="26" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(T(90, HY - 12, t.host, { size: 15, w: 700 }));
  o.push(`<rect x="1150" y="${HY - 30}" width="${lang === 'zh' ? 270 : 300}" height="26" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(T(1164, HY - 12, t.ctr, { size: 15, w: 700 }));

  // --- App ---
  o.push(T(92, 334, t.app, { size: 19, w: 800, cls: 'd' }));
  o.push(`<path d="M262 ${IY}V${IY + 24}" stroke="var(--ink)" stroke-width="1.2"/><path d="M248 ${IY + 38}L262 ${IY + 24}L276 ${IY + 38}Z" fill="${col(3)}" fill-opacity=".6" stroke="var(--ink)" stroke-width="1.2"/>`);
  o.push(`<rect x="104" y="352" width="140" height="84" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.8"/>`);
  o.push(`<rect x="112" y="360" width="124" height="68" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(`<rect x="118" y="368" width="112" height="20" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(124, 383, 'ni', { size: 14, cls: 'mono', w: 700 }));
  o.push(`<rect x="142" y="372" width="2" height="12" fill="var(--ink)"/>`);
  o.push(`<path d="M120 400H220M120 412H200" stroke="var(--ink-muted)" stroke-width="2" stroke-opacity=".5"/>`);
  o.push(`<path d="M174 436V450M150 450H198" stroke="var(--ink)" stroke-width="2"/>`);
  o.push(`<rect x="84" y="${floor - 150}" width="200" height="12" fill="${col(3)}" fill-opacity=".55" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(`<path d="M96 ${floor - 138}V${floor}M272 ${floor - 138}V${floor}" stroke="var(--ink)" stroke-width="3"/>`);
  o.push(`<rect x="150" y="${floor - 160}" width="70" height="10" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1.2"/>`);
  o.push(typist(120, floor, 1.15));
  o.push(`<path d="M76 ${floor}H300" stroke="var(--ink)" stroke-width="2"/>`);
  // keycaps
  o.push(`<g opacity=".55">${keycap(250, 368, 'i', 22)}</g>`);
  o.push(keycap(250, 399, 'n', 22));
  o.push(`<path d="M276 410H326" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="5 4" marker-end="url(#arr)"/>`);

  // --- Framework ---
  o.push(T(326, 334, t.fw, { size: 19, w: 800, cls: 'd' }));
  o.push(T(326, 352, t.fwSub, { size: 13, c: 'muted' }));
  o.push(R(330, 372, 164, 68, { c: 2, op: 0.4 }));
  o.push(`<rect x="330" y="372" width="164" height="9" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(342, 405, t.cb, { size: 16, w: 700 }));
  o.push(T(342, 427, t.cbSub, { size: 12.5, cls: 'mono' }));
  o.push(`<path d="M496 406H538" stroke="var(--ink)" stroke-width="1.5" marker-end="url(#arr)"/>`);
  o.push(T(352, 470, t.win, { size: 13, w: 700 }));
  o.push(R(330, 478, 164, 120, { c: 'bg', op: 1, stroke: 1.6 }));
  o.push(`<rect x="330" y="478" width="164" height="20" fill="${col(2)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.6"/>`);
  o.push(T(340, 493, 'ni', { size: 14, w: 700, cls: 'mono' }));
  for (let i = 0; i < 5; i++) {
    const yy = 502 + i * 18;
    o.push(`<rect x="334" y="${yy}" width="156" height="17" fill="${i === 0 ? col(1) : 'none'}" fill-opacity=".3"/>`);
    o.push(T(342, yy + 13, String(i + 1), { size: 12.5, w: 700 }));
    o.push(`<path d="M360 ${yy + 8}h${[80, 56, 70, 48, 64][i]}" stroke="var(--ink)" stroke-opacity=".4" stroke-width="2.5"/>`);
  }
  o.push(`<path d="M536 540H498" stroke="var(--ink)" stroke-width="1.5" marker-end="url(#arr)"/>`);

  // --- Frontend ---
  o.push(T(536, 334, t.fe, { size: 19, w: 800, cls: 'd' }));
  o.push(R(540, 372, 160, 68, { c: 4, op: 0.4 }));
  o.push(`<rect x="540" y="372" width="160" height="9" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(552, 405, t.ad, { size: 16, w: 700 }));
  o.push(T(552, 427, t.adSub, { size: 12.5, cls: 'mono' }));
  o.push(`<path d="M620 440V466" stroke="var(--ink)" stroke-width="1.6" marker-end="url(#arr)"/>`);
  o.push(R(536, 468, 348, 128, { c: 4, op: 0.5, stroke: 2 }));
  o.push(`<rect x="536" y="468" width="348" height="9" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(552, 500, t.core, { size: 17, w: 800, cls: 'd' }));
  o.push(T(552, 518, t.coreSub, { size: 12.5, cls: 'mono' }));
  o.push(`<rect x="552" y="530" width="124" height="54" fill="var(--bg)" fill-opacity=".8" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="5 3"/>`);
  o.push(T(614, 553, t.ticket[0], { size: 14, w: 700, a: 'middle' }));
  o.push(T(614, 572, t.ticket[1], { size: 12.5, a: 'middle' }));
  o.push(gear(826, 556, 26, 10, 3));
  o.push(gear(862, 582, 13, 8, 1));

  // --- Gateway ---
  o.push(T(926, 336, t.gw, { size: 26, w: 800, cls: 'd' }));
  o.push(T(1052, 334, 'gateway/', { size: 13, cls: 'mono' }));
  o.push(T(958, 366, t.table, { size: 13, w: 700 }));
  o.push(slips(930, 374, 13, 5, { w: 26, h: 54, gap: 4, c: 3 }));
  o.push(T(1332, 410, '…', { size: 22, w: 700 }));
  o.push(`<path d="M930 436v6H1076v-6" fill="none" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(T(1003, 458, t.page1, { size: 13, w: 700, a: 'middle' }));
  o.push(`<path d="M1003 466V506" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="4 3" marker-end="url(#arr)"/>`);
  o.push(R(1192, 446, 208, 44, { c: 3, op: 0.35, stroke: 1.5 }));
  o.push(TL(1204, 464, t.keeps, { size: 13, lh: 17, w: 700 }));
  o.push(walker(1392, floor, 0.7, 2));
  o.push(`<path d="M910 ${floor}H1414" stroke="var(--ink)" stroke-width="2"/>`);

  // --- Backend ---
  o.push(T(1440, 336, t.be, { size: 26, w: 800, cls: 'd' }));
  o.push(T(1440, 356, t.beSub, { size: 13, cls: 'mono' }));
  o.push(T(1510, 374, t.full, { size: 13, w: 700 }));
  o.push(slips(1480, 382, 8, 0, { w: 22, h: 52, gap: 4, c: 1 }));
  o.push(T(1696, 416, '…', { size: 22, w: 700 }));
  o.push(`<path d="M1582 460V440" stroke="var(--ink)" stroke-width="1.5" marker-end="url(#arr)"/>`);
  o.push(R(1470, 460, 224, 144, { c: 1, op: 0.38, stroke: 1.8 }));
  o.push(`<rect x="1470" y="460" width="224" height="9" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(1486, 494, t.lib, { size: 16, w: 800, cls: 'd' }));
  o.push(gear(1566, 548, 34, 12, 3));
  o.push(gear(1636, 522, 22, 9, 1));
  o.push(gear(1648, 574, 16, 8, 2));
  o.push(R(1712, 470, 118, 82, { c: 1, op: 0.28, stroke: 1.5 }));
  o.push(TL(1722, 494, t.beNote, { size: 13, lh: 18, w: 700 }));
  o.push(walker(1800, floor, 0.9, 1));
  o.push(`<path d="M1424 ${floor}H1844" stroke="var(--ink)" stroke-width="2"/>`);

  // partition walls
  [[300, 10], [510, 10], [900, 10], [1414, 10]].forEach(([x, w]) => o.push(wall(x, HY, w, HH)));
  // lanes (response upper, request lower)
  o.push(lane(884, 1470, 516, 4, 'l'));
  o.push(lane(884, 1470, 566, 2, 'r'));
  o.push(T(1030, 502, t.respG, { size: 13, w: 700 }));
  o.push(T(924, 592, t.reqF, { size: 13, w: 700 }));
  o.push(T(1180, 592, t.reqB, { size: 13, w: 700 }));
  // callouts on the hall
  o.push(callout(1, 250, 394, 5));
  o.push(callout(2, 676, 532, 4));
  o.push(callout(3, 1150, 566, 2));
  o.push(callout(4, 1480, 382, 1));
  o.push(callout(5, 930, 374, 3));
  o.push(callout(6, 330, 478, 2));
  o.push('</g>');

  // ---------- caption strip ----------
  o.push(`<path d="M64 ${HB + 14}H1856" stroke="var(--ink)" stroke-width="1"/>`);
  const ccols = [5, 4, 2, 1, 3, 2];
  t.caps.forEach((c, i) => o.push(caption(64 + i * 298, HB + 28, i + 1, ccols[i], c[0], c[1], { size: 14, lh: 19.5 })));

  // ---------- rail yard: three endings ----------
  const YT = 790; // bus line
  o.push(`<path d="M64 758H1856" stroke="var(--ink)" stroke-width="1"/>`);
  // junction
  o.push(R(64, 776, 236, 240, { c: 'surface', op: 0.9, stroke: 2 }));
  o.push(callout(7, 82, 794, 5));
  o.push(T(104, 800, t.jLead, { size: 17, w: 800, cls: 'd' }));
  o.push(T(182, 880, 'ni', { size: 64, w: 800, a: 'middle', cls: 'mono' }));
  o.push(TL(80, 918, t.jBody, { size: 13.5, lh: 18.5 }));
  o.push(T(80, 992, t.jEnd, { size: 14, w: 700 }));
  o.push(walker(268, 1008, 0.85, 4));
  // bus
  o.push(`<rect x="300" y="${YT - 4}" width="1556" height="8" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1.3"/>`);
  const panels = [
    { x: 316, w: 520, n: 8, c: 4 }, { x: 852, w: 360, n: 9, c: 2 }, { x: 1228, w: 340, n: 10, c: 1 }, { x: 1584, w: 272, n: 11, c: 5 },
  ];
  panels.forEach((p) => {
    o.push(`<path d="M${p.x + 24} ${YT + 4}V808" stroke="var(--ink)" stroke-width="1.5" marker-end="url(#arr)"/>`);
    o.push(R(p.x, 810, p.w, 206, { c: 'surface', op: 0.9, stroke: 1.8 }));
  });
  const boxes = (p, items, widths, gap, cs, y = 862, h = 78) => {
    let x = p.x + 14;
    items.forEach((it, i) => {
      o.push(stepBox(x, y, widths[i], h, cs[i], it, { size: 13 }));
      if (i < items.length - 1) o.push(arrowH(x + widths[i] + 3, x + widths[i] + gap - 3, y + h / 2 + 4));
      x += widths[i] + gap;
    });
  };
  // A
  let p = panels[0];
  o.push(callout(8, p.x + 24, 832, 4)); o.push(T(p.x + 46, 838, t.aT, { size: 17, w: 800, cls: 'd' }));
  boxes(p, t.aB, [96, 104, 112, 112], 24, [4, 3, 1, 1]);
  o.push(TL(p.x + 16, 972, t.aN, { size: 13.5, lh: 18.5, w: 600 }));
  // B
  p = panels[1];
  o.push(callout(9, p.x + 24, 832, 2)); o.push(T(p.x + 46, 838, t.bT, { size: 17, w: 800, cls: 'd' }));
  boxes(p, t.bB, [92, 100, 92], 24, [4, 3, 3], 862, 70);
  o.push(stepBox(p.x + 14 + 92 + 24, 944, 100, 56, 0, t.bG, { ghost: true, size: 13 }));
  o.push(`<path d="M${p.x + 14 + 92 + 24 + 50} 932V944" stroke="var(--ink)" stroke-width="1.2" stroke-dasharray="3 3"/>`);
  // C
  p = panels[2];
  o.push(callout(10, p.x + 24, 832, 1)); o.push(T(p.x + 46, 838, t.cT, { size: 17, w: 800, cls: 'd' }));
  boxes(p, t.cB, [92, 92, 92], 18, [4, 1, 4]);
  o.push(TL(p.x + 16, 972, t.cN, { size: 13.5, lh: 18.5, w: 600 }));
  // D
  p = panels[3];
  o.push(callout(11, p.x + 24, 832, 5)); o.push(T(p.x + 46, 838, t.dT, { size: 17, w: 800, cls: 'd' }));
  o.push(TL(p.x + 16, 866, t.dTxt, { size: 13.5, lh: 18.5 }));
  o.push(stepBox(p.x + 16, 934, 110, 40, 5, [t.dBox], { size: 13 }));
  o.push(arrowH(p.x + 130, p.x + 156, 958));
  o.push(TL(p.x + 164, 950, t.dBack, { size: 13.5, lh: 18, w: 700 }));

  o.push(T(64, 1042, t.foot, { size: 12.5, c: 'muted' }));

  return doc({ title: t.title, lang, W, H, body: o.join('\n'), comment: 'Story: one road, three endings. Composition: Big Object (cutaway hall with request+response lanes) + rail-yard sub-zone. Design language: cutaway.' });
}

for (const lang of ['zh', 'en']) write(`out/mini-typing.${lang}.html`, build(lang));
console.log('built mini-typing');
