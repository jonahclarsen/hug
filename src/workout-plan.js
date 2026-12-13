export const workoutPlans = {
  'upper-a': { name: 'Upper A', exercises: [
    ['flat-db-bench', 'Flat dumbbell bench press', '8'],
    ['one-arm-row', 'One-arm dumbbell row', '8 / side'],
  ] },
  'lower-a': { name: 'Lower A + core', exercises: [
    ['goblet-squat', 'Goblet squat', '8'],
    ['db-rdl', 'Dumbbell Romanian deadlift', '8'],
    ['reverse-crunch', 'Reverse crunch', '8'],
  ] },
  'upper-b': { name: 'Upper B', exercises: [
    ['incline-db-bench', 'Incline dumbbell bench press', '8'],
    ['one-arm-row', 'One-arm dumbbell row', '8 / side'],
    ['seated-db-ohp', 'Seated dumbbell overhead press', '8'],
  ] },
  'lower-b': { name: 'Lower B + core', exercises: [
    ['bulgarian-split-squat', 'Bulgarian split squat', '8 / side'],
    ['plank', 'Plank', '30 sec'],
  ] },
};

// Preserve the exercise shown on past Upper B sessions.
export function workoutPlanForDay(day) {
  const key = workoutKeyForDay(day), plan = workoutPlans[key];
  if (key !== 'upper-b' || day >= '2026-09-17') return plan;
  return { ...plan, exercises: plan.exercises.map(exercise => exercise[0] === 'one-arm-row'
    ? ['chest-supported-row', 'Chest-supported dumbbell row', '8'] : exercise) };
}

// Sunday starts each training week; Saturday is always recovery.
// UTC calendar arithmetic avoids local daylight-saving changes shifting parity.
export function workoutKeyForDay(day) {
  const date = new Date(`${day}T00:00:00Z`);
  const weekday = date.getUTCDay();
  if (weekday === 6) return null;
  const sunday = +date - weekday * 86400000;
  const week = Math.floor((sunday - Date.UTC(2026, 0, 4)) / (7 * 86400000));
  const pair = Math.floor(weekday / 2);
  const variant = ((week + pair) % 2 + 2) % 2 === 0 ? 'a' : 'b';
  return `${weekday % 2 === 0 ? 'upper' : 'lower'}-${variant}`;
}
