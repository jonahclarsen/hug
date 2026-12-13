import assert from 'node:assert/strict';
import test from 'node:test';
import { estimateFood } from '../app/nutrition.mjs';
import { deriveKeys, encryptDiary, decryptDiary, generatePairingCode, mergeDiaries, needsUpload } from '../app/sync.mjs';

const first = { url: 'https://food-a.example/rice', kind: 'reference', kcal: 130, carbs: 28, fat: .3, protein: 2.7 };
const second = { ...first, url: 'https://food-b.example/rice', kcal: 138 };
const rice = (...sources) => ({ label: 'Rice', ingredients: [{ label: 'Cooked rice', grams: 150, sources }] });

test('calculates portion macros from comparable, corroborated sources', () => {
  const meal = estimateFood(rice(first, second), new Set([first.url, second.url]));
  assert.equal(meal.kcal, 201);
  assert.equal(meal.carbs, 42);
  assert.equal(meal.details[0].singleReference, false);
});

test('rejects conflicting lookups and URLs Claude did not retrieve', () => {
  const dry = { ...second, kcal: 365, carbs: 80 };
  assert.equal(estimateFood(rice(first, dry), new Set([first.url, dry.url])), null);
  assert.equal(estimateFood(rice(first), new Set()), null);
});

test('uses an exact official product and marks a single generic reference', () => {
  const official = { ...second, kind: 'official', kcal: 160 };
  const urls = new Set([first.url, official.url]);
  assert.equal(estimateFood(rice(first, official), urls).kcal, 240);
  assert.equal(estimateFood(rice(first), urls).details[0].singleReference, true);
});

test('sync separates access and encryption, randomizes ciphertext, and detects wrong keys', async () => {
  const code = generatePairingCode();
  const phone = await deriveKeys(code);
  const mac = await deriveKeys(code);
  const pantry = { a: { label: 'test meal', changedAt: 123, change: 'a' } };
  assert.equal(phone.auth, mac.auth);
  assert.equal(phone.auth.length, 64);
  const encrypted = await encryptDiary(pantry, phone.key);
  assert.ok(!encrypted.includes('test meal'));
  assert.notEqual(encrypted, await encryptDiary(pantry, phone.key));
  assert.deepEqual(await decryptDiary(encrypted, mac.key), pantry);
  await assert.rejects(decryptDiary(encrypted, (await deriveKeys(generatePairingCode())).key));
});

test('concurrent edits converge and an older copy cannot resurrect a deleted meal', () => {
  const added = { a: { changedAt: 1, change: 'a' }, b: { changedAt: 1, change: 'b' } };
  const deleted = { a: { changedAt: 2, change: 'c', deleted: true } };
  const merged = mergeDiaries(added, deleted);
  assert.deepEqual(merged, mergeDiaries(deleted, added));
  assert.equal(merged.a.deleted, true);
  assert.equal(needsUpload(merged, deleted), true);
  assert.equal(needsUpload(merged, merged), false);
});
