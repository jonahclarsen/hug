// Photos: Free Exercise DB (Unlicense/public domain), pinned to a reviewed revision.
// Instructions are shortened and adapted to this plan; equipment differences are explicit.
export const imageBase = 'https://raw.githubusercontent.com/yuhonas/free-exercise-db/a859101d633a01c4a1a920d6a8ce41dabba0705f/exercises/';
export const exerciseGuides = {
  'goblet-squat': {
    image: 'Goblet_Squat', note: 'Photos show a kettlebell. For your dumbbell, hold one end securely with both hands at chest height.',
    steps: ['Stand with feet about shoulder-width apart, weight held close to your chest.', 'Bend your hips and knees, keeping your heels down and knees following the direction of your toes. Lower only as far as you can control.', 'Push through your feet to stand tall. Keep the weight close throughout.'],
    cue: 'Keep your chest lifted; avoid rounding your back or letting your knees collapse inward.',
  },
  'flat-db-bench': {
    image: 'Dumbbell_Bench_Press',
    steps: ['Lie on a flat bench with feet planted. Hold the dumbbells beside your chest with wrists above elbows.', 'Press the weights up over your chest without banging them together.', 'Lower slowly to a comfortable depth, keeping your shoulders supported on the bench.'],
    cue: 'Keep wrists straight and elbows slightly tucked rather than flared straight out.',
  },
  'one-arm-row': {
    image: 'One-Arm_Dumbbell_Row',
    steps: ['Support one hand and knee on a stable bench. Keep your back level; let the other arm hang with the dumbbell.', 'Pull your elbow back toward your hip, keeping your torso still.', 'Lower under control, then repeat on the other side.'],
    cue: 'Avoid twisting your torso or shrugging the weight up.',
  },
  'db-rdl': {
    image: 'Romanian_Deadlift', note: 'Photos show the barbell version of the hip hinge. Your plan uses two dumbbells held close to the front of your legs, starting from standing.',
    steps: ['Stand tall with dumbbells in front of your thighs. Soften your knees and brace your trunk.', 'Push your hips backward, sliding the weights close to your legs. Keep your back neutral and stop when you feel a hamstring stretch before your back rounds.', 'Drive your hips forward to stand tall without leaning backward.'],
    cue: 'This is a hip hinge, not a squat. You do not need to reach the floor.',
  },
  'reverse-crunch': {
    image: 'Reverse_Crunch',
    steps: ['Lie on your back with arms beside you, knees bent and lifted above your hips.', 'Gently curl your pelvis toward your ribs so your hips lift slightly off the floor.', 'Lower slowly back to the starting position without swinging your legs.'],
    cue: 'Think small, controlled pelvic curl—not throwing your knees toward your face.',
  },
  'bulgarian-split-squat': {
    image: 'Split_Squat_with_Dumbbells',
    steps: ['Place your rear foot on a stable low bench and your front foot far enough forward to balance. Start without weights if needed.', 'Bend the front knee and hip to lower straight down, keeping the front foot planted.', 'Push through the front foot to rise. Finish your reps, then switch sides.'],
    cue: 'Keep the front knee tracking with your toes. Use a support for balance if needed.',
  },
  'incline-db-bench': {
    image: 'Incline_Dumbbell_Press',
    steps: ['Set the bench to a modest incline, about 30–45°. Plant your feet and hold the weights beside your upper chest.', 'Press upward over your chest while keeping your back supported.', 'Lower slowly with wrists stacked above elbows.'],
    cue: 'Avoid shrugging your shoulders or excessively arching your lower back.',
  },
  'chest-supported-row': {
    image: 'Dumbbell_Incline_Row',
    steps: ['Lie chest-down against an incline bench with feet securely supported. Let the dumbbells hang, palms facing each other.', 'Pull your elbows back and bring the weights toward your sides.', 'Pause briefly, then lower slowly without lifting your chest off the pad.'],
    cue: 'Keep your neck neutral and let the bench support you; do not bounce.',
  },
  'seated-db-ohp': {
    image: 'Dumbbell_Shoulder_Press',
    steps: ['Sit on a bench with back support and feet planted. Bring the dumbbells to shoulder height.', 'Press upward with wrists over elbows, keeping your ribs down.', 'Lower slowly to a comfortable shoulder-height position.'],
    cue: 'Do not lean back to finish a rep. Use a lighter weight if your back arches.',
  },
  plank: {
    image: 'Plank',
    steps: ['Place your forearms on the floor with elbows under shoulders. Extend your legs and support yourself on your toes.', 'Brace your abdomen and glutes so your head, hips and heels form a straight line.', 'Breathe steadily for the planned hold. Stop the set when you cannot maintain that position.'],
    cue: 'Avoid sagging hips or holding your breath. Use a shorter hold to maintain control.',
  },
};

if (typeof document !== 'undefined') {
  const dialog = document.createElement('dialog');
  dialog.className = 'app-dialog exercise-dialog';
  dialog.setAttribute('aria-labelledby', 'exercise-help-title');
  dialog.innerHTML = `<div class="app-dialog-header"><h2 id="exercise-help-title"></h2><button type="button" class="z-btn z-btn-sm" aria-label="Close exercise guide" autofocus>Close</button></div><div class="exercise-photos"></div><p class="exercise-note"></p><ol class="exercise-steps"></ol><p class="exercise-cue"></p><p class="exercise-safety">Start light while learning. Stop if you feel sharp pain; ask a qualified trainer to check your form if unsure.</p><a class="exercise-source" target="_blank" rel="noopener noreferrer">Photos: Free Exercise DB · public domain ↗</a>`;
  document.body.append(dialog);
  dialog.querySelector('button').onclick = () => dialog.close();
  dialog.onclick = (event) => { if (event.target === dialog) {
    const r = dialog.getBoundingClientRect();
    if (event.clientX < r.left || event.clientX > r.right || event.clientY < r.top || event.clientY > r.bottom) dialog.close();
  } };
  document.addEventListener('click', (event) => {
    const trigger = event.target.closest('[data-exercise-help]');
    if (!trigger) return;
    const guide = exerciseGuides[trigger.dataset.exerciseHelp];
    if (!guide) return;
    const name = trigger.dataset.exerciseName;
    dialog.querySelector('h2').textContent = name;
    const photos = dialog.querySelector('.exercise-photos');
    photos.replaceChildren();
    for (let i = 0; i < 2; i++) {
      const figure = document.createElement('figure');
      const img = document.createElement('img');
      img.alt = `${name} — demonstration position ${i + 1}${guide.note ? ' (equipment variation; see note below)' : ''}`;
      img.referrerPolicy = 'no-referrer';
      img.src = `${imageBase}${guide.image}/${i}.jpg`;
      img.onerror = () => { img.hidden = true; caption.textContent = 'Photo unavailable. Instructions below still work.'; };
      const caption = document.createElement('figcaption');
      caption.textContent = `Position ${i + 1}`;
      figure.append(img, caption); photos.append(figure);
    }
    dialog.querySelector('.exercise-note').textContent = guide.note || '';
    const steps = dialog.querySelector('ol');
    steps.replaceChildren(...guide.steps.map((text) => { const li = document.createElement('li'); li.textContent = text; return li; }));
    dialog.querySelector('.exercise-cue').textContent = guide.cue;
    dialog.querySelector('a').href = `https://github.com/yuhonas/free-exercise-db/tree/a859101d633a01c4a1a920d6a8ce41dabba0705f/exercises/${guide.image}`;
    dialog.showModal();
    dialog.scrollTop = 0;
  });
}
