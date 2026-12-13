// Plate: mini-install-flow. Story angle (recommended): "one command, four stations, and one step left for you".
// Composition: Big Object (a long conveyor hall: the install script rides the belt through four bays; a dashed fifth bay is yours).
// Design language: cutaway.
import { doc, T, TL, R, wall, callout, leader, gear, walker, placard, frame, caption, write, col } from './lib.mjs';
import { container, clock, refresh } from './helpers-overview.mjs';

const W = 1920, H = 1080;
const PAPER = '#FAF6EC';

const S = {
  zh: {
    tag: '剖面图 · 一条命令装好',
    title: ['一条命令,', '装好拼说mini'], stand: ['Linux 上的一键脚本依次做这四件事,', '第五件要你自己来。'],
    heroL: ['个步骤,', '依次做完'],
    roof: '在你的 Linux 机器上',
    bays: ['检查容器运行时', '拉镜像并启动', '装输入法前端', '装好脚本本身', '之后你来做'],
    podSub: 'rootless', dockSub: '守护进程运行中', or: '或',
    clock: ['第一次启动', '要部署方案,', '可能要一两分钟'], gwBox: 'Gateway', beBox: '万象后端', beSub: '数据已在镜像里',
    cond: ['有 fcitx5', '否则有 IBus', '指定:'], noneL: '只装后端', node: ['选哪个', '前端?'],
    srcA: 'Fedora · COPR', srcB: 'Debian · Ubuntu · APT',
    paperH: '每条命令先打印', paperL: ['$ sudo …', '$ sudo …'],
    useThen: '之后可用:',
    no1: ['脚本不会重启', '你的输入法'], todo1: ['让 fcitx5 或', 'IBus 重新加载'], todo2: ['把「Pinshuo mini」', '加进输入法列表'],
    lens: ['只打印命令,', '不改动任何东西'],
    caps: [
      ['检查容器运行时', ['podman 或 docker 都行,', '不需要 podman.socket 或 compose。', '两个都装时用 podman;', '想用 docker 加 --runtime docker。']],
      ['拉镜像并启动', ['拉取 Gateway 和万象后端的', '镜像并启动。万象数据已在镜像里;', '第一次启动要部署方案,', '可能要一两分钟。']],
      ['装输入法前端', ['有 fcitx5 装 pinshuo-mini-fcitx5,', '否则有 IBus 装 pinshuo-mini-ibus。', 'Fedora 走 COPR,Debian/Ubuntu 走 APT。', '用 sudo,每条命令执行前先打印。']],
      ['装好脚本本身', ['脚本把自己装到', '~/.local/bin/pinshuo-mini,', '之后可用 status、doctor、', 'down、update、uninstall。']],
      ['之后你来做', ['脚本不会重启输入法。', '让 fcitx5 或 IBus 重新加载,', '再把「Pinshuo mini」', '加进输入法列表。']],
    ],
    foot: '依据:README「Linux:一条命令」  ·  示意图',
  },
  en: {
    tag: 'CROSS-SECTION · ONE COMMAND',
    title: ['One command to', 'install Pinshuo mini'], stand: ['The one-line script on Linux does these four', 'things in order. The fifth is yours.'],
    heroL: ['steps,', 'in order'],
    roof: 'On your Linux machine',
    bays: ['Check the runtime', 'Pull images, start', 'Install the frontend', 'Install the script', 'Then it is on you'],
    podSub: 'rootless', dockSub: 'daemon running', or: 'or',
    clock: ['First start', 'deploys schema:', 'a minute or two'], gwBox: 'Gateway', beBox: 'Wanxiang backend', beSub: 'data in the image',
    cond: ['fcitx5 found', 'else IBus found', 'choose:'], noneL: 'backend only', node: ['which', 'frontend?'],
    srcA: 'Fedora · COPR', srcB: 'Debian · Ubuntu · APT',
    paperH: 'each command prints first', paperL: ['$ sudo …', '$ sudo …'],
    useThen: 'then use:',
    no1: ['The script does not', 'restart your input method'], todo1: ['Reload fcitx5', 'or IBus'], todo2: ['Add “Pinshuo mini”', 'to the input method list'],
    lens: ['prints commands,', 'changes nothing'],
    caps: [
      ['Check the runtime', ['podman or docker will do; no', 'podman.socket or compose needed.', 'Both installed: podman is used;', 'add --runtime docker to switch.']],
      ['Pull images, start', ['Pulls the Gateway and Wanxiang', 'backend images and starts them.', 'Data is in the image; the first', 'start deploys the schema (a minute or two).']],
      ['Install the frontend', ['fcitx5 present: pinshuo-mini-fcitx5;', 'else IBus: pinshuo-mini-ibus.', 'COPR on Fedora, APT on Debian/Ubuntu.', 'Uses sudo; each command prints first.']],
      ['Install the script', ['It installs itself to', '~/.local/bin/pinshuo-mini; then use', 'status, doctor, down, update,', 'uninstall.']],
      ['Then it is on you', ['The script does not restart your', 'input method. Reload fcitx5 or IBus', 'and add “Pinshuo mini” to the', 'input method list.']],
    ],
    foot: 'Source: README “Linux: one command”  ·  Schematic',
  },
};

