// 用法:node convert.mjs <名字> <画布宽度>  ->  ../<名字>.{zh,en}.avif(宽度为画布的 1.5 倍)
import sharp from 'sharp';
import { statSync } from 'node:fs';
const [name, W] = [process.argv[2], Number(process.argv[3])];
for (const l of ['zh', 'en']) {
  const out = `../${name}.${l}.avif`;
  await sharp(`out/${name}.${l}.png`).resize({ width: Math.round(W * 1.5) }).avif({ quality: 58, effort: 6 }).toFile(out);
  console.log(out, (statSync(out).size / 1024).toFixed(0) + ' KB');
}
