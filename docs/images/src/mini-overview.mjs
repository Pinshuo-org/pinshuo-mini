// Plate: mini-overview. Story angle (recommended): "five floors, one path: a keystroke drops from your app to the engine".
// Composition: Big Object (vertical cross-section tower). Design language: cutaway.
import { doc, T, TL, R, wall, callout, leader, gear, typist, walker, placard, frame, caption, write, col } from './lib.mjs';
import { icons, cabin, cyl, pipeV } from './helpers-overview.mjs';

const W = 1080, H = 1080;

const S = {
  zh: {
    title: '拼说mini 概览', tag: '剖面图 · 自上而下',
    stand: ['一次打字从你的应用往下走:', '框架 → 前端 → Gateway → 后端。'],
    stats: [['3', ['前端框架', 'IBus · fcitx5 · TSF']], ['1', ['拼音引擎', '万象']], ['0', ['语音', '不做']]],
    br1: ['装在你的', '系统里'], br2: ['后台以', '容器运行'],
    f: ['你打字的应用', '输入法框架', '拼说mini 前端', 'Gateway', '万象拼音后端'],
    appSub: '文本框', cab: [['IBus', 'Linux'], ['fcitx5', 'Linux'], ['TSF', 'Windows']],
    ad: ['IBus 适配层', 'fcitx5 适配层', 'TSF 适配层'], core: '前端核心(框架无关)',
    st: [['会话'], ['翻页'], ['选词'], ['健康检查'], ['超时降级']],
    lib: 'librime', data: '万象方案',
    caps: [
      ['你打字的应用', ['文本框里按下的键,', '先交给系统里的', '输入法框架。']],
      ['输入法框架', ['Linux 上是 IBus 或 fcitx5,', 'Windows 上是 TSF。', '候选显示在框架', '自带的候选窗里。']],
      ['拼说mini 前端', ['装在系统里的输入法:', '每个框架一个适配层,', '共用一个前端核心。']],
      ['Gateway', ['会话、翻页、选词、', '健康检查、超时降级。', '后端出问题时,', '前端不会一直等。']],
      ['万象拼音后端', ['librime 驱动万象方案,', '只接这一个引擎。', 'Gateway 和后端在后台', '以容器运行。']],
    ],
    chips: [['只做拼音', 120], ['不做语音', 120], ['引擎只接一个', 150], ['候选用各框架自带的候选窗', 250]],
    roof: '剖面 A–A′ · 自上而下',
    foot: '依据:README「结构」· docs/architecture.md  ·  示意图',
  },
  en: {
    title: 'Pinshuo mini at a glance', tag: 'CROSS-SECTION · TOP TO BOTTOM',
    stand: ['One keystroke drops from your app:', 'framework → frontend → Gateway → backend.'],
    stats: [['3', ['frontends', 'IBus · fcitx5 · TSF']], ['1', ['pinyin engine', 'Wanxiang']], ['0', ['voice', 'not included']]],
    br1: ['installed in', 'your system'], br2: ['running as', 'containers'],
    f: ['The app you type in', 'Input method framework', 'Pinshuo mini frontend', 'Gateway', 'Wanxiang backend'],
    appSub: 'text box', cab: [['IBus', 'Linux'], ['fcitx5', 'Linux'], ['TSF', 'Windows']],
    ad: ['IBus adapter', 'fcitx5 adapter', 'TSF adapter'], core: 'Frontend core (framework-free)',
    st: [['sessions'], ['paging'], ['selection'], ['health', 'checks'], ['timeout', 'fallback']],
    lib: 'librime', data: 'Wanxiang',
    caps: [
      ['The app you type in', ['Keys pressed in a text box go', 'to the input method framework', 'on your system.']],
      ['Input method framework', ['IBus or fcitx5 on Linux, TSF on', 'Windows. Candidates appear in', "the framework's own window."]],
      ['Pinshuo mini frontend', ['The input method on your system:', 'one adapter per framework,', 'one shared frontend core.']],
      ['Gateway', ['Sessions, paging, selection,', 'health checks, timeout fallback.', 'If the backend stalls, the', 'frontend does not hang.']],
      ['Wanxiang backend', ['librime runs the Wanxiang schema:', 'the only engine connected.', 'Gateway and backend run as', 'containers in the background.']],
    ],
    chips: [['Pinyin only', 130], ['No voice', 110], ['One engine', 130], ["Candidates in each framework's own window", 340]],
    roof: 'SECTION A–A′ · TOP TO BOTTOM',
    foot: 'Sources: README “Structure” · docs/architecture.md  ·  Schematic',
  },
};

