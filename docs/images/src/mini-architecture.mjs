// Plate 01: architecture. Composition: Big Object (a long cross-section hall: desktop -> container).
import { doc, T, TL, R, wall, callout, leader, gear, typist, walker, pipeH, placard, frame, caption, dimH, write, col } from './lib.mjs';

const W = 1920, H = 1080;

const S = {
  zh: {
    title: '拼说mini 架构', tag: '剖面图 · 一次打字走过的路',
    stand: ['把一栋楼从中间剖开:左边是你的桌面,', '右边是后台的两个容器。一次打字从左走到右。'],
    heroNum: '1', heroL: ['拼音后端,', '一次只接一个'],
    host: '用户的桌面(宿主机)', ctr: '容器编排 · deploy/compose.yaml',
    app: '应用', appSub: '文本框', fw: '输入法框架', fwSub: '候选用自带的候选窗',
    fe: '拼说mini 前端', adIbus: 'IBus 适配层', adFcitx: 'fcitx5 适配层', adTsf: 'TSF 适配层',
    core: '前端核心(框架无关)', coreSub: 'PinyinController + gRPC 客户端',
    cli: 'pinshuo-cli', cliSub: '只用于测试和冒烟',
    gw: 'Gateway', gwSub: 'gateway/',
    st: ['会话', '组合状态', '路由', '健康检查', '超时降级', '断线重连'],
    page: '每页 5 个', pageSub: '只取第 1 页返回',
    be: '拼音后端', beSub: 'EngineService', lib: 'librime(手写 FFI)',
    cart: '万象', cartSub: 'backends/wanxiang', swap: '可换:', alts: ['雾凇', '白霜', '青简', 'libime'],
    swapNote: '换后端,只换这一块',
    sock1: 'gateway.sock', sock2: 'wanxiang.sock',
    dir: '宿主机共享目录 PINSHUO_RUN_DIR', dirSub: '两个 socket 放在这里,挂进两个容器',
    data: '万象方案数据', dataSub: '只读挂载', vol: 'wanxiang-user 卷', volSub: 'build/ 与用户词库',
    c1: ['应用与框架', ['应用把按键交给 IBus、fcitx5', '或 Windows TSF,候选显示在', '框架自带的候选窗里。']],
    c2: ['前端:适配层 + 核心', ['每个框架一个薄适配层,共用一个', '框架无关的核心:按键分流、', '会话 ID、带截止时间的调用。']],
    c3: ['gateway.sock', ['前端到 Gateway 走 ClientService', '(gRPC)。Windows 用宿主回环', 'TCP,不做端口暴露。']],
    c4: ['Gateway', ['管会话、组合状态和分页,', '做路由、健康检查、超时降级。', '它不做拼音转换。']],
    c5: ['后端,一次一个', ['默认万象,经 EngineService 连接。', '换后端 Gateway 和协议不变,', '只是登记的那一个不同。']],
    c6: ['共享目录与数据', ['两个 socket 放在宿主机同一目录。', '方案数据只读挂载,用户词库', '和 build/ 放在卷里。']],
    foot: '依据:protocol/ · gateway/ · frontends/core/ · deploy/compose.yaml  ·  示意图,尺寸不按比例',
  },
  en: {
    title: 'Pinshuo mini, opened up', tag: 'CROSS-SECTION · ONE KEYSTROKE, END TO END',
    stand: ['One building, cut through the middle: your desktop', 'on the left, two background containers on the right.'],
    heroNum: '1', heroL: ['pinyin backend', 'at a time'],
    host: 'Your desktop (host)', ctr: 'Containers · deploy/compose.yaml',
    app: 'App', appSub: 'text box', fw: 'IM framework', fwSub: 'own candidate window',
    fe: 'Pinshuo mini frontend', adIbus: 'IBus adapter', adFcitx: 'fcitx5 adapter', adTsf: 'TSF adapter',
    core: 'Frontend core (framework-free)', coreSub: 'PinyinController + gRPC client',
    cli: 'pinshuo-cli', cliSub: 'tests and smoke only',
    gw: 'Gateway', gwSub: 'gateway/',
    st: ['sessions', 'composition', 'routing', 'health checks', 'timeout fallback', 'reconnect'],
    page: '5 per page', pageSub: 'page 1 goes back',
    be: 'Pinyin backend', beSub: 'EngineService', lib: 'librime (hand-written FFI)',
    cart: 'Wanxiang', cartSub: 'backends/wanxiang', swap: 'swap in:', alts: ['Rime-ice', 'Rime-frost', 'Qingjian', 'libime'],
    swapNote: 'Switch backends: change this one part',
    sock1: 'gateway.sock', sock2: 'wanxiang.sock',
    dir: 'Shared host dir PINSHUO_RUN_DIR', dirSub: 'both sockets live here, mounted in both containers',
    data: 'Wanxiang schema data', dataSub: 'read-only mount', vol: 'wanxiang-user volume', volSub: 'build/ and user dictionary',
    c1: ['App and framework', ['The app hands keys to IBus, fcitx5', 'or Windows TSF; candidates show in', "the framework's own window."]],
    c2: ['Frontend: adapter + core', ['One thin adapter per framework, one', 'shared framework-free core: key', 'routing, session ID, deadlines.']],
    c3: ['gateway.sock', ['Frontend to Gateway over ClientService', '(gRPC). Windows uses loopback TCP,', 'with no port exposed.']],
    c4: ['Gateway', ['Owns sessions, composition and paging;', 'routes, health-checks and falls back', 'on timeout. No pinyin conversion.']],
    c5: ['One backend at a time', ['Wanxiang by default, over EngineService.', 'Switching leaves the Gateway and the', 'protocol alone.']],
    c6: ['Shared dir and data', ['Both sockets sit in one host directory.', 'Schema data is mounted read-only;', 'build/ and the user dictionary are in a volume.']],
    foot: 'Sources: protocol/ · gateway/ · frontends/core/ · deploy/compose.yaml  ·  Schematic, not to scale',
  },
};

