import { workoutPlanForDay, workoutKeyForDay } from '/assets/workout-plan.js';
import { runWorkoutTimer } from '/assets/workout-timer.js';

export async function mountWorkout() {
  const list = document.getElementById('workout-list');
  const message = document.getElementById('workout-message');
  const key = workoutKeyForDay(window.appDay.day), plan = workoutPlanForDay(window.appDay.day);
  document.getElementById('workout-label').textContent = plan?.name || 'Recovery';
  if (!plan) { list.textContent = 'Saturday rest · optional easy walk or gentle mobility'; return; }
  const day = +new Date(`${window.appDay.day}T00:00:00`);
  const headers = { 'X-Workout-Key': key, 'X-Day-Start-Ms': String(day) };
  let sessionId, completed = [], targets = [], busy = false;
  const drafts = new Map();
  const pendingIds = new Map(), timed = new Set();
  const setKey = (exercise, number) => `${exercise}:${number}`;
  const unit = (exercise) => exercise === 'plank' ? 'seconds' : 'reps';
  const loadUnit = (exercise) => ['goblet-squat', 'one-arm-row'].includes(exercise) ? 'kg · one dumbbell' : 'kg per dumbbell';
  const isCore = (exercise) => ['plank', 'reverse-crunch'].includes(exercise);
  const targetFor = (exercise) => targets.find(t => t.exerciseKey === exercise);
  const savedFor = (exercise, number) => completed.find(s => s.exerciseKey === exercise && s.setNumber === number);
  const valueFor = (exercise, number) => savedFor(exercise, number) || drafts.get(setKey(exercise, number)) || targetFor(exercise);
  const description = (exercise, value) => `${value.loadGrams ? `${value.loadGrams / 1000} kg` : 'Bodyweight'} · ${value.reps} ${unit(exercise)}${['one-arm-row', 'bulgarian-split-squat'].includes(exercise) ? ' / side' : ''}`;
  async function request(path, method, extra = {}) {
    const response = await fetch(`/api/workouts/${path}`, { method, headers: { ...headers, ...extra } });
    if (!response.ok) throw new Error('Workout could not be saved. Please retry.');
    return response;
  }
  async function reload() {
    const data = await (await request('today', 'GET')).json();
    sessionId = data.sessionId || sessionId || crypto.randomUUID();
    completed = data.completed; targets = data.targets;
  }
  async function mutate(action) {
    if (busy) return;
    busy = true;
    list.querySelectorAll('button').forEach(b => { b.disabled = true; });
    try { await action(); await reload(); message.textContent = ''; }
    catch (error) { message.textContent = error.message; }
    finally { busy = false; render(); }
  }
  async function save(exercise, number, value) {
    const id = setKey(exercise, number);
    if (!pendingIds.has(id)) pendingIds.set(id, crypto.randomUUID());
    await request('sets', 'POST', {
      'X-Exercise-Key': exercise, 'X-Set-Number': String(number),
      'X-Session-Id': sessionId, 'X-Set-Id': pendingIds.get(id),
      'X-Completed-At-Ms': String(window.appDay.timestamp()),
      'X-Load-Grams': String(value.loadGrams), 'X-Reps': String(value.reps),
    });
    pendingIds.delete(id); timed.delete(id);
  }
  function edit(exercise, name, number) {
    const raw = valueFor(exercise, number);
    const current = raw.reps ? raw : targetFor(exercise);
    const dialog = document.createElement('dialog');
    dialog.className = 'app-dialog workout-editor';
    dialog.setAttribute('aria-labelledby', 'set-editor-title');
    dialog.innerHTML = `<form><h2 id="set-editor-title"></h2><label class="load-label">Weight (<span></span>)<input name="load" type="number" min="0" max="200" step="0.25" required></label><label><span class="rep-label"></span><input name="reps" type="number" min="1" max="3600" step="1" required></label><label class="copy-label"><input name="copy" type="checkbox" checked> Use this weight and reps for remaining unfinished sets</label><p class="exercise-safety">Record what you actually did. For split squats, complete both sides before marking a set done. Stop if you feel pain.</p><p role="alert"></p><div class="timer-actions"><button type="button" class="cancel">Cancel</button><button type="submit">Save</button></div></form>`;
    dialog.querySelector('h2').textContent = `${name} · set ${number}`;
    dialog.querySelector('.load-label span').textContent = loadUnit(exercise);
    dialog.querySelector('.rep-label').textContent = exercise === 'plank' ? 'Seconds' : 'Reps';
    const form = dialog.querySelector('form');
    form.elements.load.value = current.loadGrams / 1000;
    form.elements.reps.value = current.reps;
    if (isCore(exercise)) { dialog.querySelector('.load-label').hidden = true; form.elements.load.value = 0; dialog.querySelector('.copy-label').lastChild.textContent = ` Use these ${unit(exercise)} for remaining unfinished sets`; }
    const close = () => { dialog.close(); dialog.remove(); };
    dialog.querySelector('.cancel').onclick = close;
    dialog.addEventListener('cancel', event => { event.preventDefault(); close(); });
    form.onsubmit = async event => {
      event.preventDefault();
      const value = { loadGrams: Math.round(Number(form.elements.load.value) * 1000), reps: Number(form.elements.reps.value) };
      form.querySelectorAll('button').forEach(b => { b.disabled = true; });
      try {
        if (savedFor(exercise, number)) { await save(exercise, number, value); await reload(); }
        else drafts.set(setKey(exercise, number), value);
        if (form.elements.copy.checked) {
          for (let n = number + 1; n <= 3; n++) if (!savedFor(exercise, n)) {
            drafts.set(setKey(exercise, n), { ...value });
            timed.delete(setKey(exercise, n));
          }
        }
        timed.delete(setKey(exercise, number));
        close(); render();
      } catch (error) {
        dialog.querySelector('[role="alert"]').textContent = error.message;
        form.querySelectorAll('button').forEach(b => { b.disabled = false; });
      }
    };
    document.body.append(dialog); dialog.showModal();
  }
  function render() {
    list.replaceChildren();
    for (const [exercise, name] of plan.exercises) {
      const target = targetFor(exercise);
      const row = document.createElement('div'); row.className = 'workout-row';
      row.innerHTML = `<div><div class="exercise-heading"><strong></strong><button type="button" class="exercise-help-button" aria-haspopup="dialog">?</button></div><span class="prescription"></span></div><div class="workout-sets"></div><div class="progression-feedback"></div>`;
      row.querySelector('strong').textContent = name;
      const help = row.querySelector('.exercise-help-button');
      help.dataset.exerciseHelp = exercise; help.dataset.exerciseName = name;
      help.setAttribute('aria-label', `How to do ${name}`);
      row.querySelector('.prescription').textContent = `3 × ${target.reps} ${unit(exercise)}${['one-arm-row', 'bulgarian-split-squat'].includes(exercise) ? ' / side' : ''}${isCore(exercise) ? '' : ` · ${target.loadGrams ? `${target.loadGrams / 1000} ${loadUnit(exercise)}` : 'Bodyweight'}`}`;
      for (let number = 1; number <= 3; number++) {
        const value = valueFor(exercise, number), saved = savedFor(exercise, number);
        const tile = document.createElement('div'); tile.className = 'workout-set-tile';
        const button = document.createElement('button'); button.type = 'button';
        button.dataset.telemetry = `workout.set.${exercise}.${number}`;
        button.className = saved ? 'workout-set-complete' : '';
        button.setAttribute('aria-pressed', String(Boolean(saved)));
        button.setAttribute('aria-label', `${name}, set ${number}: ${description(exercise, value)}. ${saved ? 'Undo completion' : 'Complete set'}`);
        // Historical completion-only records have no measured weight or reps: never invent them.
        button.textContent = saved && !saved.reps ? `✓ Set ${number} · untracked` : `${saved ? '✓ ' : ''}Set ${number}\n${isCore(exercise) ? '' : `${value.loadGrams ? `${value.loadGrams / 1000} kg` : 'BW'} × `}${value.reps}${exercise === 'plank' ? 's' : ''}`;
        button.onclick = () => mutate(async () => {
          if (saved) await request('sets', 'DELETE', { 'X-Exercise-Key': exercise, 'X-Set-Number': String(number) });
          else {
            let actual = value;
            if (exercise === 'plank' && !timed.has(setKey(exercise, number))) {
              const seconds = await runWorkoutTimer(name, number, `${value.reps} sec`);
              if (!seconds) return;
              actual = { ...value, reps: seconds };
              drafts.set(setKey(exercise, number), actual);
              timed.add(setKey(exercise, number));
            }
            await save(exercise, number, actual);
          }
        });
        const pencil = document.createElement('button'); pencil.type = 'button'; pencil.className = 'set-edit';
        pencil.dataset.telemetry = `workout.edit.${exercise}.${number}`;
        pencil.textContent = '✎'; pencil.setAttribute('aria-label', `Edit ${name}, set ${number}`);
        pencil.onclick = () => edit(exercise, name, number);
        tile.append(button, pencil); row.querySelector('.workout-sets').append(tile);
      }
      const feedback = row.querySelector('.progression-feedback');
      const done = completed.filter(s => s.exerciseKey === exercise);
      if (done.length === 3 && done.every(s => s.reps > 0)) {
        const label = document.createElement('span');
        label.textContent = exercise === 'plank' ? 'All holds controlled, with a little time to spare?' : 'Clean sets, with about two reps to spare?';
        feedback.append(label);
        for (const [text, ready] of [['Yes, ready to progress', 1], ['Keep this target', 0]]) {
          const button = document.createElement('button'); button.type = 'button'; button.textContent = text;
          button.dataset.telemetry = `workout.readiness.${exercise}.${ready}`;
          button.setAttribute('aria-pressed', String(ready ? done.every(s => s.ready) : !done.every(s => s.ready)));
          button.onclick = () => mutate(() => request('readiness', 'POST', { 'X-Exercise-Key': exercise, 'X-Ready': String(ready) }));
          feedback.append(button);
        }
      }
      const needsMoreWeight = !isCore(exercise) && done.length === 3 && done.every(s => s.ready && s.loadGrams >= 24000 && s.reps >= 12);
      const notice = needsMoreWeight ? 'Need more weight' : target.note;
      if (notice) { const note = document.createElement('span'); note.className = 'exercise-note'; note.setAttribute('role', 'status'); note.textContent = notice; feedback.append(note); }
      list.append(row);
    }
    const status = document.createElement('p'); status.className = 'exercise-note';
    const targetSets = plan.exercises.length * 3;
    status.textContent = completed.length === targetSets ? 'Workout complete.' : `${completed.length} of ${targetSets} sets complete.`;
    list.append(status);
  }
  list.textContent = 'Loading saved workout…';
  try { await reload(); render(); }
  catch { list.textContent = ''; message.textContent = 'Saved progress is unavailable. Reload to retry; logging is disabled until it loads.'; }
}
