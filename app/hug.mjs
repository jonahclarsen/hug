import { fields, validNutrition, estimateFood } from './nutrition.mjs';
import { deriveKeys, encryptDiary, decryptDiary, mergeDiaries, needsUpload } from './sync.mjs';

const $ = id => document.getElementById(id);
const invoke = window.__TAURI__?.core.invoke;
const android = /Android/i.test(navigator.userAgent);
const mac = /Macintosh/i.test(navigator.userAgent);
const store = 'hug.v1.';
let nativeState;
let saving = Promise.resolve();
if (invoke) {
  try {
    const saved = await invoke('load_local');
    nativeState = saved ?? Object.fromEntries(['entries', 'sync', 'claude'].flatMap(key => {
      const value = localStorage.getItem(store + key);
      return value === null ? [] : [[key, JSON.parse(value)]];
    }));
  } catch (error) {
    $('deviceStatus').textContent = String(error.message ?? error);
  }
}
const get = (key, fallback) => nativeState
  ? nativeState[key] ?? fallback
  : JSON.parse(localStorage.getItem(store + key) ?? JSON.stringify(fallback));
const set = (key, value) => {
  if (!nativeState) {
    localStorage.setItem(store + key, JSON.stringify(value));
    return;
  }
  nativeState[key] = value;
  const snapshot = { ...nativeState };
  saving = saving.catch(() => {}).then(() => invoke('save_local', { snapshot }));
  saving.then(() => { $('deviceStatus').textContent = ''; }, error => {
    $('deviceStatus').textContent = String(error.message ?? error);
  });
};
const presets = [
  { label: '3% milk · 1 cup (250 mL)', kcal: 150, protein: 8.5, carbs: 12, fat: 7.5, note: 'Approximate nutrition per cup.' },
];
const format = new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 });
const number = value => format.format(value);
const dateKey = (d = new Date()) => [d.getFullYear(), String(d.getMonth() + 1).padStart(2, '0'), String(d.getDate()).padStart(2, '0')].join('-');
const dayStart = day => new Date(day + 'T00:00:00');
const editFields = [$('kcal'), $('editProtein'), $('editCarbs'), $('editFat')];
const status = (id, text) => { $(id).textContent = text; };
let entries = get('entries', {});
let config = get('sync', { endpoint: '', code: '' });
let apiKey = get('claude', '');
let day = dateKey();
let today = day;
let historyLimit = 100;
let view = 'diary';
let editFood;
let syncBusy = false;
let syncAgain = false;
let syncTimer;
let turns = [];
let photo = '';
let photoRequest = 0;
let chatBusy = false;
let checkUpdate;

function setChatBusy(busy) {
  chatBusy = busy;
  for (const id of ['send', 'newChat', 'chatText', 'choosePhoto', 'removePhoto']) $(id).disabled = busy;
}

