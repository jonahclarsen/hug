// First-party diagnostics only: never collect text, values, bodies, URL queries or raw user agents.
(() => {
  'use strict';
  const nativeFetch = window.fetch.bind(window);
  const endpoint = '/api/telemetry', storageKey = 'food:telemetry:v2';
  const hex = bytes => Array.from(crypto.getRandomValues(new Uint8Array(bytes)), n => n.toString(16).padStart(2, '0')).join('');
  const safe = fn => (...args) => { try { return fn(...args); } catch { /* Diagnostics must not break the app. */ } };
  const knownAssets = ['nutrition.js', 'progress.js', 'exercise-help.js', 'workout-timer.js', 'workout-ui.js', 'telemetry.js', 'index.html'];
  const errorKind = error => ['TypeError', 'SyntaxError', 'ReferenceError', 'TimeoutError', 'AbortError', 'RangeError'].includes(error?.name) ? error.name : 'Error';
  const page = location.pathname === '/progress' ? '/progress' : '/';
  const release = document.querySelector('meta[name="app-version"]')?.content || 'local';
  const ua = navigator.userAgent;
  const browser = /Edg\//.test(ua) ? 'edge' : /Firefox\//.test(ua) ? 'firefox' : /Chrome\/|CriOS\//.test(ua) ? 'chrome' : /Safari\//.test(ua) ? 'safari' : 'other';
  const os = /Android/.test(ua) ? 'android' : /iPhone|iPad|iPod/.test(ua) ? 'ios' : /Mac/.test(ua) ? 'macos' : /Windows/.test(ua) ? 'windows' : 'other';
  let sessionId = hex(16), queue = [], sequence = 0, timer, sending = false, retryMs = 1000, dropped = 0;
  let lastInteraction = null;
  try {
    const saved = JSON.parse(sessionStorage.getItem(storageKey));
    if (/^[a-f0-9]{32}$/.test(saved?.sessionId)) sessionId = saved.sessionId;
    queue = (saved?.queue || []).filter(e => e.timestampMs > Date.now() - 86400000).slice(-200);
    sequence = Number.isSafeInteger(saved?.sequence) ? saved.sequence : 0;
  } catch {}
  const persist = safe(() => sessionStorage.setItem(storageKey, JSON.stringify({ sessionId, sequence, queue })));
  const schedule = (delay = 1000) => { if (!timer) timer = setTimeout(() => { timer = null; void flush(); }, delay); };
  function enqueue(event, fields = {}) {
    const item = { event, timestampMs: Date.now(), sequence: ++sequence, sessionId, page, release, browser, os,
      online: navigator.onLine, visibility: document.hidden ? 'hidden' : 'visible', ...fields };
    if (queue.length >= 200) { queue.shift(); dropped++; }
    if (dropped) { item.dropped = dropped; dropped = 0; }
    queue.push(item); persist(); schedule();
  }
  const record = safe(enqueue);
  async function flush() {
    if (sending || !queue.length) return;
    queue = queue.filter(event => event.timestampMs > Date.now() - 86400000); persist();
    if (!queue.length) return;
    sending = true;
    const batch = queue.slice(0, 20);
    let sent = false;
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(),15000);
    try {
      const response = await nativeFetch(endpoint, { method: 'POST', credentials: 'same-origin', redirect: 'manual', keepalive: true, signal:controller.signal,
        headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ events: batch }) });
      sent = response.ok;
      // Invalid batches cannot be retried successfully. Keep later events flowing.
      if (sent || response.status === 400 || response.status === 413) {
        const ids = new Set(batch.map(e => e.sequence));
        queue = queue.filter(e => !ids.has(e.sequence)); persist();
      }
    } catch {} finally {
      clearTimeout(timeout);
      sending = false;
      retryMs = sent ? 1000 : Math.min(retryMs * 2, 30000);
      if (queue.length) schedule(sent ? 100 : retryMs);
    }
  }
  // Static identifiers plus a structural fallback cover newly added controls without capturing their labels.
  const staticIds = new Set(['food-prev-day','food-next-day','food-today','food-log-date','day-notice-today','food-ai-form','food-ai-text','food-ai-submit','food-retry','weight-minus','weight-plus','save-weight','open-camera','cancel-camera','capture-photo','flip-camera','retake-photo','save-photo','undo-log','timer-duration','timer-start','timer-cancel','workout-list','food-log-list']);
  function targetName(el) {
    if (staticIds.has(el.id)) return el.id;
    if (/^[a-z][a-z0-9.-]{0,95}$/.test(el.dataset?.telemetry || '')) return el.dataset.telemetry;
    const parts = [];
    for (let node = el; node && parts.length < 6; node = node.parentElement) {
      if (staticIds.has(node.id)) { parts.unshift(node.id); break; }
      const tag = node.tagName.toLowerCase();
      const index = node.parentElement ? [...node.parentElement.children].filter(n => n.tagName === node.tagName).indexOf(node) + 1 : 1;
      parts.unshift(`${tag}:${index}`);
    }
    return parts.join('/').slice(0,160);
  }
  const controls = 'button,a,input,textarea,select,form,summary,[role="button"],[role="checkbox"],[role="switch"],[contenteditable="true"]';
  const inputTimers = new WeakMap();
  const interaction = safe(event => {
    const el = event.target instanceof Element ? event.target.closest(controls) : null;
    if (!el || el.matches('input[type="hidden"]')) return;
    const send = () => {
      lastInteraction = { traceId: hex(16), spanId: hex(8), at: performance.now() };
      record(`ui.${event.type}`, { target: targetName(el), traceId: lastInteraction.traceId, spanId: lastInteraction.spanId });
    };
    if (event.type === 'input') { clearTimeout(inputTimers.get(el)); inputTimers.set(el, setTimeout(send, 400)); }
    else send();
  });
  for (const type of ['click','change','submit','input','focusin','focusout','invalid']) document.addEventListener(type, interaction, true);
  for (const type of ['cancel','close','toggle']) document.addEventListener(type, safe(event => {
    if (event.target instanceof Element) record(`ui.${type}`, { target: targetName(event.target) });
  }), true);
  // No raw URLs or IDs in routes. External services and the telemetry transport are never instrumented.
  function routeFor(value) {
    const url = new URL(value, location.href);
    if (url.origin !== location.origin) return null;
    const path = url.pathname;
    if (!path.startsWith('/api/') || path === endpoint || path === '/api/client-errors') return null;
    if (/^\/api\/(food|weights|photos)$/.test(path)) return path;
    if (['/api/food/describe','/api/workouts/today','/api/workouts/sets','/api/workouts/readiness','/api/progress','/api/db/health','/api/open-food-facts/search'].includes(path)) return path;
    if (/^\/api\/(food|weights|photos)\/[^/]+$/.test(path)) return path.replace(/[^/]+$/, ':id');
    if (path.startsWith('/api/open-food-facts/products/')) return '/api/open-food-facts/products/:id';
    return '/api/other';
  }
  function startRequest(route, method, transport) {
    const link = lastInteraction && performance.now() - lastInteraction.at < 30000 ? lastInteraction : null;
    const context = { traceId: hex(16), spanId: hex(8), requestId: hex(16), route, method: ['GET','POST','PUT','PATCH','DELETE','HEAD','OPTIONS'].includes(method) ? method : 'OTHER', transport };
    // This is an explicit temporal link, not a claim that an unrelated background poll was caused by a click.
    if (link) context.interactionId = link.spanId;
    record('client.request.started', context);
    return { ...context, started: performance.now() };
  }
  function headersFor(context) {
    return { traceparent: `00-${context.traceId}-${context.spanId}-01`, 'X-App-Request-Id': context.requestId, 'X-App-Session-Id': sessionId,
      ...(context.interactionId ? { 'X-App-Interaction-Id': context.interactionId } : {}) };
  }
  const finishRequest = safe((context, response, error) => {
    const { started, ...fields } = context;
    const status = response?.status || 0;
    const redirected = Boolean(response?.redirected);
    const contentType = response?.headers?.get('content-type') || '';
    const code = response?.headers?.get('x-app-error-code') || '';
    record('client.request.completed', { ...fields, status, durationMs: Math.round(performance.now()-started),
      outcome: error ? error.name === 'TimeoutError' ? 'timeout' : error.name === 'AbortError' ? 'aborted' : 'network_error' : redirected ? 'redirect' : status >= 400 ? 'http_error' : 'success',
      errorKind: error ? errorKind(error) : 'none', contentType: contentType.includes('json') ? 'json' : contentType.includes('html') ? 'html' : 'other',
      ...( /^[a-z_]{1,48}$/.test(code) ? { code } : {}) });
  });
  window.fetch = function(input, init) {
    let context, options = init;
    try {
      const route = routeFor(input instanceof Request ? input.url : input);
      if (route) {
        context = startRequest(route, String(init?.method || (input instanceof Request ? input.method : 'GET')).toUpperCase(), 'fetch');
        const headers = new Headers(init?.headers || (input instanceof Request ? input.headers : undefined));
        for (const [key,value] of Object.entries(headersFor(context))) headers.set(key,value);
        options = { ...init, headers };
      }
    } catch { context = null; options = init; }
    return nativeFetch(input, options).then(response => { if (context) finishRequest(context,response); return response; }, error => { if (context) finishRequest(context,null,error); throw error; });
  };
  // HTMX uses XMLHttpRequest. Its configRequest event is the supported place to attach correlation headers.
  const htmxRequests = new WeakMap();
  document.addEventListener('htmx:configRequest', safe(event => {
    const route = routeFor(event.detail.path);
    if (!route) return;
    const context = startRequest(route,String(event.detail.verb || 'GET').toUpperCase(),'htmx');
    Object.assign(event.detail.headers,headersFor(context));
    htmxRequests.set(event.detail.elt,context);
  }));
  document.addEventListener('htmx:beforeSend', safe(event => {
    const context = htmxRequests.get(event.detail.elt);
    if (!context) return;
    htmxRequests.delete(event.detail.elt);
    const xhr = event.detail.xhr;
    xhr.addEventListener('loadend', () => {
      let redirected = false;
      try { redirected = routeFor(xhr.responseURL) !== context.route; } catch {}
      finishRequest(context, { status:xhr.status, redirected, headers:{get:name=>xhr.getResponseHeader(name)} }, xhr.status ? null : {name:'TypeError'});
    }, {once:true});
  }));
  window.reportAppError = safe((kind, asset = 'unknown', line = 0) => record('client.error', {
    errorKind: ['TypeError','SyntaxError','ReferenceError','Error','unhandled_rejection','missing_quick_add','food_sync_failed'].includes(kind) ? kind : 'Error',
    asset: knownAssets.includes(asset) ? asset : 'unknown', line: Math.max(0, Math.min(1000000, Number(line)||0)),
  }));
  window.appTelemetry = { operation: safe((target,outcome,error) => record('client.operation', {target,outcome,errorKind:error ? errorKind(error) : 'none',
    ...(lastInteraction ? {interactionId:lastInteraction.spanId} : {}) })), flush };
  window.addEventListener('error', safe(event => {
    let asset = 'unknown'; try { asset = new URL(event.filename).pathname.split('/').pop(); } catch {}
    window.reportAppError(errorKind(event.error),asset,event.lineno);
  }));
  window.addEventListener('unhandledrejection', safe(event => window.reportAppError(errorKind(event.reason))));
  window.addEventListener('online', safe(() => { record('client.connectivity'); void flush(); }));
  window.addEventListener('offline', safe(() => record('client.connectivity')));
  document.addEventListener('visibilitychange', safe(() => { record('client.visibility'); if(document.hidden) void flush(); }));
  window.addEventListener('pagehide', safe(() => { persist(); void flush(); }));
  record('client.page');
})();
