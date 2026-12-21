import { test, expect } from '@playwright/test';

test('equalizer presets, custom values, bypass and reset persist across playback', async ({page}) => {
  await page.setViewportSize({width:390, height:844});
  await page.goto('/');
  const open = page.getByRole('button', {name:'Equalizer', exact:true});
  const toggle = page.getByRole('switch', {name:'Enable EQ'});
  const preset = page.getByLabel('Equalizer preset');
  const bass = page.getByRole('slider', {name:'60 Hz'});
  await open.click();
  await expect(toggle).not.toBeChecked();
  await preset.selectOption('Bass boost');
  await expect(toggle).toBeChecked();
  await expect(bass).toHaveValue('6');
  await bass.press('ArrowUp');
  await expect(bass).toHaveValue('7');
  await expect(preset).toHaveValue('Custom');
  await toggle.click();
  await page.reload();
  await page.locator('#demo').click();
  await expect(page.locator('#now-title')).toHaveText('Midnight signal');
  await open.click();
  await expect(toggle).not.toBeChecked();
  await expect(bass).toHaveValue('7');
  await toggle.click();
  await page.getByRole('button', {name:'Reset to flat'}).click();
  await expect(preset).toHaveValue('Flat');
  await expect(bass).toHaveValue('0');
  await page.keyboard.press('Escape');
  await expect(open).toBeFocused();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
});

test('audio graph cuts lows selectively and bypass restores the original signal', async ({page}) => {
  await page.goto('/');
  const levels = await page.evaluate(async () => {
    const {createEqualizer} = await import('/src/equalizer.js');
    const context = new OfflineAudioContext(1, 48000, 48000);
    const eq = createEqualizer(context);
    const gains = [-12, 0, 0, 0, 0, 0];
    eq.apply({enabled:true, gains}, true);
    eq.output.connect(context.destination);
    const tone = context.createOscillator();
    tone.frequency.value = 20;
    tone.frequency.setValueAtTime(2000, 0.3);
    tone.frequency.setValueAtTime(20, 0.65);
    tone.connect(eq.input);
    tone.start();
    const pause = context.suspend(0.68);
    const render = context.startRendering();
    await pause;
    eq.apply({enabled:false, gains});
    await context.resume();
    const samples = (await render).getChannelData(0);
    function peak(start) {
      return Math.max(...samples.slice(start, start + 4800));
    }
    return [peak(7200), peak(24000), peak(40800)];
  });
  expect(levels[0]).toBeCloseTo(0.25, 1);
  expect(levels[1]).toBeCloseTo(1, 2);
  expect(levels[2]).toBeCloseTo(1, 2);
});