/** When the date changes, move on from yesterday unless another day was chosen. */
function followToday() {
  const previous = today;
  today = dateKey();
  if (today === previous) return;
  if (day === previous) day = today;
  renderDiary();
}
function dayTime() {
  followToday();
  if (day === dateKey()) return Date.now();
  const date = dayStart(day);
  date.setHours(12);
  return date.getTime();
}
function macroText(food) {
  return `${number(food.kcal)} kcal · ${number(food.protein)} P · ${number(food.carbs)} C · ${number(food.fat)} F`;
}
function allFoods() {
  return Object.values(entries).filter(food => !food.deleted).sort((a, b) => b.eatenAtMs - a.eatenAtMs);
}
function change(food) {
  return { ...food, change: crypto.randomUUID(), changedAt: Math.max(Date.now(), (entries[food.id]?.changedAt ?? 0) + 1) };
}
function saveFood(food, id = crypto.randomUUID()) {
  const entry = change({ ...food, id, eatenAtMs: food.eatenAtMs ?? dayTime() });
  const next = { ...entries, [id]: entry };
  set('entries', next);
  entries = next;
  renderFoods();
  queueSync();
}
function deleteFood(food) {
  const next = { ...entries, [food.id]: change({ id: food.id, deleted: true }) };
  set('entries', next);
  entries = next;
  renderFoods();
  queueSync();
}
function queueSync() {
  clearTimeout(syncTimer);
  syncTimer = setTimeout(() => void sync(), 300);
}
async function sync() {
  if (!config.code || !config.endpoint || !invoke) return;
  if (syncBusy) { syncAgain = true; return; }
  syncBusy = true;
  const { code, endpoint } = config;
  const stillCurrent = () => code === config.code && endpoint === config.endpoint;
  status('syncStatus', 'Syncing…');
  try {
    const { key, auth } = await deriveKeys(code);
    for (let attempt = 0; attempt < 4; attempt++) {
      const { envelope, revision } = await invoke('diary_request', { endpoint, auth });
      const remote = await decryptDiary(envelope, key);
      if (!stillCurrent()) return;
      const merged = mergeDiaries(entries, remote);
      if (needsUpload(merged, entries)) {
        set('entries', merged);
        entries = merged;
        renderFoods();
      }
      if (needsUpload(merged, remote)) {
        const encrypted = await encryptDiary(merged, key);
        if (!stillCurrent()) return;
        const result = await invoke('diary_request', { endpoint, auth, body: { envelope: encrypted, revision } });
        if (result.conflict) continue;
      }
      if (stillCurrent()) status('syncStatus', 'Synced');
      return;
    }
    throw new Error('Sync is busy. Retrying shortly.');
  } catch (error) {
    if (stillCurrent()) status('syncStatus', String(error.message ?? error) + ' Saved on this device.');
  } finally {
    syncBusy = false;
    if (syncAgain) { syncAgain = false; queueSync(); }
  }
}
// Screens and the editor add one history entry, so Android's back button returns to the diary.
function pushBack() {
  if (!history.state?.hug) history.pushState({ hug: true }, '');
}
function popBack() {
  if (history.state?.hug) history.back();
}
function show(name) {
  followToday();
  if (name === 'diary') popBack();
  else pushBack();
  if (name === view) return;
  view = name;
  for (const page of ['diary', 'chat', 'past', 'preferences']) $(page).hidden = page !== name;
  historyLimit = 100;
  if (name === 'past') renderHistory();
  scrollTo(0, 0);
  if (name === 'chat' && !chatBusy) $('chatText').focus();
}
function makeButton(label, click) {
  const button = document.createElement('button');
  button.type = 'button';
  button.textContent = label;
  button.addEventListener('click', click);
  return button;
}
function element(tag, value, className) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  node.textContent = value;
  return node;
}
function row(food, action, callback) {
  const item = element('div', '', 'entry');
  const summary = document.createElement('div');
  summary.append(element('strong', food.label), element('p', macroText(food), 'sub'));
  item.append(summary, makeButton(action, callback));
  return item;
}
function renderDiary() {
  $('date').value = day;
  status('dayTitle', day === dateKey() ? 'Today' : dayStart(day).toLocaleDateString(undefined, { month: 'short', day: 'numeric' }));
  const foods = allFoods().filter(food => dateKey(new Date(food.eatenAtMs)) === day);
  const sums = Object.fromEntries(fields.map(key => [key, foods.reduce((sum, food) => sum + food[key], 0)]));
  status('calories', number(sums.kcal));
  fields.slice(1).forEach(key => status(key, number(sums[key]) + ' g'));
  const energy = [sums.protein * 4, sums.carbs * 4, sums.fat * 9];
  const total = energy.reduce((sum, value) => sum + value, 0);
  [...$('macroBar').children].forEach((bar, i) => { bar.style.width = (total ? 100 * energy[i] / total : 0) + '%'; });
  $('entries').replaceChildren(...foods.map(food => row(food, 'Edit', () => edit(food))));
  if (!foods.length) $('entries').append(element('p', 'Nothing logged yet.', 'empty'));
}
function renderFoods() {
  renderDiary();
  if (view === 'past') renderHistory();
}
function renderHistory() {
  const seen = new Set();
  const filter = $('filter').value.trim().toLocaleLowerCase();
  const foods = [...allFoods(), ...presets].filter(food => {
    const key = JSON.stringify([food.label, ...fields.map(field => food[field])]);
    if (seen.has(key) || !food.label.toLocaleLowerCase().includes(filter)) return false;
    seen.add(key);
    return true;
  });
  $('history').replaceChildren(...foods.slice(0, historyLimit).map(food => row(food, 'Log again', () => {
    const { id, eatenAtMs, changedAt, change: version, ...data } = food;
    saveFood(data);
    show('diary');
  })));
  if (foods.length > historyLimit) {
    const more = makeButton('Show more', () => { historyLimit += 100; renderHistory(); });
    more.className = 'more';
    $('history').append(more);
  }
  if (!foods.length) $('history').append(element('p', 'No matching meals.', 'empty'));
}
function edit(food) {
  editFood = food;
  status('editTitle', food ? 'Edit food' : 'Add food');
  $('label').value = food?.label ?? '';
  $('note').value = food?.note ?? '';
  editFields.forEach((input, i) => { input.value = food ? Math.round(food[fields[i]] * 100) / 100 : ''; });
  $('deleteFood').hidden = !food;
  status('deleteFood', 'Delete');
  $('savedSources').replaceChildren(...(food?.details?.length ? [sourceDetails(food)] : []));
  $('editor').showModal();
  pushBack();
}
function openSource(url) {
  if (invoke) return invoke('open_link', { url });
  window.open(url, '_blank', 'noopener,noreferrer');
}
function appendMessage(role, message, image = '') {
  const bubble = element('article', '', 'message ' + role);
  if (image) {
    const thumbnail = document.createElement('img');
    thumbnail.src = 'data:image/jpeg;base64,' + image;
    thumbnail.alt = 'Meal photo';
    bubble.append(thumbnail);
  }
  if (message) bubble.append(element('p', message));
  $('messages').append(bubble);
  return bubble;
}
function showEstimate(bubble, food, targetDate) {
  const item = row(food, 'Log meal', event => {
    if (event.currentTarget.disabled) return;
    const date = dayStart(targetDate);
    date.setHours(12);
    const eatenAtMs = targetDate === dateKey() ? Date.now() : date.getTime();
    saveFood({ ...food, eatenAtMs });
    event.currentTarget.disabled = true;
    event.currentTarget.textContent = 'Logged';
  });
  bubble.append(item);
  if (food.note) bubble.append(element('p', food.note, 'sub'));
  bubble.append(sourceDetails(food));
}
function sourceDetails(food) {
  const details = document.createElement('details');
  details.append(element('summary', 'Portions and sources'));
  for (const ingredient of food.details) {
    details.append(element('p', `${ingredient.label} · ${number(ingredient.grams)} g${ingredient.singleReference ? ' · one reference' : ''}`));
    for (const source of ingredient.sources) {
      const link = element('a', new URL(source.url).hostname.replace(/^www\./, ''), 'source');
      link.href = source.url;
      link.addEventListener('click', event => { event.preventDefault(); void openSource(source.url); });
      details.append(link);
    }
  }
  return details;
}
async function cookPhoto(file) {
  const img = new Image();
  const url = URL.createObjectURL(file);
  try {
    img.src = url;
    await img.decode();
    const ratio = Math.min(1, 1400 / Math.max(img.naturalWidth, img.naturalHeight));
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(img.naturalWidth * ratio));
    canvas.height = Math.max(1, Math.round(img.naturalHeight * ratio));
    const ctx = canvas.getContext('2d');
    ctx.fillStyle = '#fff';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
    return canvas.toDataURL('image/jpeg', .8).split(',')[1];
  } finally { URL.revokeObjectURL(url); }
}
function resetPhoto() {
  photoRequest++;
  photo = '';
  $('photo').value = '';
  $('preview').hidden = true;
  $('preview').removeAttribute('src');
  $('removePhoto').hidden = true;
}
function changeDate(increment) {
  const next = dayStart(day);
  next.setDate(next.getDate() + increment);
  day = dateKey(next);
  renderDiary();
}
document.querySelectorAll('[data-view]').forEach(button => button.addEventListener('click', () => show(button.dataset.view)));
$('settings').onclick = () => show('preferences');
$('previous').onclick = () => changeDate(-1);
$('next').onclick = () => changeDate(1);
$('date').onchange = event => { if (event.currentTarget.value) day = event.currentTarget.value; renderDiary(); };
$('manual').onclick = () => edit(null);
$('filter').oninput = () => { historyLimit = 100; renderHistory(); };
$('cancelEdit').onclick = () => $('editor').close();
$('editor').addEventListener('close', popBack);
addEventListener('popstate', () => {
  if (history.state?.hug) return;
  if ($('editor').open) $('editor').close();
  show('diary');
});
$('deleteFood').onclick = () => {
  // confirm() never opens in the Mac's web view, so ask on the button itself.
  if ($('deleteFood').textContent === 'Delete') { status('deleteFood', 'Tap again to delete'); return; }
  deleteFood(editFood);
  $('editor').close();
};
$('foodForm').onsubmit = event => {
  event.preventDefault();
  const label = $('label').value.trim();
  const macros = Object.fromEntries(fields.map((key, i) => [key, editFields[i].valueAsNumber]));
  if (!label || !validNutrition(macros)) return;
  const originalValues = editFood && fields.every(key => Math.round(editFood[key] * 100) / 100 === macros[key]);
  const details = originalValues && editFood.label === label ? editFood.details : undefined;
  const values = originalValues ? Object.fromEntries(fields.map(key => [key, editFood[key]])) : macros;
  saveFood({ label, ...values, details, note: $('note').value.trim(), eatenAtMs: editFood?.eatenAtMs }, editFood?.id);
  $('editor').close();
};
$('choosePhoto').onclick = () => $('photo').click();
$('removePhoto').onclick = resetPhoto;
$('photo').onchange = async event => {
  const file = event.currentTarget.files[0];
  if (!file) return;
  const request = ++photoRequest;
  try {
    const converted = await cookPhoto(file);
    if (request !== photoRequest) return;
    photo = converted;
    $('preview').src = 'data:image/jpeg;base64,' + photo;
    $('preview').hidden = false;
    $('removePhoto').hidden = false;
  } catch { if (request === photoRequest) status('chatStatus', 'Could not open that photo. Try a JPEG or PNG.'); }
};
$('newChat').onclick = () => {
  if (chatBusy) return;
  turns = [];
  $('messages').replaceChildren();
  $('chatText').value = '';
  status('chatStatus', '');
  resetPhoto();
  $('chatText').focus();
};
$('chatText').addEventListener('keydown', event => {
  if (event.key !== 'Enter' || event.isComposing || event.keyCode === 229 ||
      event.shiftKey || event.altKey || event.ctrlKey || event.metaKey) return;
  event.preventDefault();
  if (!event.repeat) $('chatForm').requestSubmit();
});
document.addEventListener('keydown', event => {
  if (mac && invoke && event.key === 'Escape' && !event.defaultPrevented &&
      !event.isComposing && !$('editor').open) {
    event.preventDefault();
    void invoke('hide_window');
  }
});
$('chatForm').onsubmit = async event => {
  event.preventDefault();
  const message = $('chatText').value.trim();
  if (chatBusy || (!message && !photo)) return;
  if (!apiKey || !invoke) { status('chatStatus', 'Add a Claude Console API key in Settings.'); return; }
  if (turns.length >= 14) { status('chatStatus', 'Start a new chat to continue.'); return; }
  followToday();
  const picture = photo;
  const targetDate = day;
  const next = { role: 'user', text: message || 'Research the food in this photo.', photo: picture };
  const bubble = appendMessage('user', message, picture);
  setChatBusy(true);
  status('chatStatus', 'Researching nutrition…');
  try {
    const result = await invoke('analyze', { key: apiKey, turns: [...turns, next] });
    const reply = result.reply;
    const answer = typeof reply?.message === 'string' ? reply.message : 'Claude did not return an answer.';
    const candidates = Array.isArray(reply?.foods) ? reply.foods.slice(0, 12) : [];
    const urls = new Set(result.sources);
    const estimates = result.searched ? candidates.map(food => estimateFood(food, urls)) : [];
    if (result.model) status('model', result.model === 'claude-sonnet-5-5' ? 'Claude Sonnet 5.5' : result.model);
    const response = appendMessage('assistant', answer);
    estimates.filter(Boolean).forEach(food => showEstimate(response, food, targetDate));
    if (!result.searched || estimates.filter(Boolean).length < candidates.length) {
      response.append(element('p', candidates.length
        ? 'Sources were missing or disagreed for some items. Refine the meal or add those items manually.'
        : 'No sourced macros to log.', 'status'));
    }
    turns = [...turns, next, { role: 'assistant', replies: result.replies }];
    $('chatText').value = '';
    resetPhoto();
    status('chatStatus', '');
  } catch (error) {
    bubble.remove();
    status('chatStatus', String(error.message ?? error));
  } finally {
    setChatBusy(false);
    if (view === 'chat' && document.activeElement === document.body) $('chatText').focus();
  }
};
$('apiKey').value = apiKey;
$('claudeSettings').onsubmit = event => {
  event.preventDefault();
  const key = $('apiKey').value.trim();
  if (key && !key.startsWith('sk-ant-api')) { status('apiStatus', 'Use a Claude Console API key.'); return; }
  set('claude', key);
  apiKey = key;
  status('apiStatus', key ? 'Key saved on this device.' : 'Key removed.');
};
$('console').onclick = () => void openSource('https://platform.claude.com/settings/keys');
function fillSyncSettings() {
  $('endpoint').value = config.endpoint;
  $('pairing').value = config.code;
}
fillSyncSettings();
$('showKey').onclick = () => {
  const show = $('pairing').type === 'password';
  $('pairing').type = show ? 'text' : 'password';
  status('showKey', show ? 'Hide key' : 'Show key');
};
$('syncSettings').onsubmit = async event => {
  event.preventDefault();
  const code = $('pairing').value.trim();
  const endpoint = $('endpoint').value.trim();
  if (code && !endpoint) { status('syncStatus', 'Enter the server address.'); return; }
  try { if (code) await deriveKeys(code); }
  catch { status('syncStatus', 'Check your Hug pairing key.'); return; }
  config = { endpoint, code };
  set('sync', config);
  if (code) void sync();
  else status('syncStatus', 'Sync off');
};
function mobile(action, data = {}) {
  return invoke('mobile_action', { action, data: JSON.stringify(data) });
}
if (android && invoke) {
  $('reminders').hidden = false;
  $('updates').hidden = false;
  const fillReminders = settings => {
    $('enabled').checked = settings.enabled;
    $('interval').value = settings.interval;
    $('start').value = settings.start;
    $('end').value = settings.end;
  };
  fillReminders({ enabled: false, interval: 60, start: '09:00', end: '21:00' });
  mobile('reminder-settings').then(value => fillReminders(JSON.parse(value))).catch(() => {});
  $('reminders').onsubmit = async event => {
    event.preventDefault();
    try {
      status('reminderStatus', await mobile('save-reminders', {
        enabled: $('enabled').checked, interval: $('interval').valueAsNumber,
        start: $('start').value, end: $('end').value,
      }));
    } catch (error) { status('reminderStatus', String(error)); }
  };
  checkUpdate = async action => {
    try { status('updateStatus', await mobile(action)); }
    catch (error) { status('updateStatus', String(error)); }
  };
  $('exactReminder').onclick = () => {
    void mobile('exact-reminders').catch(error => status('reminderStatus', String(error)));
  };
  $('checkUpdate').onclick = () => void checkUpdate('update');
  void checkUpdate('auto-update');
}
if (!get('sync', null) && invoke && !android) {
  invoke('initial_sync').then(initial => {
    if (!initial || get('sync', null)) return;
    config = initial;
    set('sync', config);
    fillSyncSettings();
    void sync();
  }).catch(() => {});
}
if (history.state) history.replaceState(null, '');
renderDiary();
void sync();
setInterval(() => {
  followToday();
  void sync();
}, 30000);
document.addEventListener('visibilitychange', () => {
  if (!document.hidden) {
    followToday();
    void sync();
    void checkUpdate?.('auto-update');
  }
});