function build(lang) {
  const t = S[lang];
  const o = [];
  o.push(frame(W, H, ''));

  // ---------- placard + stats ----------
  o.push(placard(56, 56, 968, 134));
  o.push(T(84, 110, t.title, { size: lang === 'zh' ? 46 : 38, cls: 'd' }));
  o.push(TL(84, 144, t.stand, { size: 17, lh: 24, c: 'muted' }));
  o.push(`<line x1="606" y1="76" x2="606" y2="170" stroke="var(--ink)" stroke-width="1"/>`);
  t.stats.forEach((s, i) => {
    const cx = 680 + i * 130;
    o.push(T(cx, 126, s[0], { size: 64, cls: 'd', a: 'middle' }));
    o.push(T(cx, 150, s[1][0], { size: 14, w: 700, a: 'middle' }));
    o.push(T(cx, 168, s[1][1], { size: 12.5, c: 'muted', a: 'middle' }));
  });

  // ---------- tower ----------
  const TX = 170, TY = 250, TW = 530, PITCH = 134, FH = 122, IX = TX + 12, IW = TW - 24;
  const fy = (i) => TY + 12 + i * PITCH;
  o.push(`<rect x="${TX}" y="${TY - 30}" width="${lang === 'zh' ? 200 : 290}" height="26" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(T(TX + 12, TY - 12, t.roof, { size: 14, w: 700 }));
  o.push('<g data-hero>');
  o.push(`<rect x="${TX}" y="${TY}" width="${TW}" height="682" fill="url(#hatch)" stroke="var(--ink)" stroke-width="3"/>`);
  const tints = [5, 2, 4, 3, 1];
  tints.forEach((c, i) => {
    o.push(`<rect x="${IX}" y="${fy(i)}" width="${IW}" height="${FH}" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.5"/>`);
    o.push(`<rect x="${IX}" y="${fy(i)}" width="${IW}" height="${FH}" fill="${col(c)}" fill-opacity=".16"/>`);
  });
  // container ridges on the two lower floors
  o.push(`<rect x="${IX}" y="${fy(3)}" width="${IW}" height="14" fill="url(#ridge)"/><rect x="${IX}" y="${fy(4)}" width="${IW}" height="14" fill="url(#ridge)"/>`);
  const LX = 226;
  t.f.forEach((n, i) => o.push(T(LX, fy(i) + 30, n, { size: i === 3 ? 26 : (lang === 'zh' ? 24 : 21), cls: 'd' })));

  // floor 0: app
  const f0 = fy(0), fl0 = f0 + FH;
    o.push(`<rect x="240" y="${f0 + 38}" width="92" height="62" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.8"/>`);
  o.push(`<rect x="247" y="${f0 + 45}" width="78" height="48" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(`<rect x="252" y="${f0 + 52}" width="68" height="14" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(256, f0 + 63, 'ni', { size: 12, cls: 'mono', w: 700 }));
  o.push(`<rect x="272" y="${f0 + 54}" width="1.6" height="10" fill="var(--ink)"/><path d="M252 ${f0 + 76}H312M252 ${f0 + 84}H300" stroke="var(--ink-muted)" stroke-width="2" stroke-opacity=".5"/>`);
  o.push(`<path d="M286 ${f0 + 100}V${f0 + 106}M268 ${f0 + 106}H304" stroke="var(--ink)" stroke-width="2"/>`);
  o.push(`<rect x="226" y="${fl0 - 24}" width="124" height="9" fill="${col(3)}" fill-opacity=".55" stroke="var(--ink)" stroke-width="1.4"/><path d="M234 ${fl0 - 15}V${fl0}M342 ${fl0 - 15}V${fl0}" stroke="var(--ink)" stroke-width="2.5"/>`);
  o.push(`<rect x="262" y="${fl0 - 31}" width="42" height="7" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(typist(212, fl0, 0.82));
  o.push(`<path d="M${IX} ${fl0}H${IX + IW}" stroke="var(--ink)" stroke-width="2"/>`);

  // floor 1: framework cabins
  const f1 = fy(1);
  [0, 1, 2].forEach((i) => {
    const x = 200 + i * 164;
    o.push(cabin(x, f1 + 54, 150, 60, t.cab[i][0], 2, 16));
    o.push(T(x + 10, f1 + 54 + 52, t.cab[i][1], { size: 12.5 }));
  });

  // floor 2: frontend
  const f2 = fy(2);
  t.ad.forEach((a, i) => {
    const x = 200 + i * 160;
    o.push(R(x, f2 + 46, 150, 28, { c: 4, op: 0.4 }));
    o.push(T(x + 10, f2 + 65, a, { size: 14, w: 700 }));
    o.push(`<path d="M${x + 75} ${f2 + 74}V${f2 + 82}" stroke="var(--ink)" stroke-width="1.5" marker-end="url(#arr)"/>`);
  });
  o.push(R(200, f2 + 84, 470, 32, { c: 4, op: 0.5, stroke: 1.8 }));
  o.push(T(214, f2 + 106, t.core, { size: 15, w: 800, cls: 'd' }));
  o.push(gear(590, f2 + 100, 18, 9, 3));
  o.push(gear(556, f2 + 106, 10, 7, 1));

  // floor 3: Gateway
  const f3 = fy(3);
  o.push(T(344, f3 + 34, 'gateway/', { size: 13, cls: 'mono' }));
  const ic = [icons.session, icons.paging, icons.select, icons.health, icons.fuse];
  t.st.forEach((lab, i) => {
    const x = 200 + i * 98, y = f3 + 52;
    o.push(`<rect x="${x}" y="${y}" width="90" height="64" fill="var(--bg)" fill-opacity=".75" stroke="var(--ink)" stroke-width="1"/>`);
    o.push(ic[i](x + 45, y + 20));
    if (lab.length === 1) o.push(T(x + 45, y + 54, lab[0], { size: 13, w: 600, a: 'middle' }));
    else {
      o.push(T(x + 45, y + 44, lab[0], { size: 12.5, w: 600, a: 'middle' }));
      o.push(T(x + 45, y + 58, lab[1], { size: 12.5, w: 600, a: 'middle' }));
    }
  });

  // floor 4: backend
  const f4 = fy(4);
  o.push(T(LX, f4 + 56, 'librime + ' + (lang === 'zh' ? '万象方案' : 'Wanxiang schema'), { size: 14 }));
  o.push(gear(420, f4 + 92, 24, 10, 3));
  o.push(gear(462, f4 + 76, 15, 8, 1));
  o.push(gear(470, f4 + 108, 11, 7, 2));
  o.push(T(388, f4 + 98, t.lib, { size: 13, cls: 'mono', a: 'end' }));
  o.push(cyl(560, f4 + 60, 108, 44, 5, t.data, '', 13));
  o.push(`<path d="M492 ${f4 + 90}H550" stroke="var(--ink)" stroke-width="1.4" stroke-dasharray="3 3" marker-end="url(#arr)"/>`);

  // slabs: down-pipes
  [0, 1, 2, 3].forEach((i) => {
    const top = fy(i) + FH;
    o.push(pipeV(650, top - 4, top + 16, i === 2 || i === 3 ? 2 : 2, 16));
    o.push(`<path d="M642 ${top + 17}L658 ${top + 17}L650 ${top + 28}Z" fill="var(--ink)"/>`);
  });
  o.push('</g>');
  // ground
  o.push(`<rect x="64" y="932" width="936" height="20" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(walker(124, 932, 1.0, 2));

  // brackets
  const brk = (y1, y2, lines) => {
    o.push(`<path d="M168 ${y1}H158V${y2}H168" fill="none" stroke="var(--ink)" stroke-width="1.6"/>`);
    o.push(TL(64, (y1 + y2) / 2 - 6, lines, { size: 15, lh: 20, w: 700 }));
  };
  brk(fy(0), fy(2) + FH, t.br1);
  brk(fy(3), fy(4) + FH, t.br2);

  // callouts + captions
  const cc = [5, 2, 4, 3, 1];
  cc.forEach((c, i) => {
    o.push(callout(i + 1, 200, fy(i) + 22, c));
    const y0 = fy(i) + 6;
    o.push(leader([[742, y0 + 11], [692, y0 + 11]]));
    o.push(caption(742, y0, i + 1, c, t.caps[i][0], t.caps[i][1], { size: 14.5, lh: 20, leadSize: 15.5 }));
  });

  // chips
  let cx = 64;
  t.chips.forEach(([s, w]) => {
    o.push(`<rect x="${cx}" y="968" width="${w}" height="34" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.5"/>`);
    o.push(T(cx + w / 2, 991, s, { size: 15, w: 700, a: 'middle' }));
    cx += w + 14;
  });
  o.push(T(64, 1048, t.foot, { size: 12.5, c: 'muted' }));

  return doc({ title: t.title, lang, W, H, body: o.join('\n'), comment: 'Story: five floors, one path. Composition: Big Object (vertical cutaway tower). Design language: cutaway.' });
}

for (const lang of ['zh', 'en']) write(`out/mini-overview.${lang}.html`, build(lang));
console.log('built mini-overview');
