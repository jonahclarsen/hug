const $ = (id) => document.getElementById(id);
const dayKey = (date = new Date()) => `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;
const bounds = (day) => {
  const start = new Date(`${day}T00:00:00`);
  const end = new Date(start);
  end.setDate(end.getDate() + 1);
  return { start: +start, end: +end };
};
const fmt = (n) => Number(n.toFixed(1)).toLocaleString();
// Add a food here to create another quick-add button.
const presets = [
  { label: '3% milk · 1 cup (250 mL)', kcal: 150, protein: 8.5, carbs: 12, fat: 7.5, note: 'Approximate nutrition per cup.' },
];
const queueKey = 'food-and-weights:food-outbox:v1';
let queue = JSON.parse(localStorage.getItem(queueKey) || '{}');
let savedHistory = [];
let loaded = false;
let lastEntry;
let syncing = false;
let feedbackTimer;
let loadVersion = 0;
const selectedDay = () => window.appDay.day;
const selectedTime = () => window.appDay.timestamp();
const saveQueue = () => localStorage.setItem(queueKey, JSON.stringify(queue));

async function api(path, options = {}) {
  const response = await fetch(path, { ...options, headers: { Accept: 'application/json', 'Content-Type': 'application/json', ...options.headers }, signal: AbortSignal.timeout(20000) });
  if (!response.ok || response.redirected) throw new Error('Request failed');
  return response.status === 204 ? null : response.json();
}

function visibleEntries(saved, day) {
  const entries = new Map(saved.map((entry) => [entry.id, entry]));
  for (const [id, operation] of Object.entries(queue)) {
    if (operation.method === 'DELETE') entries.delete(id);
    else if (dayKey(new Date(operation.entry.eatenAtMs)) === day) entries.set(id, operation.entry);
  }
  return [...entries.values()].sort((a, b) => b.eatenAtMs - a.eatenAtMs);
}

// Both the daily and food bars compare macro energy (4/4/9), not gram weights.
// Label calories determine daily progress independently of the macro estimates.
const macroKeys = [['protein', 4], ['carbs', 4], ['fat', 9]];
const macroGrams = (nutrition) => `${fmt(nutrition.protein)} g protein · ${fmt(nutrition.carbs)} g carbs · ${fmt(nutrition.fat)} g fat`;
function renderMacroBar(element, nutrition) {
  const energy = macroKeys.reduce((sum, [key, multiplier]) => sum + nutrition[key] * multiplier, 0);
  element.replaceChildren();
  const labels = [];
  for (const [key, multiplier] of macroKeys) {
    const percent = energy ? nutrition[key] * multiplier / energy * 100 : 0;
    const segment = document.createElement('span');
    segment.className = `macro-segment macro-${key}`;
    segment.setAttribute('style', `width:${percent}%`);
    element.append(segment);
    labels.push(`${Math.round(percent)}% ${key}`);
  }
  return energy ? labels.join(' · ') : 'No macros logged';
}

function render() {
  if (!loaded && !Object.keys(queue).length) {
    $('protein-current').textContent = '—';
    $('calorie-current').textContent = '—';
    $('protein-status').textContent = 'Loading saved food…';
    return;
  }
  const entries = visibleEntries(savedHistory, selectedDay());
  const totals = entries.reduce((sum, entry) => {
    for (const key of ['kcal', 'protein', 'carbs', 'fat']) sum[key] += entry[key];
    return sum;
  }, { kcal: 0, protein: 0, carbs: 0, fat: 0 });
  $('nutrition-heading').textContent = selectedDay() === dayKey() ? "Today's nutrition" : 'Daily nutrition';
  $('protein-current').textContent = fmt(totals.protein);
  $('protein-status').textContent = `${entries.length} food ${entries.length === 1 ? 'entry' : 'entries'}`;
  $('calorie-current').textContent = Math.round(totals.kcal).toLocaleString();
  $('carbs-current').textContent = fmt(totals.carbs);
  $('fat-current').textContent = fmt(totals.fat);
  $('daily-macro-fill').setAttribute('style', `width:${100}%`);
  const macroShares = renderMacroBar($('daily-macro-fill'), totals);
  $('macro-toggle').setAttribute('aria-label', `${Math.round(totals.kcal)} kcal; ${fmt(totals.protein)} grams protein. View macro details.`);
  $('macro-details').textContent = `Macro energy: ${macroShares}. Protein and carbs × 4, fat × 9 kcal/g; label calories may differ.`;
  const list = $('food-log-list');
  list.replaceChildren();
  const history = visibleEntries(savedHistory, selectedDay());
  if (!history.length) list.textContent = 'No food logged for this day.';
  for (const entry of history) {
    const row = document.createElement('article');
    row.className = 'quick-food logged-food';
    const content = document.createElement('div');
    const heading = document.createElement('h3');
    heading.textContent = entry.label;
    const calories = document.createElement('span');
    calories.className = 'quick-food-calories';
    calories.textContent = ` – ${Math.round(entry.kcal)} kcal`;
    heading.append(calories);
    const portion = document.createElement('p');
    portion.className = 'quick-food-portion';
    const time = new Date(entry.eatenAtMs).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    portion.textContent = `${entry.note || `Logged at ${time}`}${queue[entry.id] ? ' · Saving…' : ''}`;
    portion.title = portion.textContent;
    const track = document.createElement('div');
    track.className = 'macro-track';
    track.setAttribute('role', 'img');
    track.setAttribute('aria-label', `Macro energy proportions: ${macroGrams(entry)}`);
    const fill = document.createElement('div');
    fill.className = 'macro-fill';
    renderMacroBar(fill, entry);
    track.append(fill);
    const grams = document.createElement('p');
    grams.className = 'quick-food-grams';
    grams.textContent = macroGrams(entry);
    content.append(heading, portion, track, grams);
    const remove = document.createElement('button');
    remove.dataset.telemetry = 'food.remove';
    remove.type = 'button';
    remove.className = 'quick-food-remove';
    remove.textContent = '×';
    remove.title = 'Remove food';
    remove.setAttribute('aria-label', `Remove ${entry.label}`);
    remove.onclick = () => removeEntry(entry);
    row.append(content, remove);
    list.append(row);
  }
}

async function refresh() {
  const version = ++loadVersion;
  const history = await api(`/api/food?${new URLSearchParams(bounds(selectedDay()))}`);
  if (version !== loadVersion) return;
  savedHistory = history;
  loaded = true;
  render();
}

async function sync() {
  if (syncing) return;
  syncing = true;
  $('food-sync-status').dataset.state = 'saving';
  let succeeded = false;
  $('food-retry').hidden = true;
  $('food-sync-status').textContent = 'Saving…';
  try {
    while (Object.keys(queue).length) {
      const [id, operation] = Object.entries(queue)[0];
      await api(operation.method === 'DELETE' ? `/api/food/${id}` : '/api/food', {
        method: operation.method, ...(operation.entry ? { body: JSON.stringify(operation.entry) } : {}),
      });
      // Update our confirmed snapshot before clearing the optimistic operation.
      savedHistory = savedHistory.filter((e) => e.id !== id);
      if (operation.entry) {
        if (dayKey(new Date(operation.entry.eatenAtMs)) === selectedDay()) savedHistory.push(operation.entry);
      }
      if (queue[id] === operation) delete queue[id];
      saveQueue();
      render();
    }
    await refresh();
    succeeded = true;
    $('food-sync-status').textContent = '';
    $('food-sync-status').dataset.state = 'saved';
  } catch {
    $('food-sync-status').dataset.state = 'error';
    window.reportAppError?.('food_sync_failed', 'nutrition.js');
    $('food-sync-status').textContent = Object.keys(queue).length ? 'Not yet synced. Changes are kept on this device; retry when connected.' : 'Food history unavailable. Retry to load your saved totals.';
    $('food-retry').hidden = false;
  } finally {
    syncing = false;
    if (succeeded && Object.keys(queue).length) void sync();
  }
}

function enqueue(id, operation) {
  const previous = queue[id];
  queue[id] = operation;
  try { saveQueue(); } catch {
    if (previous) queue[id] = previous; else delete queue[id];
    $('food-sync-status').textContent = 'Device storage is full or unavailable. Food was not logged.';
    return false;
  }
  render();
  void sync();
  return true;
}

function logFood(nutrition) {
  if (!window.appDay.ensureCurrent()) return false;
  const eatenAtMs = selectedTime();
  const entry = { id: crypto.randomUUID(), eatenAtMs, ...nutrition };
  if (!enqueue(entry.id, { method: 'PUT', entry })) return false;
  lastEntry = entry;
  $('log-feedback-text').textContent = `${entry.label} · +${fmt(entry.kcal)} kcal · +${fmt(entry.protein)} g protein · ${selectedDay()}`;
  $('log-feedback').hidden = false;
  clearTimeout(feedbackTimer);
  feedbackTimer = setTimeout(() => { $('log-feedback').hidden = true; }, 8000);
  return true;
}
function removeEntry(entry) {
  enqueue(entry.id, { method: 'DELETE' });
}
for (const food of presets) {
  const card = $('quick-food-template').content.cloneNode(true);
  card.querySelector('h3').textContent = food.label;
  card.querySelector('.quick-food-portion').textContent = `${food.kcal} kcal`;
  card.querySelector('.quick-food-grams').textContent = macroGrams(food);
  renderMacroBar(card.querySelector('.macro-fill'), food);
  const button = card.querySelector('button');
  button.setAttribute('aria-label', `Add ${food.label}`);
  button.onclick = () => logFood(food);
  $('quick-food-list').append(card);
}
$('macro-toggle').onclick = () => {
  const details = $('macro-details');
  details.hidden = !details.hidden;
  $('macro-toggle').setAttribute('aria-expanded', String(!details.hidden));
};
$('undo-log').onclick = () => {
  if (lastEntry) removeEntry(lastEntry);
  lastEntry = null;
  $('log-feedback').hidden = true;
};
$('food-retry').onclick = sync;
// Each submission owns an immutable, persisted snapshot; the composer stays free.
const aiKey = 'food-and-weights:food-ai:v2';
let aiQueue = [];
try {
  aiQueue = JSON.parse(localStorage.getItem(aiKey) || '[]');
  if (!Array.isArray(aiQueue)) aiQueue = [];
  const old = JSON.parse(localStorage.getItem('food-and-weights:food-ai:v1') || 'null');
  if (old && !aiQueue.some(item => item.request.id === old.id)) {
    aiQueue.push({ request: old, status: 'queued' });
    localStorage.setItem(aiKey, JSON.stringify(aiQueue));
    localStorage.setItem('food-and-weights:food-ai:v1', 'null');
  }
} catch { /* A malformed old draft cannot disable the composer. */ }
let aiBusy = false;
let foodPhotos = [];
let preparingPhotos = false;
const persistAI = () => localStorage.setItem(aiKey, JSON.stringify(aiQueue));
const renderAI = () => {
  $('food-ai-loading').hidden = !aiBusy;
  $('food-ai-retry').hidden = !aiQueue.some(item => ['retry', 'failed'].includes(item.status));
};
function renderFoodPhotos() {
  const previews = $('food-photo-previews');
  previews.replaceChildren();
  previews.hidden = !foodPhotos.length;
  foodPhotos.forEach((photo, index) => {
    const tile = document.createElement('div'); tile.className = 'relative';
    const img = document.createElement('img'); img.src = photo; img.alt = `Food photo ${index + 1}`;
    img.className = 'h-20 w-20 rounded-xl border border-line object-cover';
    const remove = document.createElement('button'); remove.type = 'button'; remove.textContent = '×';
    remove.className = 'absolute right-0 top-0 grid size-6 place-items-center rounded-full bg-surface text-ink';
    remove.setAttribute('aria-label', `Remove food photo ${index + 1}`);
    remove.onclick = () => { foodPhotos.splice(index, 1); renderFoodPhotos(); };
    tile.append(img, remove); previews.append(tile);
  });
}
async function resizeFoodPhoto(file) {
  if (!file.type.startsWith('image/') || file.size > 25 * 1024 * 1024) throw Error('Choose an image under 25 MB.');
  const url = URL.createObjectURL(file);
  try {
    const image = new Image(); image.src = url; await image.decode();
    const canvas = document.createElement('canvas');
    const scale = Math.min(1, 1280 / Math.max(image.naturalWidth, image.naturalHeight));
    canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
    canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
    const context = canvas.getContext('2d');
    context.fillStyle = '#fff'; context.fillRect(0, 0, canvas.width, canvas.height);
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    for (const quality of [.8, .65, .5, .35]) {
      const data = canvas.toDataURL('image/jpeg', quality);
      if (data.length <= 300000) return data;
    }
    throw Error('This photo is too detailed. Try a smaller crop.');
  } finally { URL.revokeObjectURL(url); }
}
$('food-add-photos').onclick = () => $('food-photo-input').click();
$('food-photo-input').onchange = async event => {
  if (preparingPhotos) return;
  const files = [...event.target.files];
  if (foodPhotos.length + files.length > 4) {
    $('food-ai-status').textContent = 'Add up to 4 photos per entry.'; event.target.value = ''; return;
  }
  preparingPhotos = true;
  $('food-add-photos').disabled = true;
  $('food-ai-submit').disabled = true;
  try {
    const prepared = await Promise.all(files.map(resizeFoodPhoto));
    foodPhotos.push(...prepared); renderFoodPhotos();
    $('food-ai-status').textContent = '';
  } catch (error) { $('food-ai-status').textContent = error.message; }
  finally {
    event.target.value = ''; preparingPhotos = false;
    $('food-add-photos').disabled = false; $('food-ai-submit').disabled = false;
  }
};
async function runFoodDescriptions() {
  if (aiBusy) return;
  aiBusy = true; renderAI();
  try {
    for (let item; (item = aiQueue.find(item => item.status === 'queued'));) {
      const request = item.request;
      try {
        let result = await api('/api/food/describe', { method: 'POST', body: JSON.stringify(request) });
        while (result.status === 'running' || result.status === 'ready') {
          await new Promise(resolve => setTimeout(resolve, 1500));
          result = await api(`/api/food/describe?id=${encodeURIComponent(request.id)}`);
        }
        if (result.status === 'done') {
          aiQueue = aiQueue.filter(queued => queued.request.id !== request.id);
          $('food-ai-status').textContent = `Saved ${result.count} ${result.count === 1 ? 'entry' : 'entries'} for ${dayKey(new Date(request.eatenAtMs))}. ${result.summary}${result.unmatched.length ? ` Not logged: ${result.unmatched.join('; ')}` : ''} Review portions below; remove anything incorrect.`;
        } else {
          item.status = 'failed';
          $('food-ai-status').textContent = `${result.summary} Your submission is kept for retry.`;
        }
        persistAI(); renderAI(); await refresh();
      } catch {
        item.status = 'retry';
        try { persistAI(); } catch { /* The original queued snapshot is already saved. */ }
        $('food-ai-status').textContent = 'Food submission kept on this device. Retry pending entries when connected; retries do not duplicate meals.';
        break;
      }
    }
  } finally { aiBusy = false; renderAI(); }
}
$('food-ai-retry').onclick = () => {
  aiQueue.forEach(item => {
    // Only a confirmed failed job can receive a new ID; uncertain saves reuse theirs.
    if (item.status === 'failed') item.request.id = crypto.randomUUID();
    item.status = 'queued';
  });
  try { persistAI(); } catch { $('food-ai-status').textContent = 'Device storage is full. Retry after freeing space.'; return; }
  void runFoodDescriptions();
};
$('food-ai-form').onsubmit = event => {
  event.preventDefault();
  if (preparingPhotos || !window.appDay.ensureCurrent()) return;
  const text = $('food-ai-text').value.trim();
  const caloriesText = $('food-extra-calories').value.trim();
  const extraCalories = caloriesText ? Number(caloriesText) : 0;
  if (caloriesText && (!Number.isFinite(extraCalories) || extraCalories < 1 || extraCalories > 20000)) {
    $('food-ai-status').textContent = 'Enter calories between 1 and 20,000.'; return;
  }
  if (!text && !extraCalories && !foodPhotos.length) {
    $('food-ai-status').textContent = 'Enter a description, calories, or add photos.'; return;
  }
  if (!text && !foodPhotos.length) {
    if (logFood({ label: 'Extra calories', kcal: extraCalories, protein: 0, carbs: 0, fat: 0, note: 'Calories entered directly; macros not specified.' })) {
      $('food-extra-calories').value = '';
      $('food-ai-status').textContent = `Added ${fmt(extraCalories)} kcal for ${selectedDay()}.`;
    }
    return;
  }
  const item = { request: { id: crypto.randomUUID(), text, eatenAtMs: selectedTime(), extraCalories, photos: [...foodPhotos] }, status: 'queued' };
  aiQueue.push(item);
  try { persistAI(); }
  catch { aiQueue.pop(); $('food-ai-status').textContent = 'Device storage is full. Nothing submitted; your draft is still here.'; return; }
  $('food-ai-text').value = ''; $('food-extra-calories').value = '';
  foodPhotos = []; renderFoodPhotos();
  $('food-ai-status').textContent = aiQueue.length > 1 ? `${aiQueue.length} food submissions queued.` : '';
  void runFoodDescriptions();
};
// Resume interrupted requests with the same IDs after navigation or a reload.
aiQueue.forEach(item => { if (item.status === 'retry') item.status = 'queued'; });
if (aiQueue.length) void runFoodDescriptions();
renderAI();

window.addEventListener('online', sync);
document.addEventListener('visibilitychange', () => {
  if (document.hidden) return;
  void sync();
});
render();
void sync();
