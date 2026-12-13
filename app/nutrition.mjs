// Food-entry fields and manual bounds match the original Rust diary.
export const fields = ['kcal', 'protein', 'carbs', 'fat'];

export function validNutrition(food) {
  return fields.every(key => Number.isFinite(food[key]) && food[key] >= 0 && food[key] <= (key === 'kcal' ? 20000 : 2000));
}

function comparable(a, b) {
  return fields.every(key => {
    const floor = key === 'kcal' ? 20 : 2;
    return Math.abs(a[key] - b[key]) <= Math.max(floor, .25 * Math.max(a[key], b[key]));
  });
}

function sourceHost(source) {
  return new URL(source.url).hostname.replace(/^www\./, '');
}

function independent(sources) {
  const hosts = new Set();
  return sources.filter(source => {
    const host = sourceHost(source);
    if (hosts.has(host)) return false;
    hosts.add(host);
    return true;
  });
}

export function estimateFood(food, searchUrls) {
  if (!food || typeof food.label !== 'string' || !food.label.trim() || food.label.length > 200) return null;
  if (!Array.isArray(food.ingredients) || !food.ingredients.length || food.ingredients.length > 20) return null;
  const totals = Object.fromEntries(fields.map(key => [key, 0]));
  const details = [];
  for (const ingredient of food.ingredients) {
    if (!ingredient || typeof ingredient.label !== 'string' || !Number.isFinite(ingredient.grams) ||
        ingredient.grams <= 0 || ingredient.grams > 20000 || !Array.isArray(ingredient.sources)) return null;
    const sources = ingredient.sources.filter(source => source && searchUrls.has(source.url) &&
      ['official', 'reference'].includes(source.kind) && validNutrition(source));
    const official = sources.find(source => source.kind === 'official');
    const references = independent(sources.filter(source => source.kind === 'reference'));
    const chosen = official ? [official] : references;
    if (!chosen.length || chosen.some((source, i) => chosen.slice(i + 1).some(other => !comparable(source, other)))) return null;
    fields.forEach(key => {
      const per100g = chosen.reduce((sum, source) => sum + source[key], 0) / chosen.length;
      totals[key] += per100g * ingredient.grams / 100;
    });
    details.push({ label: ingredient.label, grams: ingredient.grams, sources: chosen, singleReference: !official && chosen.length === 1 });
  }
  if (!validNutrition(totals)) return null;
  return { label: food.label.trim(), ...totals, details,
    note: typeof food.assumption === 'string' ? food.assumption.slice(0, 1000) : '' };
}
