const maxBytes = 4 * 1024 * 1024;
const headers = { 'Cache-Control': 'no-store' };

export default {
  async fetch(request, env) {
    if (new URL(request.url).pathname !== '/v1/diary') {
      return new Response('Not found', { status: 404, headers });
    }
    const supplied = request.headers.get('Authorization') ?? '';
    const expected = env.HUG_SYNC_AUTH;
    if (!expected || supplied.length !== 71) {
      return new Response('Unauthorized', { status: 401, headers });
    }
    const bytes = new TextEncoder();
    const [a, b] = await Promise.all([
      crypto.subtle.digest('SHA-256', bytes.encode(supplied)),
      crypto.subtle.digest('SHA-256', bytes.encode('Bearer ' + expected)),
    ]);
    if (!crypto.subtle.timingSafeEqual(a, b)) {
      return new Response('Unauthorized', { status: 401, headers });
    }
    return env.DIARY.getByName('hug').fetch(request);
  },
};

export class EncryptedDiary {
  constructor(state) {
    this.sql = state.storage.sql;
    this.sql.exec('CREATE TABLE IF NOT EXISTS diary (id INTEGER PRIMARY KEY, revision INTEGER NOT NULL, envelope TEXT NOT NULL)');
  }

  async fetch(request) {
    if (request.method === 'GET') {
      const [row] = this.sql.exec('SELECT revision, envelope FROM diary WHERE id = 1').toArray();
      return Response.json(row ?? { revision: 0, envelope: null }, { headers });
    }
    if (request.method !== 'PUT') return new Response('Method not allowed', { status: 405, headers });
    const reader = request.body?.getReader();
    if (!reader) return new Response('Missing payload', { status: 400, headers });
    const decoder = new TextDecoder();
    let raw = '';
    let size = 0;
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.length;
      if (size > maxBytes) {
        await reader.cancel();
        return new Response('Diary is too large', { status: 413, headers });
      }
      raw += decoder.decode(value, { stream: true });
    }
    let input;
    try { input = JSON.parse(raw + decoder.decode()); }
    catch { return new Response('Invalid payload', { status: 400, headers }); }
    if (!input || !Number.isSafeInteger(input.revision) || input.revision < 0 ||
        typeof input.envelope !== 'string' || !/^v1\.[A-Za-z0-9_-]{16}\.[A-Za-z0-9_-]{22,}$/.test(input.envelope)) {
      return new Response('Invalid envelope', { status: 400, headers });
    }
    // A Durable Object executes this synchronous compare-and-swap without interleaving requests.
    const [row] = this.sql.exec('SELECT revision FROM diary WHERE id = 1').toArray();
    if ((row?.revision ?? 0) !== input.revision) return new Response('Diary changed', { status: 409, headers });
    const revision = input.revision + 1;
    this.sql.exec('INSERT INTO diary VALUES (1, ?, ?) ON CONFLICT(id) DO UPDATE SET revision = excluded.revision, envelope = excluded.envelope', revision, input.envelope);
    return Response.json({ revision }, { headers });
  }
}
