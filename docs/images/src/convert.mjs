// Usage: node convert.mjs <name> <canvas width>  ->  ../<name>.{zh,en}.avif (width is 1.5x the canvas)
import sharp from 'sharp';
import { statSync } from 'node:fs';
const [name, W] = [process.argv[2], Number(process.argv[3])];
for (const l of ['zh', 'en']) {
  const out = `../${name}.${l}.avif`;
  await sharp(`out/${name}.${l}.png`).resize({ width: Math.round(W * 1.5) }).avif({ quality: 58, effort: 6 }).toFile(out);
  console.log(out, (statSync(out).size / 1024).toFixed(0) + ' KB');
}
