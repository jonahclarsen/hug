// Runs the real app/ files in a browser with a fake Tauri backend.
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname } from 'node:path';
import playwright from 'playwright-core';

const app = new URL('../../app/', import.meta.url);
const types = { '.html': 'text/html', '.mjs': 'text/javascript', '.css': 'text/css', '.png': 'image/png' };
let server;
let browser;

export async function start() {
  server = createServer(async (request, response) => {
    const path = new URL(request.url, 'http://localhost').pathname.slice(1) || 'index.html';
    try {
      const body = await readFile(new URL(path, app));
      response.writeHead(200, { 'Content-Type': types[extname(path)] ?? 'application/octet-stream' }).end(body);
    } catch { response.writeHead(404).end(); }
  }).listen(0, '127.0.0.1');
  await new Promise(resolve => server.once('listening', resolve));
  // Defaults to installed Chrome. HUG_UI_BROWSER=webkit uses Playwright's WebKit.
  const { HUG_UI_BROWSER: name = 'chromium', HUG_UI_PATH: executablePath } = process.env;
  const channel = name === 'chromium' && !executablePath ? 'chrome' : undefined;
  browser = await playwright[name].launch({ channel, executablePath });
}

export async function stop() {
  await browser?.close();
  server?.close();
}

/** Opens Hug. `local` is the saved diary, `now` the fake clock, `remote` the sync server's state. */
export async function open({ local = {}, now, remote = { revision: 0, envelope: null }, reply } = {}) {
  const context = await browser.newContext({
    viewport: { width: 400, height: 760 }, timezoneId: 'America/Los_Angeles', locale: 'en-CA',
  });
  const page = await context.newPage();
  page.errors = [];
  page.on('pageerror', error => page.errors.push(String(error)));
  // The Mac's WKWebView has no confirm panel, so confirm() is always false there.
  page.on('dialog', dialog => dialog.dismiss());
  if (now) await page.clock.install({ time: new Date(now) });
  const saved = structuredClone(local);
  page.saved = () => saved;
  await page.exposeFunction('hugBackend', (command, args) => {
    if (command === 'load_local') return saved;
    if (command === 'save_local') { Object.assign(saved, args.snapshot); return null; }
    if (command === 'analyze') return reply;
    if (command === 'diary_request') {
      if (!args.body) return remote;
      if (args.body.revision !== remote.revision) return { conflict: true };
      remote.envelope = args.body.envelope;
      remote.revision++;
      return { revision: remote.revision };
    }
    return null;
  });
  await page.addInitScript(() => {
    window.__TAURI__ = { core: { invoke: (command, args) => window.hugBackend(command, args) } };
  });
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.locator('#entries > *').first().waitFor();
  return page;
}

export function food(id, label, eatenAt, extra = {}) {
  const time = new Date(eatenAt).getTime();
  return { id, label, kcal: 200, protein: 10, carbs: 20, fat: 8, note: '', eatenAtMs: time, changedAt: time, change: id, ...extra };
}
