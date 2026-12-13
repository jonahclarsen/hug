(() => {
  const $ = id => document.getElementById(id);
  const key = date => `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;
  const valid = day => typeof day === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(day)
    && key(new Date(`${day}T12:00:00`)) === day;
  const now = new Date();
  const today = key(now);
  const requested = new URLSearchParams(location.search).get('day');
  const day = valid(requested) ? requested : today;
  let transitioning = false;

  // A document represents one committed day for every dashboard component.
  // Refresh the whole document at rollover before allowing another interaction.
  function ensureCurrent(now = new Date()) {
    if (transitioning) return false;
    if (key(now) === today) return true;
    transitioning = true;
    location.reload();
    return false;
  }

  function render() {
    if (!$('food-log-date')) return;
    // Browsers can restore form values independently of JS, including on BFCache
    // return. The picker is a view of committed state, never a source for saves.
    $('food-log-date').value = day;
    $('today-date').textContent = new Intl.DateTimeFormat(undefined, {
      weekday: 'long', day: 'numeric', month: 'long',
    }).format(new Date(`${day}T12:00:00`));
    const otherDay = day !== today;
    document.documentElement.classList.toggle('viewing-other-day', otherDay);
    $('day-notice').hidden = !otherDay;
    $('day-notice-label').textContent = otherDay ? `${day < today ? 'Past' : 'Future'} day · ${day}` : '';
  }

  function navigate(next) {
    if (!ensureCurrent()) return;
    if (!valid(next)) { render(); return; }
    const url = new URL(location.href);
    if (next === today) url.searchParams.delete('day');
    else url.searchParams.set('day', next);
    render();
    transitioning = true;
    location.assign(url);
  }

  window.appDay = Object.freeze({
    day, today, key, navigate, ensureCurrent,
    timestamp: () => {
      const now = new Date();
      if (!ensureCurrent(now)) throw new Error('Refreshing the dashboard day. Please retry.');
      return day === today ? +now : +new Date(`${day}T12:00:00`);
    },
  });

  const revisit = () => {
    if (document.visibilityState !== 'hidden' && ensureCurrent()) render();
  };
  document.addEventListener('visibilitychange', revisit);
  window.addEventListener('focus', revisit);
  window.addEventListener('pageshow', event => {
    if (event.persisted) transitioning = false;
    revisit();
  });
  // These checks use the local clock, with no network polling. The interval also
  // covers clock/timezone changes and browsers that delay the midnight timer.
  setInterval(() => { if (document.visibilityState !== 'hidden') ensureCurrent(); }, 60_000);
  const midnight = new Date(now);
  midnight.setHours(24, 0, 0, 0);
  setTimeout(revisit, +midnight - +now + 25);

  // Resume events and timers can arrive after a tap. Stop that tap from writing
  // against yesterday, or against the old day while navigation is in flight.
  for (const name of ['click', 'submit', 'change']) document.addEventListener(name, event => {
    if (!ensureCurrent()) {
      event.preventDefault();
      event.stopImmediatePropagation();
    } else if (name !== 'change' && event.target !== $('food-log-date')) render();
  }, true);

  document.addEventListener('DOMContentLoaded', () => {
    $('food-log-date').onchange = () => navigate($('food-log-date').value);
    for (const [id, offset] of [['food-prev-day', -1], ['food-next-day', 1]]) $(id).onclick = () => {
      const date = new Date(`${day}T12:00:00`);
      date.setDate(date.getDate() + offset);
      navigate(key(date));
    };
    $('food-today').onclick = $('day-notice-today').onclick = () => navigate(key(new Date()));
    revisit();
  });
})();
