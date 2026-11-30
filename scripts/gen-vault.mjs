// Generates a test vault of N notes (and one 5,000-line note) for the performance checks.
// Usage: node scripts/gen-vault.mjs <empty folder> <count>
// The target must be a new or empty folder; the script refuses to write into a folder that has other files.

import { existsSync, mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const [dirArg, countArg] = process.argv.slice(2);
if (!dirArg || !countArg) {
  console.error('usage: node scripts/gen-vault.mjs <folder> <count>');
  process.exit(2);
}
const root = resolve(dirArg);
const count = Number.parseInt(countArg, 10);
if (existsSync(root) && readdirSync(root).length > 0) {
  console.error(`refusing to write into a folder that is not empty: ${root}`);
  process.exit(2);
}

// A small deterministic generator, so two runs give the same vault.
let seed = 12345;
const rnd = () => {
  seed = (seed * 1664525 + 1013904223) >>> 0;
  return seed / 4294967296;
};
const pick = (a) => a[Math.floor(rnd() * a.length)];

const words = 'alpha beta gamma delta vault note index search markdown editor link graph tag daily project idea draft review plan task flour water salt garden river stone cloud engine signal paper window bridge harbor lantern meadow orbit prairie quartz'.split(' ');
const sentence = (n) => Array.from({ length: n }, () => pick(words)).join(' ');
const tags = ['project', 'idea', 'daily', 'review', 'reading', 'garden', 'work/plans', 'work/notes', 'draft'];
const title = (i) => `Note ${String(i).padStart(5, '0')} ${pick(words)}`;
const names = Array.from({ length: count }, (_, i) => title(i));

mkdirSync(root, { recursive: true });
for (let i = 0; i < count; i++) {
  const folder = join(root, `Folder ${String(Math.floor(i / 100)).padStart(3, '0')}`);
  mkdirSync(folder, { recursive: true });
  const links = Array.from({ length: 3 + Math.floor(rnd() * 5) }, () => `[[${pick(names)}]]`);
  const body = [
    '---',
    `tags: [${pick(tags)}, ${pick(tags)}]`,
    `aliases: [${pick(words)} ${i}]`,
    `created: 2026-0${1 + (i % 9)}-1${i % 10}`,
    'status: open',
    '---',
    `# ${names[i]}`,
    '',
    `${sentence(40)}. ${links[0]} ${sentence(25)} #${pick(tags).replace('/', '-')}`,
    '',
    '## Section',
    '',
    `- [ ] ${sentence(6)}`,
    `- [x] ${sentence(5)} ${links[1]}`,
    `- ${sentence(8)}`,
    '',
    `${sentence(60)} **${pick(words)}** and *${pick(words)}* with ${links.slice(2).join(', ')}.`,
    '',
    '> [!note] A callout',
    `> ${sentence(18)}`,
    '',
    sentence(50),
    '',
  ].join('\n');
  writeFileSync(join(folder, `${names[i]}.md`), body);
}

// One long note for the typing-latency check: 5,000 lines of mixed Markdown.
const big = [];
big.push('---', 'tags: [bench]', '---', '# The long note', '');
while (big.length < 5000) {
  const n = big.length;
  if (n % 60 === 0) big.push(`## Part ${n / 60}`, '');
  else if (n % 17 === 0) big.push(`- [ ] ${sentence(7)} [[${pick(names)}]]`);
  else if (n % 29 === 0) big.push('```js', `const x${n} = ${n};`, '```');
  else if (n % 41 === 0) big.push(`> [!tip] ${sentence(3)}`, `> ${sentence(10)}`);
  else big.push(`${sentence(14)} **${pick(words)}** [[${pick(names)}]] ${sentence(9)} #bench`, '');
}
writeFileSync(join(root, 'The long note.md'), big.join('\n'));
console.log(`wrote ${count} notes and a ${big.length}-line note into ${root}`);
