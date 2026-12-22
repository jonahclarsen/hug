import assert from 'node:assert/strict';
import test, { after, before } from 'node:test';
import { deriveKeys, encryptDiary, generatePairingCode } from '../../app/sync.mjs';
import { food, open, start, stop } from './harness.mjs';

before(start);
after(stop);

const fill = async (page, label) => {
  await page.click('#manual');
  await page.fill('#label', label);
  for (const id of ['kcal', 'editProtein', 'editCarbs', 'editFat']) await page.fill('#' + id, '10');
  await page.click('#foodForm [type=submit]');
};
const localDay = ms => new Date(ms).toLocaleDateString('en-CA', { timeZone: 'America/Los_Angeles' });

test('deletes a food without the browser confirm panel', async () => {
  const page = await open({ local: { entries: { a: food('a', 'Toast', Date.now()) } } });
  await page.click('.entry button');
  await page.click('#deleteFood');
  assert.equal(page.saved().entries.a.deleted, undefined);
  await page.click('#deleteFood');
  await page.getByText('Nothing logged yet.').waitFor();
  assert.equal(page.saved().entries.a.deleted, true);
});

test('a half-confirmed delete does not carry over to the next food', async () => {
  const now = Date.now();
  const page = await open({ local: { entries: { a: food('a', 'Toast', now), b: food('b', 'Soup', now - 1) } } });
  await page.click('.entry:nth-child(1) button');
  await page.click('#deleteFood');
  await page.click('#cancelEdit');
  await page.click('.entry:nth-child(2) button');
  assert.equal(await page.textContent('#deleteFood'), 'Delete');
  await page.click('#deleteFood');
  assert.equal(page.saved().entries.b.deleted, undefined);
});

test('shows foods that synced while another screen was open', async () => {
  const code = generatePairingCode();
  const { key } = await deriveKeys(code);
  const remote = { revision: 1, envelope: await encryptDiary({ a: food('a', 'Mac toast', Date.now()) }, key) };
  const page = await open({ remote });
  await page.click('#settings');
  await page.fill('#endpoint', 'https://sync.example');
  await page.fill('#pairing', code);
  await page.click('#syncSettings [type=submit]');
  await page.getByText('Synced', { exact: true }).waitFor();
  await page.click('#preferences .back');
  await page.locator('#entries').getByText('Mac toast').waitFor({ timeout: 2000 });
});

test('logs to the new day when Hug was left open overnight', async () => {
  const page = await open({ now: '2026-03-04T22:00:00-08:00' });
  await page.clock.pauseAt(new Date('2026-03-04T23:59:55-08:00'));
  await page.clock.setSystemTime(new Date('2026-03-05T08:00:00-08:00'));
  await fill(page, 'Breakfast');
  await page.locator('#entries').getByText('Breakfast').waitFor();
  const [entry] = Object.values(page.saved().entries);
  assert.equal(localDay(entry.eatenAtMs), '2026-03-05');
});

test('stays on a past day the user chose', async () => {
  const page = await open({ now: '2026-03-04T22:00:00-08:00' });
  await page.click('#previous');
  await page.clock.setSystemTime(new Date('2026-03-05T08:00:00-08:00'));
  await fill(page, 'Late entry');
  await page.locator('#entries').getByText('Late entry').waitFor();
  assert.equal(localDay(Object.values(page.saved().entries)[0].eatenAtMs), '2026-03-03');
});

test('back returns to the diary from another screen', async () => {
  const page = await open();
  await page.click('[data-view=past]');
  await page.goBack();
  assert.equal(await page.isVisible('#diary'), true);
  await page.click('#settings');
  await page.click('#preferences .back');
  await page.waitForFunction(() => !document.getElementById('diary').hidden);
  await page.click('[data-view=past]');
  await page.goBack();
  assert.equal(await page.isVisible('#diary'), true);
  assert.deepEqual(page.errors, []);
});

test('back closes the editor and keeps the diary open', async () => {
  const page = await open();
  await page.click('#manual');
  await page.goBack();
  assert.equal(await page.isVisible('#editor'), false);
  assert.equal(await page.isVisible('#diary'), true);
  await fill(page, 'Soup');
  await page.locator('#entries').getByText('Soup').waitFor();
  await page.waitForFunction(() => !history.state?.hug);
});

test('shows a long history in steps and searches all of it', async () => {
  const entries = Object.fromEntries(Array.from({ length: 250 }, (_, i) => ['f' + i, food('f' + i, 'Meal ' + i, Date.now() - i * 3600e3)]));
  const page = await open({ local: { entries } });
  await page.click('[data-view=past]');
  assert.equal(await page.locator('#history .entry').count(), 100);
  await page.click('.more');
  assert.equal(await page.locator('#history .entry').count(), 200);
  await page.fill('#filter', 'Meal 249');
  assert.equal(await page.locator('#history .entry').count(), 1);
});

test('does not accept a blank food name', async () => {
  const page = await open();
  await fill(page, '   ');
  assert.equal(await page.isVisible('#editor'), true);
  assert.equal(await page.$eval('#label', input => input.validity.patternMismatch), true);
});

test('explains a wrong pairing key and a missing server', async () => {
  const { key } = await deriveKeys(generatePairingCode());
  const remote = { revision: 1, envelope: await encryptDiary({ a: food('a', 'Toast', Date.now()) }, key) };
  const page = await open({ remote });
  await page.click('#settings');
  await page.fill('#pairing', generatePairingCode());
  await page.click('#syncSettings [type=submit]');
  await page.waitForFunction(() => document.getElementById('syncStatus').textContent, null, { timeout: 2000 });
  assert.match(await page.textContent('#syncStatus'), /server/i);
  await page.fill('#endpoint', 'https://sync.example');
  await page.click('#syncSettings [type=submit]');
  await page.waitForFunction(() => /Saved on this device/.test(document.getElementById('syncStatus').textContent));
  assert.match(await page.textContent('#syncStatus'), /pairing key/i);
  assert.equal(remote.revision, 1);
});
