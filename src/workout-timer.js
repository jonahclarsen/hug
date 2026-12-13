export function durationRange(target) {
  const match = /^(\d+)(?:[–-](\d+))?\s*sec$/.exec(target);
  if (!match) throw new Error('Invalid duration target');
  const min = Number(match[1]), max = Number(match[2] || match[1]);
  if (min < 1 || max < min || max > 3600) throw new Error('Invalid duration range');
  return { min, max };
}
export const secondsRemaining = (deadline, now) => Math.max(0, Math.ceil((deadline - now) / 1000));
let active = false;

export function runWorkoutTimer(name, setNumber, target) {
  if (active) return Promise.resolve(false);
  const { min, max } = durationRange(target);
  active = true;
  return new Promise((resolve) => {
    const dialog = document.createElement('dialog');
    dialog.className = 'app-dialog workout-timer';
    dialog.setAttribute('aria-labelledby', 'timer-title');
    dialog.innerHTML = `<h2 id="timer-title"></h2><label for="timer-duration">Duration: <output id="timer-duration-label"></output> seconds</label><input id="timer-duration" type="range" step="1"><p class="timer-countdown" role="timer" aria-label="Seconds remaining"></p><p class="timer-status" role="status">Choose your duration, get into position, then start.</p><p class="exercise-safety">Keep this page open and your phone awake. Sound may be delayed or muted if the browser is in the background or the phone is locked.</p><div class="timer-actions"><button type="button" class="z-btn" id="timer-start">Start</button><button type="button" class="z-btn" id="timer-cancel">Cancel</button></div>`;
    dialog.querySelector('h2').textContent = `${name} · set ${setNumber}`;
    const slider = dialog.querySelector('input');
    slider.min = '1'; slider.max = String(Math.max(60, max)); slider.value = String(min);
    const countdown = dialog.querySelector('.timer-countdown');
    const status = dialog.querySelector('.timer-status');
    const showSelection = () => {
      dialog.querySelector('output').textContent = slider.value;
      countdown.textContent = `${slider.value}s`;
    };
    slider.oninput = showSelection; showSelection();
    let interval, audio, wakeLock, finished = false, deadline;
    const finish = (complete) => {
      if (finished) return;
      finished = true; active = false;
      clearInterval(interval);
      document.removeEventListener('visibilitychange', tick);
      void wakeLock?.release().catch(() => {});
      if (audio) setTimeout(() => { void audio.close().catch(() => {}); }, 900);
      dialog.close(); dialog.remove(); resolve(complete);
    };
    const beep = () => {
      if (!audio || audio.state !== 'running') return;
      for (let i = 0; i < 3; i++) {
        const oscillator = audio.createOscillator(), gain = audio.createGain();
        oscillator.connect(gain); gain.connect(audio.destination);
        const start = audio.currentTime + i * 0.25;
        oscillator.frequency.value = 880;
        gain.gain.setValueAtTime(0, start);
        gain.gain.linearRampToValueAtTime(0.18, start + 0.01);
        gain.gain.linearRampToValueAtTime(0, start + 0.18);
        oscillator.start(start); oscillator.stop(start + 0.2);
      }
    };
    function tick() {
      const left = secondsRemaining(deadline, Date.now());
      countdown.textContent = `${left}s`;
      if (left === 0) { beep(); finish(Number(slider.value)); }
    }
    dialog.querySelector('#timer-start').onclick = async (event) => {
      event.currentTarget.disabled = true; slider.disabled = true;
      event.currentTarget.textContent = 'Running…';
      try { audio = new AudioContext(); await audio.resume(); } catch { /* Visual countdown still works without audio. */ }
      if (finished) { void audio?.close(); return; }
      deadline = Date.now() + Number(slider.value) * 1000;
      status.textContent = 'Timer running. Cancelling will not complete this set.';
      if (navigator.wakeLock) void navigator.wakeLock.request('screen').then((lock) => {
        if (finished) void lock.release(); else wakeLock = lock;
      }).catch(() => {});
      interval = setInterval(tick, 100);
      document.addEventListener('visibilitychange', tick);
      tick();
    };
    dialog.querySelector('#timer-cancel').onclick = () => finish(false);
    dialog.addEventListener('cancel', (event) => { event.preventDefault(); finish(false); });
    dialog.addEventListener('close', () => finish(false));
    document.body.append(dialog); dialog.showModal();
  });
}
