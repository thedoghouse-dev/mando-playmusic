import './equalizer.css';

const frequencies = [60, 200, 600, 2000, 6000, 14000];
const presets = {
  Flat: [0, 0, 0, 0, 0, 0],
  'Bass boost': [6, 3, 0, 0, 0, 0],
  Vocals: [-3, -1, 2, 4, 2, 0],
  Bright: [-2, 0, 0, 1, 3, 5],
  Rock: [4, 2, -2, 1, 3, 4],
  Warm: [2, 3, 1, 0, -2, -3],
};

export function createEqualizer(context) {
  const input = context.createGain();
  let output = input;
  const filters = frequencies.map((frequency, index) => {
    const filter = context.createBiquadFilter();
    filter.type = index === 0 ? 'lowshelf' : index === frequencies.length - 1 ? 'highshelf' : 'peaking';
    filter.frequency.value = Math.min(frequency, context.sampleRate * 0.48);
    filter.Q.value = 1;
    output.connect(filter);
    output = filter;
    return filter;
  });

  function apply({enabled, gains}, initial = false) {
    const levels = enabled ? gains : presets.Flat;
    const now = context.currentTime;
    function set(param, value) {
      if (initial) param.value = value;
      else param.setTargetAtTime(value, now, 0.012);
    }
    // Reserve headroom for boosts without changing the player's volume setting.
    set(input.gain, 10 ** (-Math.max(0, ...levels) / 20));
    filters.forEach((filter, i) => set(filter.gain, levels[i]));
  }
  return { input, output, apply };
}

export function mountEqualizer(button, saved, save) {
  let graph;
  let enabled = saved?.enabled === true;
  let gains = frequencies.map((_, i) => {
    const value = saved?.gains?.[i];
    return Number.isInteger(value) && Math.abs(value) <= 12 ? value : 0;
  });
  const dialog = document.createElement('dialog');
  dialog.id = 'eq-dialog';
  dialog.setAttribute('aria-labelledby', 'eq-title');
  dialog.innerHTML = `
    <div class="dialog-heading">
      <h2 id="eq-title">Equalizer</h2>
      <button class="icon-button" aria-label="Close equalizer"><i data-lucide="x"></i></button>
    </div>
    <div class="eq-toolbar">
      <label><input type="checkbox" role="switch"> Enable EQ</label>
      <select aria-label="Equalizer preset">
        ${Object.keys(presets).map(name => `<option>${name}</option>`).join('')}
        <option disabled>Custom</option>
      </select>
    </div>
    <div class="eq-bands">
      ${frequencies.map(hz => `<label>
        <output></output>
        <input type="range" min="-12" max="12" aria-label="${hz} Hz" aria-orientation="vertical">
        <span>${hz >= 1000 ? hz / 1000 + 'k' : hz}</span>
      </label>`).join('')}
    </div>
    <div class="eq-footer"><span>Frequency (Hz) &middot; Gain (dB)</span><button class="secondary">Reset to flat</button></div>`;
  document.body.append(dialog);
  const toggle = dialog.querySelector('input[role=switch]');
  const preset = dialog.querySelector('select');
  const sliders = dialog.querySelectorAll('input[type=range]');

  function render() {
    toggle.checked = enabled;
    button.classList.toggle('active', enabled);
    preset.value = Object.keys(presets).find(name => gains.every((v, i) => v === presets[name][i])) ?? 'Custom';
    button.title = enabled ? 'Equalizer: ' + preset.value : 'Equalizer off';
    sliders.forEach((slider, i) => {
      const db = (gains[i] > 0 ? '+' : '') + gains[i];
      slider.value = gains[i];
      slider.previousElementSibling.textContent = db;
      slider.setAttribute('aria-valuetext', db + ' dB');
    });
  }
  function update(active) {
    enabled = active;
    graph?.apply({enabled, gains});
    save({enabled, gains});
    render();
  }
  button.onclick = () => dialog.showModal();
  dialog.querySelector('.icon-button').onclick = () => dialog.close();
  toggle.onchange = () => update(toggle.checked);
  preset.onchange = () => {
    gains = [...presets[preset.value]];
    update(true);
  };
  dialog.querySelector('.secondary').onclick = () => {
    gains = [...presets.Flat];
    update(enabled);
  };
  sliders.forEach((slider, i) => {
    slider.oninput = () => {
      gains[i] = slider.valueAsNumber;
      update(true);
    };
  });
  render();
  return {
    createGraph(context) {
      graph = createEqualizer(context);
      graph.apply({enabled, gains}, true);
      return graph;
    }
  };
}