function build(lang) {
  const t = S[lang];
  const o = [];
  o.push(frame(W, H, t.tag));

  // ---------- placard + hero ----------
  o.push(placard(64, 64, 820, 184));
  o.push(T(92, 128, t.title, { size: lang === 'zh' ? 54 : 40, cls: 'd' }));
  o.push(TL(92, 172, t.stand, { size: 19, lh: 27, c: 'muted' }));
  o.push(T(92, 238, 'PINSHUO-ORG / PINSHUO-MINI', { size: 12.5, w: 600, c: 'muted', ls: 2 }));
  // hero stat
  o.push(`<line x1="610" y1="84" x2="610" y2="240" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(`<g><text x="680" y="212" font-size="168" class="d" fill="var(--chart-1)" text-anchor="middle" style="fill:var(--chart-1)">${t.heroNum}</text></g>`);
  o.push(TL(742, 158, t.heroL, { size: 17, lh: 23, w: 700 }));

  // ---------- exploded cartridge (top right) ----------
  const cx = 1700;
  o.push(`<path d="M${cx} 250 V345" stroke="var(--ink)" stroke-width="1.2" stroke-dasharray="6 5" marker-end="url(#arr)"/>`);
  o.push(R(cx - 88, 150, 176, 84, { c: 3, op: 0.5, stroke: 1.5 }));
  o.push(R(cx - 88, 134, 176, 16, { c: 3, op: 0.8, stroke: 1.5 }));
  for (let i = 0; i < 7; i++) o.push(`<rect x="${cx - 70 + i * 22}" y="226" width="10" height="8" fill="var(--ink)" fill-opacity=".55"/>`);
  o.push(T(cx, 184, t.cart, { size: 28, cls: 'd', a: 'middle' }));
  o.push(T(cx, 210, t.cartSub, { size: 12.5, c: 'muted', a: 'middle', cls: 'mono' }));
  o.push(T(cx, 122, t.swapNote, { size: 15, w: 700, a: 'middle' }));
  // alternatives (ghost cartridges, in a row to the left of the axis)
  o.push(T(1442, 160, t.swap, { size: 13, w: 700, c: 'muted' }));
  t.alts.forEach((a, i) => {
    const gy = 170 + i * 26;
    o.push(`<rect x="1442" y="${gy}" width="92" height="20" fill="var(--de-emphasis)" fill-opacity=".6" stroke="var(--ink)" stroke-width="1" stroke-dasharray="3 3"/>`);
    o.push(T(1488, gy + 15, a, { size: 13, w: 600, a: 'middle' }));
  });
  o.push(`<path d="M1534 190 H${cx - 88}" fill="none" stroke="var(--ink)" stroke-width="1" stroke-dasharray="3 3"/>`);

  // ---------- the hall ----------
  o.push('<g data-hero>');
  const HY = 290, HH = 500, HB = HY + HH; // roof y, height, floor y
  // outer shell (cut face)
  o.push(`<rect x="64" y="${HY}" width="1792" height="${HH}" fill="url(#hatch)" stroke="var(--ink)" stroke-width="3"/>`);
  // rooms (interior = tinted fill)
  const IY = HY + 12, IH = HH - 24;
  const rooms = [
    { x: 76, w: 220, c: 5 }, // app
    { x: 306, w: 250, c: 2 }, // framework
    { x: 566, w: 464, c: 4 }, // frontend
    { x: 1060, w: 376, c: 3 }, // gateway
    { x: 1446, w: 398, c: 1 }, // backend
  ];
  rooms.forEach((r) => {
    o.push(`<rect x="${r.x}" y="${IY}" width="${r.w}" height="${IH}" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.5"/>`);
    o.push(`<rect x="${r.x}" y="${IY}" width="${r.w}" height="${IH}" fill="${col(r.c)}" fill-opacity=".14"/>`);
  });
  // container-side ridges (corrugated)
  o.push(`<rect x="1060" y="${IY}" width="784" height="26" fill="url(#ridge)"/>`);
  // host / container signboards on the roof line
  o.push(`<rect x="76" y="${HY - 30}" width="420" height="26" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(T(90, HY - 12, t.host, { size: 15, w: 700 }));
  o.push(`<rect x="1060" y="${HY - 30}" width="326" height="26" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(T(1074, HY - 12, t.ctr, { size: 15, w: 700 }));
  // thick host/container wall label ticks
  o.push(`<path d="M1045 ${HY - 40}V${HY + 6}" stroke="var(--ink)" stroke-width="1" stroke-dasharray="4 3"/>`);

  // ---------- Room A: app ----------
  const floor = HB - 12;
  o.push(T(92, IY + 36, t.app, { size: 21, w: 800, cls: 'd' }));
  o.push(T(92, IY + 58, t.appSub, { size: 14, c: 'muted' }));
  // lamp
  o.push(`<path d="M246 ${IY}V${IY + 34}" stroke="var(--ink)" stroke-width="1.2"/><path d="M230 ${IY + 52}L246 ${IY + 34}L262 ${IY + 52}Z" fill="${col(3)}" fill-opacity=".6" stroke="var(--ink)" stroke-width="1.2"/>`);
  o.push(`<path d="M236 ${IY + 56}L226 ${IY + 130}H266L256 ${IY + 56}Z" fill="${col(3)}" fill-opacity=".12"/>`);
  // monitor with text box
  const my = 420;
  o.push(`<rect x="120" y="${my}" width="150" height="110" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.8"/>`);
  o.push(`<rect x="128" y="${my + 8}" width="134" height="94" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(`<rect x="136" y="${my + 20}" width="118" height="22" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(144, my + 37, 'ni', { size: 15, cls: 'mono', w: 700 }));
  o.push(`<rect x="162" y="${my + 24}" width="2" height="14" fill="var(--ink)"/>`);
  o.push(`<path d="M144 ${my + 60}H240M144 ${my + 72}H220M144 ${my + 84}H232" stroke="var(--ink-muted)" stroke-width="2" stroke-opacity=".5"/>`);
  o.push(`<path d="M195 ${my + 110}V${my + 126}M170 ${my + 126}H220" stroke="var(--ink)" stroke-width="2"/>`);
  // desk + keyboard + cup
  o.push(`<rect x="84" y="${floor - 150}" width="200" height="12" fill="${col(3)}" fill-opacity=".55" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(`<path d="M96 ${floor - 138}V${floor}M272 ${floor - 138}V${floor}" stroke="var(--ink)" stroke-width="3"/>`);
  o.push(`<rect x="150" y="${floor - 160}" width="70" height="10" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1.2"/>`);
  o.push(`<path d="M244 ${floor - 176}h16v26h-16z" fill="${col(1)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.2"/><path d="M252 ${floor - 182}q4 -6 0 -12" stroke="var(--ink)" fill="none" stroke-width="1.2"/>`);
  o.push(typist(120, floor, 1.15));
  o.push(`<path d="M${rooms[0].x} ${floor}H${rooms[0].x + rooms[0].w}" stroke="var(--ink)" stroke-width="2"/>`);

  // ---------- Room B: framework ----------
  o.push(T(322, IY + 36, t.fw, { size: 21, w: 800, cls: 'd' }));
  o.push(T(322, IY + 58, t.fwSub, { size: 14, c: 'muted' }));
  const fwItems = [['IBus', 'ibus-daemon'], ['fcitx5', 'fcitx5'], ['Windows TSF', 'TSF']];
  fwItems.forEach((f, i) => {
    const y = 396 + i * 94;
    o.push(R(330, y, 196, 74, { c: 2, op: 0.4 }));
    o.push(`<rect x="330" y="${y}" width="196" height="10" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
    o.push(T(344, y + 38, f[0], { size: 18, w: 700 }));
    o.push(T(344, y + 60, f[1], { size: 12.5, cls: 'mono' }));
    // tiny candidate window
    o.push(`<rect x="458" y="${y + 20}" width="56" height="46" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>`);
    o.push(`<rect x="458" y="${y + 20}" width="56" height="14" fill="${col(2)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1"/>`);
    o.push(`<path d="M464 ${y + 44}h24M464 ${y + 54}h38" stroke="var(--ink-muted)" stroke-width="2" stroke-opacity=".6"/>`);
  });

  // ---------- Room C: frontend ----------
  o.push(T(582, IY + 36, t.fe, { size: 21, w: 800, cls: 'd' }));
  const ads = [[t.adIbus, 'frontends/ibus'], [t.adFcitx, 'frontends/fcitx5'], [t.adTsf, 'frontends/tsf']];
  ads.forEach((a, i) => {
    const x = 582 + i * 148;
    o.push(R(x, 366, 136, 74, { c: 4, op: 0.4 }));
    o.push(`<rect x="${x}" y="366" width="136" height="10" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
    o.push(T(x + 10, 402, a[0], { size: lang === 'zh' ? 15 : 14.5, w: 700 }));
    o.push(T(x + 10, 424, a[1], { size: 12.5, cls: 'mono' }));
  });
  // adapters feed the core (three down-ducts)
  [650, 798, 946].forEach((x) => o.push(`<path d="M${x} 440V468" stroke="var(--ink)" stroke-width="1.6" marker-end="url(#arr)"/>`));
  // core room
  o.push(R(582, 468, 434, 150, { c: 4, op: 0.5, stroke: 2 }));
  o.push(`<rect x="582" y="468" width="434" height="10" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(598, 508, t.core, { size: lang === 'zh' ? 18 : 17, w: 800, cls: 'd' }));
  o.push(T(598, 530, t.coreSub, { size: 13, cls: 'mono' }));
  o.push(gear(930, 566, 34, 10, 3));
  o.push(gear(980, 596, 19, 8, 1));
  o.push(gear(690, 590, 18, 8, 2));
  o.push(`<path d="M720 590H760" stroke="var(--ink)" stroke-width="1.4" stroke-dasharray="3 3"/>`);
  // cli cabin (dashed)
  o.push(`<rect x="582" y="650" width="250" height="110" fill="var(--surface)" fill-opacity=".7" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="6 4"/>`);
  o.push(T(598, 684, t.cli, { size: 17, w: 700, cls: 'mono' }));
  o.push(T(598, 708, t.cliSub, { size: 13.5, c: 'muted' }));
  o.push(`<rect x="598" y="720" width="86" height="26" fill="var(--ink)" fill-opacity=".85"/>`);
  o.push(T(606, 738, '$ ni_', { size: 13, cls: 'mono', c: '#FAF6EC' }));
  o.push(walker(900, floor, 1.0, 2));
  o.push(`<path d="M${rooms[2].x} ${floor}H${rooms[2].x + rooms[2].w}" stroke="var(--ink)" stroke-width="2"/>`);
  // cli socket stub
  o.push(`<path d="M832 700H1000V582" fill="none" stroke="var(--ink)" stroke-width="1.4" stroke-dasharray="5 4"/>`);

  // ---------- partition walls ----------
  [[296, 10], [556, 10], [1030, 30], [1436, 10]].forEach(([x, w]) => o.push(wall(x, HY, w, HH)));
  // ---------- sockets (pipes) through the walls ----------
  const py = 560;
  o.push(pipeH(1000, 1100, py, 22, 2));
  o.push(pipeH(1396, 1500, py, 22, 2));
  // valve wheels on the pipes
  [[1045, py], [1441, py]].forEach(([x, y]) => o.push(`<path d="M${x} ${y - 11}V${y - 28}" stroke="var(--ink)" stroke-width="1.6"/><circle cx="${x}" cy="${y - 32}" r="7" fill="${col(1)}" fill-opacity=".6" stroke="var(--ink)" stroke-width="1.3"/>`));
  // pipe labels as signs above the pipes
  o.push(`<rect x="1074" y="${py + 28}" width="118" height="22" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(1133, py + 44, t.sock1, { size: 14, w: 700, a: 'middle', cls: 'mono' }));
  o.push(`<rect x="1296" y="${py + 28}" width="130" height="22" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(1361, py + 44, t.sock2, { size: 14, w: 700, a: 'middle', cls: 'mono' }));

  // ---------- Room D: Gateway ----------
  o.push(T(1076, IY + 38, t.gw, { size: 28, w: 800, cls: 'd' }));
  o.push(T(1214, IY + 36, t.gwSub, { size: 13, cls: 'mono' }));
  // 6 station icons in 3x2 grid (below title)
  const gx0 = 1086, gy0 = 390, gdx = 116, gdy = 68;
  const icons = [
    (x, y) => `<circle cx="${x}" cy="${y}" r="10" fill="${col(1)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.3"/><path d="M${x + 10} ${y}H${x + 24}M${x + 19} ${y}V${y + 7}" stroke="var(--ink)" stroke-width="1.5" fill="none"/>`, // key = session
    (x, y) => `<path d="M${x - 14} ${y + 8}h26M${x - 14} ${y}h26M${x - 14} ${y - 8}h26" stroke="var(--ink)" stroke-width="3" stroke-linecap="round"/><path d="M${x - 14} ${y - 8}h10" stroke="${col(4)}" stroke-width="3" stroke-linecap="round"/>`, // composition
    (x, y) => `<path d="M${x - 16} ${y}H${x - 2}L${x + 12} ${y - 10}H${x + 20}M${x - 2} ${y}L${x + 12} ${y + 10}H${x + 20}" fill="none" stroke="var(--ink)" stroke-width="2"/><circle cx="${x - 2}" cy="${y}" r="3.5" fill="${col(2)}" stroke="var(--ink)"/>`, // routing
    (x, y) => `<path d="M${x - 18} ${y}H${x - 8}L${x - 3} ${y - 11}L${x + 4} ${y + 11}L${x + 9} ${y}H${x + 20}" fill="none" stroke="${col(1)}" stroke-width="2.4" stroke-linejoin="round"/>`, // heartbeat
    (x, y) => `<rect x="${x - 10}" y="${y - 7}" width="20" height="14" fill="${col(3)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.3"/><path d="M${x - 10} ${y}H${x - 18}M${x + 10} ${y}H${x + 18}" stroke="var(--ink)" stroke-width="1.5"/><path d="M${x - 3} ${y - 5}L${x + 3} ${y + 5}" stroke="var(--ink)" stroke-width="1.3"/>`, // fuse = fallback
    (x, y) => `<path d="M${x - 14} ${y + 4}A14 14 0 1 1 ${x + 2} ${y + 14}" fill="none" stroke="var(--ink)" stroke-width="2"/><path d="M${x + 2} ${y + 14}l-8 -2l5 -7" fill="var(--ink)" stroke="var(--ink)" stroke-width="1.2"/>`, // reconnect
  ];
  t.st.forEach((s, i) => {
    const cx2 = gx0 + (i % 3) * gdx, cy2 = gy0 + Math.floor(i / 3) * gdy;
    o.push(`<rect x="${cx2 - 30}" y="${cy2 - 26}" width="104" height="62" fill="var(--bg)" fill-opacity=".7" stroke="var(--ink)" stroke-width="1"/>`);
    o.push(icons[i](cx2 + 6, cy2 - 4));
    o.push(T(cx2 + 22, cy2 + 28, s, { size: 13, w: 600, a: 'middle' }));
  });
  // paging: 5 slips
  o.push(T(1086, 642, t.page, { size: 17, w: 800, cls: 'd' }));
  o.push(T(1086, 662, t.pageSub, { size: 13 }));
  for (let i = 0; i < 5; i++) {
    const x = 1086 + i * 36;
    o.push(`<rect x="${x}" y="688" width="30" height="66" fill="${i === 0 ? col(1) : 'var(--surface-2)'}" fill-opacity="${i === 0 ? 0.55 : 0.8}" stroke="var(--ink)" stroke-width="1.3"/>`);
    o.push(T(x + 15, 712, String(i + 1), { size: 16, w: 700, a: 'middle' }));
    o.push(`<path d="M${x + 6} 728h18M${x + 6} 738h14" stroke="var(--ink-muted)" stroke-width="2" stroke-opacity=".5"/>`);
  }
  o.push(`<path d="M1272 720H1360" stroke="var(--ink)" stroke-width="1.5" marker-end="url(#arr)"/>`);
  o.push(`<rect x="1366" y="692" width="52" height="58" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.2"/>`);
  o.push(T(1392, 716, lang === 'zh' ? '第1页' : 'p. 1', { size: 13, w: 700, a: 'middle' }));
  o.push(`<path d="M1374 728h36M1374 736h28M1374 744h32" stroke="var(--ink-muted)" stroke-width="2" stroke-opacity=".6"/>`);
  o.push(`<path d="M1060 ${floor}H1436" stroke="var(--ink)" stroke-width="2"/>`);

  // ---------- Room E: backend ----------
  o.push(T(1462, IY + 38, t.be, { size: 28, w: 800, cls: 'd' }));
  o.push(T(1462, IY + 60, t.beSub, { size: 13, cls: 'mono' }));
  // rack slot (dashed outline where the cartridge sits)
  o.push(`<rect x="1612" y="346" width="176" height="84" fill="none" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="6 4"/>`);
  o.push(`<rect x="1612" y="346" width="176" height="84" fill="${col(3)}" fill-opacity=".10"/>`);
  // librime room
  o.push(R(1520, 468, 308, 232, { c: 1, op: 0.38, stroke: 1.8 }));
  o.push(`<rect x="1520" y="468" width="308" height="10" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(1536, 506, t.lib, { size: lang === 'zh' ? 16 : 15, w: 800, cls: 'd' }));
  o.push(gear(1640, 610, 46, 12, 3));
  o.push(gear(1722, 572, 28, 9, 1));
  o.push(gear(1738, 650, 22, 8, 2));
  o.push(gear(1572, 640, 20, 8, 4));
  // inlet from pipe
  o.push(`<rect x="1500" y="${py - 20}" width="20" height="40" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(`<path d="M1520 ${py}H1590" stroke="var(--ink)" stroke-width="2" stroke-dasharray="2 5" marker-end="url(#arr)"/>`);
  // ducts down to data
  o.push(`<path d="M1570 700V${HB + 8}M1778 700V${HB + 8}" stroke="var(--ink)" stroke-width="10" opacity=".25"/>`);
  o.push(walker(1800, floor, 1.0, 1));
  o.push(`<path d="M1446 ${floor}H1844" stroke="var(--ink)" stroke-width="2"/>`);

  // ---------- ground + basement ----------
  o.push(`<rect x="64" y="${HB}" width="1792" height="22" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1.5"/>`);
  // shared dir crate (straddles host/container, under the thick wall)
  const cy0 = 826;
  o.push(`<rect x="940" y="${cy0}" width="520" height="86" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(`<rect x="940" y="${cy0}" width="520" height="86" fill="${col(3)}" fill-opacity=".32"/>`);
  for (let i = 1; i < 6; i++) o.push(`<line x1="${940 + i * 86.7}" y1="${cy0}" x2="${940 + i * 86.7}" y2="${cy0 + 86}" stroke="var(--ink)" stroke-width="1" stroke-opacity=".35"/>`);
  o.push(`<rect x="954" y="${cy0 + 12}" width="492" height="38" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(1200, cy0 + 38, t.dir, { size: 16, w: 700, a: 'middle', cls: 'mono' }));
  o.push(T(1200, cy0 + 74, t.dirSub, { size: 13.5, a: 'middle' }));
  // risers (conduits through the walls) from crate to pipes
  [1045, 1441].forEach((x) => o.push(`<path d="M${x} ${cy0}V${py + 12}" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="5 4"/>`));
  // data cylinders under backend
  const cyl = (x, y, w, h, c, lab, sub) => `<ellipse cx="${x + w / 2}" cy="${y + h}" rx="${w / 2}" ry="12" fill="${col(c)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1.5"/>
<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${col(c)}" fill-opacity=".38" stroke="none"/>
<path d="M${x} ${y}V${y + h}M${x + w} ${y}V${y + h}" stroke="var(--ink)" stroke-width="1.5"/>
<ellipse cx="${x + w / 2}" cy="${y}" rx="${w / 2}" ry="12" fill="${col(c)}" fill-opacity=".62" stroke="var(--ink)" stroke-width="1.5"/>
${T(x + w / 2, y + 34, lab, { size: 14, w: 700, a: 'middle' })}${T(x + w / 2, y + 52, sub, { size: 12.5, a: 'middle' })}`;
  o.push(cyl(1490, 830, 150, 70, 4, t.data, t.dataSub));
  o.push(cyl(1690, 830, 150, 70, 5, t.vol, t.volSub));

  // ---------- callout numbers on parts ----------
  o.push(callout(1, 120, 420, 5));
  o.push(callout(2, 566 + 14, 466, 4));
  o.push(callout(3, 1056, py + 39, 2));
  o.push(callout(4, 1424, 330, 3));
  o.push(callout(5, 1788, 346, 1));
  o.push(callout(6, 1478, cy0 - 14, 3));

  o.push('</g>');
  // ---------- caption strip ----------
  const caps = [t.c1, t.c2, t.c3, t.c4, t.c5, t.c6];
  const ccols = [5, 4, 2, 3, 1, 3];
  const cwx = 64, cwid = 298;
  o.push(`<path d="M64 926H1856" stroke="var(--ink)" stroke-width="1"/>`);
  caps.forEach((c, i) => o.push(caption(cwx + i * cwid, 940, i + 1, ccols[i], c[0], c[1], { size: 14.5, lh: 20 })));
  o.push(T(64, 1043, t.foot, { size: 12.5, c: 'muted' }));

  return doc({ title: t.title, lang, W, H, body: o.join('\n'), comment: 'Composition: Big Object (cutaway hall). Design language: cutaway.' });
}

for (const lang of ['zh', 'en']) write(`out/mini-architecture.${lang}.html`, build(lang));
console.log('built mini-architecture');
