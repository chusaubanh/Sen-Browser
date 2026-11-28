import { readFile } from 'node:fs/promises';
import { createInterface } from 'node:readline';
import { StaticNetFilteringEngine } from '@gorhill/ubo-core';

const engine = await StaticNetFilteringEngine.create();
const files = process.argv.slice(2);
const lists = await Promise.all(files.map(async name => ({
  name,
  raw: await readFile(name, 'utf8')
})));
if (!lists.length || lists.some(list => !list.raw.trim())) {
  throw new Error('Missing filter lists');
}
await engine.useLists(lists);
process.stdout.write('ready\n');

const messages = createInterface({ input: process.stdin, crlfDelay: Infinity });
for await (const line of messages) {
  try {
    const { url, originURL, type } = JSON.parse(line);
    const result = engine.matchRequest({ url, originURL, type });
    process.stdout.write(result === 1 ? 'block\n' : 'allow\n');
  } catch {
    process.stdout.write('error\n');
  }
}
