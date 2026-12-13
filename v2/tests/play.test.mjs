import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { chromium } from 'playwright';
import { startPreview } from '../tools/preview.mjs';

let browser, server;
before(async () => {
  browser = await chromium.launch();
  server = await startPreview();
});
after(async () => {
  await browser?.close();
  await server?.close();
});

const button = (page, name) => page.getByRole('button', { name, exact: true });
const ready = page => page.locator('html[data-ready="true"]').waitFor({ state: 'attached' });
const visible = (page, text) => page.getByText(text, { exact: true }).waitFor();

async function open(t, query = '?capture=1', options = {}) {
  const page = await browser.newPage({ viewport: { width: 1672, height: 941 }, ...options });
  const errors = [];
  page.setDefaultTimeout(7000);
  page.on('pageerror', error => errors.push(error.message));
  page.on('response', response => {
    if (response.status() >= 400) errors.push(`${response.status()} ${response.url()}`);
  });
  t.after(async () => {
    await page.close();
    assert.deepEqual(errors, []);
  });
  await page.goto(server.url + query);
  await ready(page);
  return page;
}

test('opening incident can be rebooted and resumes charging as time advances', async t => {
  const page = await open(t);
  assert.equal(await page.getByRole('main').getByRole('button').count(), 8);
  await visible(page, '17:42');
  await visible(page, '386 / 500 kVA');
  await visible(page, 'Communication error');
  await button(page, 'Soft reboot').click();
  await visible(page, 'Rebooting');
  await button(page, 'Fast forward').click();
  await button(page, 'Bay 04, DC 150, charging').waitFor();
  await button(page, 'Pause').click();
  await visible(page, 'Charging rate');
  assert.notEqual(await page.locator('time').textContent(), '17:42');
});

test('build, upgrade, apply a power cap and price, reload and restart the station', async t => {
  const page = await open(t, '');
  const click = name => button(page, name).click();
  await click('Pause');
  await click('Build');
  await click('Build in bay 01');
  await click(/^Install Level 2/);
  await button(page, 'Bay 01, Level 2, available').waitFor();
  await click('Upgrade');
  await click(/^Upgrade to DC 50/);
  await button(page, 'Bay 01, DC 50, available').waitFor();
  await click('Reports');
  await visible(page, '$40,000');
  await click('Power');
  await page.getByRole('slider', { name: 'Power limit' }).press('Home');
  await click('Apply limit');
  await visible(page, '100 / 500 kVA');
  await click('Pricing');
  const price = page.getByRole('slider', { name: 'Price per kWh' });
  await price.press('End');
  await click('Apply price');
  await visible(page, '$0.90 / kWh');

  await page.reload();
  await ready(page);
  await click('Pause');
  await button(page, /^Bay 01, DC 50,/).waitFor();
  await click('Power');
  assert.equal(await page.getByRole('slider').inputValue(), '100');
  await click('Pricing');
  assert.equal(await price.inputValue(), '0.9');

  await click('Quick Charge Express');
  await click('Restart site');
  await click('Cancel');
  await button(page, /^Bay 01, DC 50,/).waitFor();
  await click('Restart site');
  await click('Confirm restart');
  await button(page, 'Bay 01, Vacant, empty').waitFor();
  await visible(page, 'Communication error');
  await click('Pricing');
  assert.equal(await price.inputValue(), '0.48');
});

test('timed capture crosses midnight, keeps the prior report and never writes a save', async t => {
  const page = await open(t, '?capture=1&at=200');
  await visible(page, 'Day 19');
  await visible(page, '00:22');
  assert.equal(await page.locator('.evening').evaluate(el => getComputedStyle(el).opacity), '1');
  await button(page, 'Reports').click();
  await visible(page, 'Day 19 · Today');
  await button(page, 'Previous day').click();
  await page.getByRole('region').getByText('Day 18', { exact: true }).waitFor();
  await button(page, 'Next day').click();
  await visible(page, 'Day 19 · Today');
  await page.goto(server.url);
  await ready(page);
  await visible(page, 'Day 18');
  await button(page, 'Soft reboot').waitFor();
});

test('zoom and drag move the camera without changing the selected bay, then 0 recenters', async t => {
  const page = await open(t);
  await button(page, 'Close').click();
  const bay = button(page, /^Bay 03,/);
  await bay.click();
  await visible(page, 'Charger 03');
  const start = await bay.boundingBox();
  await page.keyboard.press('=');
  const zoomed = await bay.boundingBox();
  assert.ok(zoomed.width > start.width);
  const x = zoomed.x + zoomed.width / 2;
  const y = zoomed.y + zoomed.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x - 60, y, { steps: 4 });
  await page.mouse.up();
  assert.ok((await bay.boundingBox()).x < zoomed.x - 40);
  assert.equal(await bay.getAttribute('aria-pressed'), 'true');
  await page.keyboard.press('0');
  assert.deepEqual(await bay.boundingBox(), start);
});

test('phone touch controls reach the charger and station menu in portrait and landscape', async t => {
  const page = await open(t, '?capture=1', {
    viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true,
  });
  const charger = button(page, /^Bay 04,/);
  const panel = await page.getByRole('region').boundingBox();
  const bay = await charger.boundingBox();
  assert.ok(panel.y + panel.height <= bay.y || panel.y >= bay.y + bay.height,
    'the portrait action card should leave the selected charger visible');
  await button(page, 'Close').tap();
  await charger.tap();
  await button(page, 'Soft reboot').tap();
  await visible(page, 'Rebooting');
  await page.setViewportSize({ width: 844, height: 390 });
  await button(page, 'Build').tap();
  await button(page, 'Build in bay 01').tap();
  await button(page, /^Install Level 2/).tap();
  await button(page, 'Bay 01, Level 2, available').waitFor();
  await visible(page, 'Charger 01');
});