function build(lang) {
  const t = S[lang];
  const o = [];
  o.push(frame(W, H, t.tag));

  // ---------- placard + hero ----------
  o.push(placard(64, 64, 860, 184));
  o.push(T(92, 112, t.title[0], { size: lang === 'zh' ? 40 : 34, cls: 'd' }));
  o.push(T(92, 156, t.title[1], { size: lang === 'zh' ? 40 : 34, cls: 'd' }));
  o.push(TL(92, 196, t.stand, { size: 16.5, lh: 22, c: 'muted' }));
  o.push(`<line x1="520" y1="84" x2="520" y2="228" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(`<text x="610" y="214" font-size="168" class="d" text-anchor="middle" style="fill:var(--chart-1)">4</text>`);
  o.push(TL(690, 158, t.heroL, { size: 18, lh: 24, w: 700 }));

  // ---------- terminal ----------
  o.push(`<rect x="1300" y="80" width="556" height="156" fill="var(--ink)" stroke="var(--ink)" stroke-width="2"/>`);
  o.push(`<rect x="1300" y="80" width="556" height="22" fill="#4a483f"/>`);
  [0, 1, 2].forEach((i) => o.push(`<circle cx="${1316 + i * 16}" cy="91" r="4" fill="${PAPER}" fill-opacity=".6"/>`));
  const term = ['$ bash pinshuo-mini.sh install', '\u00a0\u00a0\u00a0\u00a0--runtime docker', '\u00a0\u00a0\u00a0\u00a0--frontend fcitx5|ibus|none', '\u00a0\u00a0\u00a0\u00a0--autostart\u00a0\u00a0\u00a0--dry-run'];
  term.forEach((l, i) => o.push(T(1320, 132 + i * 28, l, { size: 17, w: i === 0 ? 700 : 400, c: PAPER, cls: 'mono' })));

  // ---------- dry-run lens ----------
  o.push(`<circle cx="1130" cy="158" r="76" fill="var(--surface)" stroke="var(--ink)" stroke-width="2"/>`);
  o.push(`<circle cx="1130" cy="158" r="68" fill="none" stroke="var(--ink)" stroke-width="0.8"/>`);
  o.push(T(1130, 148, '--dry-run', { size: 17, w: 700, a: 'middle', cls: 'mono' }));
  o.push(TL(1130, 174, t.lens, { size: 14, lh: 19, a: 'middle' }));

  // ---------- hall ----------
  const HY = 300, HH = 500, IY = HY + 12, IH = HH - 24, BY = 690;
  o.push(`<rect x="76" y="${HY - 30}" width="${lang === 'zh' ? 230 : 250}" height="26" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(T(90, HY - 12, t.roof, { size: 15, w: 700 }));
  o.push('<g data-hero>');
  o.push(`<rect x="64" y="${HY}" width="1792" height="${HH}" fill="url(#hatch)" stroke="var(--ink)" stroke-width="3"/>`);
  const bays = [
    { x: 76, w: 340, c: 2 }, { x: 426, w: 380, c: 3 }, { x: 816, w: 500, c: 4 }, { x: 1326, w: 280, c: 5 }, { x: 1616, w: 228, c: 1, dash: true },
  ];
  bays.forEach((b) => {
    o.push(`<rect x="${b.x}" y="${IY}" width="${b.w}" height="${IH}" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.5"${b.dash ? ' stroke-dasharray="7 5"' : ''}/>`);
    o.push(`<rect x="${b.x}" y="${IY}" width="${b.w}" height="${IH}" fill="${col(b.c)}" fill-opacity="${b.dash ? 0.07 : 0.15}"/>`);
  });
  bays.forEach((b, i) => {
    o.push(T(b.x + 40, IY + 34, t.bays[i], { size: lang === 'zh' ? 24 : 22, cls: 'd' }));
  });

  // belt
  o.push(`<rect x="76" y="${BY}" width="1768" height="18" fill="var(--surface-2)" stroke="var(--ink)" stroke-width="1.6"/>`);
  for (let x = 88; x < 1840; x += 24) o.push(`<circle cx="${x}" cy="${BY + 9}" r="4.5" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>`);
  for (let x = 300; x < 1800; x += 170) o.push(`<path d="M${x} ${BY - 8}l10 8l-10 8" fill="none" stroke="var(--ink)" stroke-width="1.6"/>`);
  // machinery below belt
  [246, 616, 1066, 1466].forEach((x, i) => {
    o.push(gear(x, 752, 30, 10, [2, 3, 4, 5][i]));
    o.push(gear(x + 48, 770, 16, 8, 1));
    o.push(`<path d="M${x - 30} 752H${x - 90}M${x + 64} 770H${x + 120}" stroke="var(--ink)" stroke-width="1.2" stroke-dasharray="4 4"/>`);
  });

  // ---------- B1: runtime ----------
  const b1 = bays[0];
  o.push(`<circle cx="${b1.x + 262}" cy="${IY + 82}" r="15" fill="${col(4)}" fill-opacity=".6" stroke="var(--ink)" stroke-width="1.5"/><path d="M${b1.x + 254} ${IY + 82}l6 7l11 -13" fill="none" stroke="var(--ink)" stroke-width="2.4"/>`);
  [['podman', t.podSub, 0], ['docker', t.dockSub, 1]].forEach(([n, sub, i]) => {
    const x = 100 + i * 158, y = 424, w = 128;
    o.push(`<rect x="${x}" y="${y}" width="${w}" height="${BY - y}" fill="${col(2)}" fill-opacity=".32" stroke="var(--ink)" stroke-width="1.8"/>`);
    o.push(`<rect x="${x + 10}" y="${y + 10}" width="${w - 20}" height="${BY - y - 10}" fill="var(--bg)" fill-opacity=".55" stroke="var(--ink)" stroke-width="1.2"/>`);
    o.push(`<rect x="${x}" y="${y}" width="${w}" height="9" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
    o.push(T(x + w / 2, y + 44, n, { size: 18, w: 700, a: 'middle', cls: 'mono' }));
    o.push(T(x + w / 2, y + 66, sub, { size: 13, a: 'middle' }));
    o.push(`<circle cx="${x + w - 24}" cy="${y + 150}" r="5" fill="var(--ink)"/>`);
  });
  o.push(T(243, 540, t.or, { size: 15, w: 700, a: 'middle', c: 'ink' }));
  o.push(walker(296, BY, 1.15, 2));

  // package (the script) at start of the belt
  o.push(R(90, 634, 118, 56, { c: 'surface-2', op: 1 }));
  o.push(`<path d="M149 656V690" stroke="var(--ink)" stroke-width="1"/><rect x="138" y="668" width="22" height="12" fill="${col(1)}" fill-opacity=".5" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(T(149, 650, 'pinshuo-mini.sh', { size: 12.5, a: 'middle', cls: 'mono', w: 700 }));

  // ---------- B2: pull + start ----------
  const b2 = bays[1];
  o.push(`<rect x="${b2.x + 12}" y="${IY + 62}" width="${b2.w - 24}" height="9" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(`<rect x="${b2.x + 232}" y="${IY + 56}" width="34" height="16" fill="${col(3)}" fill-opacity=".6" stroke="var(--ink)" stroke-width="1.3"/>`);
  o.push(`<path d="M${b2.x + 249} ${IY + 72}V${IY + 128}" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push(container(b2.x + 190, IY + 128, 148, 120, 1, t.beBox, lang === 'zh' ? 17 : 14));
  o.push(T(b2.x + 264, IY + 238, t.beSub, { size: 12.5, a: 'middle' }));
  o.push(`<path d="M${b2.x + 190} ${IY + 128}L${b2.x + 249} ${IY + 76}L${b2.x + 338} ${IY + 128}" fill="none" stroke="var(--ink)" stroke-width="1"/>`);
  o.push(container(b2.x + 34, BY - 118, 150, 118, 3, t.gwBox, 17));
  o.push(clock(b2.x + 38, IY + 170, 26));
  o.push(TL(b2.x + 74, IY + 166, t.clock, { size: 13.5, lh: 18 }));
  o.push(`<path d="M${b2.x + 264} ${IY + 262}V${BY - 130}" stroke="var(--ink)" stroke-width="1.2" stroke-dasharray="4 4" marker-end="url(#arr)"/>`);
  o.push(`<rect x="${b2.x + 190}" y="${BY - 118}" width="148" height="118" fill="${col(1)}" fill-opacity=".08" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="6 4"/>`);

  // ---------- B3: frontend ----------
  const b3 = bays[2];
  const nx = b3.x + 100, ny = IY + 188;
  o.push(TL(b3.x + 16, ny - 4, t.node, { size: 14, lh: 18, w: 700 }));
  o.push(`<circle cx="${nx}" cy="${ny}" r="9" fill="${col(4)}" fill-opacity=".6" stroke="var(--ink)" stroke-width="1.5"/>`);
  const rows = [[ny - 56, 'pinshuo-mini-fcitx5', t.cond[0]], [ny, 'pinshuo-mini-ibus', t.cond[1]], [ny + 56, '--frontend none', t.noneL]];
  rows.forEach(([y, name, cond], i) => {
    o.push(`<path d="M${nx + 9} ${ny}H${nx + 30}V${y}H${nx + 150}" fill="none" stroke="var(--ink)" stroke-width="1.6" marker-end="url(#arr)"/>`);
    o.push(T(nx + 38, y - 6, cond, { size: 13.5, w: 600 }));
    o.push(R(nx + 156, y - 18, 204, 36, { c: 4, op: i === 2 ? 0.25 : 0.5, dash: i === 2 ? '5 4' : '' }));
    o.push(T(nx + 156 + 102, y + 5, i === 2 ? name : name, { size: 15, w: 700, a: 'middle', cls: 'mono' }));
  });
  // repo shelves
  o.push(R(b3.x + 16, BY - 122, 196, 26, { c: 'surface', op: 1 }));
  o.push(T(b3.x + 28, BY - 104, t.srcA, { size: 14, w: 600 }));
  o.push(R(b3.x + 16, BY - 86, 196, 26, { c: 'surface', op: 1 }));
  o.push(T(b3.x + 28, BY - 68, t.srcB, { size: 14, w: 600 }));
  // printer + paper
  o.push(`<rect x="1104" y="584" width="164" height="${BY - 584 - 40}" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.3"/>`);
  o.push(T(1186, 603, t.paperH, { size: 12.5, w: 700, a: 'middle' }));
  o.push(T(1118, 624, t.paperL[0], { size: 13, cls: 'mono' }));
  o.push(T(1118, 642, t.paperL[1], { size: 13, cls: 'mono' }));
  o.push(R(1102, BY - 40, 168, 40, { c: 'ink', op: 0.88, stroke: 1.5 }));
  o.push(`<rect x="1112" y="${BY - 30}" width="60" height="6" fill="${PAPER}" fill-opacity=".7"/><circle cx="1246" cy="${BY - 20}" r="5" fill="${col(4)}"/>`);

  // ---------- B4: script into bin ----------
  const b4 = bays[3];
  o.push(R(b4.x + 16, IY + 56, 248, 30, { c: 'surface', op: 1 }));
  o.push(T(b4.x + 28, IY + 77, '~/.local/bin/pinshuo-mini', { size: 14, w: 700, cls: 'mono' }));
  o.push(`<path d="M${b4.x + 24} ${IY + 108}h34l12 12v44h-46z" fill="var(--surface)" stroke="var(--ink)" stroke-width="1.5"/><path d="M${b4.x + 58} ${IY + 108}v12h12" fill="none" stroke="var(--ink)" stroke-width="1.2"/>`);
  o.push(T(b4.x + 47, IY + 148, 'sh', { size: 14, w: 700, a: 'middle', cls: 'mono' }));
  o.push(T(b4.x + 96, IY + 126, t.useThen, { size: 14, w: 700 }));
  ['status', 'doctor', 'down', 'update', 'uninstall'].forEach((c, i) => {
    const x = b4.x + 16 + (i % 2) * 124, y = IY + 190 + Math.floor(i / 2) * 36;
    o.push(R(x, y, 112, 26, { c: 5, op: 0.35 }));
    o.push(T(x + 56, y + 18, c, { size: 14, w: 600, a: 'middle', cls: 'mono' }));
  });
  o.push(walker(b4.x + 226, BY, 1.1, 3));

  // ---------- B5: yours ----------
  const b5 = bays[4];
  o.push(`<circle cx="${b5.x + 114}" cy="${IY + 112}" r="30" fill="none" stroke="var(--ink)" stroke-width="2" stroke-dasharray="6 4"/>`);
  o.push(refresh(b5.x + 114, IY + 112, 16));
  o.push(`<path d="M${b5.x + 92} ${IY + 134}L${b5.x + 136} ${IY + 90}" stroke="${col(1)}" stroke-width="3.5"/>`);
  o.push(TL(b5.x + 114, IY + 172, t.no1, { size: 14, lh: 19, a: 'middle', w: 700 }));
  o.push(`<rect x="${b5.x + 16}" y="${IY + 208}" width="16" height="16" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="3 2"/>`);
  o.push(TL(b5.x + 42, IY + 222, t.todo1, { size: 14, lh: 19 }));
  o.push(`<rect x="${b5.x + 16}" y="${IY + 270}" width="16" height="16" fill="var(--bg)" stroke="var(--ink)" stroke-width="1.5" stroke-dasharray="3 2"/>`);
  o.push(TL(b5.x + 42, IY + 284, t.todo2, { size: 14, lh: 19 }));
  o.push(walker(b5.x + 200, BY, 1.1, 1));

  // partitions
  [[416, 10], [806, 10], [1316, 10], [1606, 10]].forEach(([x, w]) => o.push(wall(x, HY, w, HH)));
  o.push(`<rect x="64" y="${HY + HH}" width="1792" height="20" fill="url(#hatch)" stroke="var(--ink)" stroke-width="1.5"/>`);
  o.push('</g>');

  o.push(`<path d="M1130 234V268H1304V603H1270" fill="none" stroke="var(--ink)" stroke-width="1.2" stroke-dasharray="5 4"/><circle cx="1270" cy="603" r="4" fill="var(--bg)" stroke="var(--ink)" stroke-width="1"/>`);
  // callouts on bays
  [2, 3, 4, 5, 1].forEach((c, i) => o.push(callout(i + 1, bays[i].x + 22, IY + 25, c)));

  // captions
  const cw = 358;
  o.push(`<path d="M64 868H1856" stroke="var(--ink)" stroke-width="1"/>`);
  [2, 3, 4, 5, 1].forEach((c, i) => o.push(caption(64 + i * cw, 884, i + 1, c, t.caps[i][0], t.caps[i][1], { size: 14.5, lh: 20 })));
  o.push(T(64, 1034, t.foot, { size: 12.5, c: 'muted' }));

  return doc({ title: t.title.join(' '), lang, W, H, body: o.join('\n'), comment: 'Story: one command, four stations, one step for you. Composition: Big Object (conveyor hall). Design language: cutaway.' });
}

for (const lang of ['zh', 'en']) write(`out/mini-install-flow.${lang}.html`, build(lang));
console.log('built mini-install-flow');
