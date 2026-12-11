// Serves the triage page for docs/quality/SPECS.md and records each verdict in decisions.json.
import { createServer } from 'node:http';
import { readFile, rename, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const PORT = 5541;
const HERE = dirname(fileURLToPath(import.meta.url));
const QUALITY = join(HERE, '..');
const SPECS = join(QUALITY, 'SPECS.md');
const CANDIDATES = join(QUALITY, 'candidates.json');
const DECISIONS = join(QUALITY, 'decisions.json');
const VERDICTS = new Set(['not_applicable', 'roadmap', 'build']);
const TITLE = /^\*\*(\d{3})\s*[—–-]\s*(.+?)\*\*\s*$/;

async function readJson(path, empty) {
  try {
    return JSON.parse(await readFile(path, 'utf8'));
  } catch (error) {
    if (error.code === 'ENOENT') {
      return empty;
    }
    throw error;
  }
}

async function readSpecs() {
  const text = await readFile(SPECS, 'utf8');
  const specs = [];
  for (const line of text.split('\n')) {
    const title = line.match(TITLE);
    if (title) {
      specs.push({ id: title[1], title: title[2], body: [] });
    } else if (line.startsWith('#')) {
      specs.at(-1)?.body.push('');
    } else if (specs.length > 0) {
      specs.at(-1).body.push(line);
    }
  }
  return specs.map((spec) => ({ ...spec, body: spec.body.join('\n').trim() }));
}

async function writeDecisions(decisions) {
  const partial = `${DECISIONS}.partial`;
  await writeFile(partial, `${JSON.stringify(decisions, null, 2)}\n`);
  await rename(partial, DECISIONS);
}

async function decide(input) {
  if (!/^\d{3}$/.test(input.id) || !VERDICTS.has(input.verdict)) {
    return { status: 400, body: { error: 'invalid_decision' } };
  }
  const decisions = await readJson(DECISIONS, {});
  decisions[input.id] = { verdict: input.verdict, note: String(input.note ?? '').slice(0, 2000) };
  await writeDecisions(decisions);
  return { status: 200, body: decisions[input.id] };
}

async function readBody(request) {
  const chunks = [];
  for await (const chunk of request) {
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString('utf8'));
}

async function route(request) {
  if (request.method === 'GET' && request.url === '/') {
    return { status: 200, type: 'text/html', raw: await readFile(join(HERE, 'index.html')) };
  }
  if (request.method === 'GET' && request.url === '/api/data') {
    const [specs, candidates, decisions] = await Promise.all([
      readSpecs(), readJson(CANDIDATES, []), readJson(DECISIONS, {}),
    ]);
    return { status: 200, body: { specs, candidates, decisions } };
  }
  if (request.method === 'POST' && request.url === '/api/decide') {
    return decide(await readBody(request));
  }
  return { status: 404, body: { error: 'not_found' } };
}

createServer(async (request, response) => {
  try {
    const result = await route(request);
    response.writeHead(result.status, { 'content-type': result.type ?? 'application/json' });
    response.end(result.raw ?? JSON.stringify(result.body));
  } catch (error) {
    response.writeHead(500, { 'content-type': 'application/json' });
    response.end(JSON.stringify({ error: error.message }));
  }
}).listen(PORT, '127.0.0.1', () => {
  console.log(`Triage on http://127.0.0.1:${PORT}`);
});
