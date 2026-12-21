const ICONS = {
  headset: '<path d="M3 10a4 4 0 0 1 4-4h10a4 4 0 0 1 4 4v4a3 3 0 0 1-3 3h-2.2a2 2 0 0 1-1.7-.9l-.5-.8a1.9 1.9 0 0 0-3.2 0l-.5.8a2 2 0 0 1-1.7.9H6a3 3 0 0 1-3-3z"/>',
  hub: '<rect x="3" y="9" width="18" height="6" rx="2"/><path d="M7 12h.01M11 12h.01M15 12h.01M12 9V5M12 5l-2 2M12 5l2 2"/>',
  display: '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M9 20h6M12 16v4"/>',
  card: '<path d="M7 3h8l3 3v13a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V4a1 1 0 0 1 1-1z"/><path d="M9.5 3v4M12 3v4M14.5 3.5V7"/>',
  storage: '<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M4 14h16M16.5 16.5h.01"/>',
  camera: '<rect x="3" y="7" width="13" height="10" rx="2"/><path d="M16 11l5-3v8l-5-3"/>',
  keyboard: '<rect x="2.5" y="6" width="19" height="12" rx="2"/><path d="M6 10h.01M9.5 10h.01M13 10h.01M16.5 10h.01M7 14h10"/>',
  pointer: '<rect x="7" y="3" width="10" height="18" rx="5"/><path d="M12 7v3"/>',
  phone: '<rect x="7" y="2.5" width="10" height="19" rx="2.5"/><path d="M11 18.5h2"/>',
  audio: '<path d="M4 14v-2a8 8 0 0 1 16 0v2"/><rect x="3" y="14" width="4" height="6" rx="1.5"/><rect x="17" y="14" width="4" height="6" rx="1.5"/>',
  network: '<rect x="4" y="5" width="16" height="12" rx="2"/><path d="M8 17v2h8v-2M8 9v3M12 9v3M16 9v3"/>',
  charger: '<path d="M13 2 5 13h6l-1 9 8-11h-6z"/>',
  device: '<rect x="8" y="3" width="8" height="12" rx="1.5"/><path d="M10.5 7h.01M13.5 7h.01M12 15v6"/>',
};
const SOCKETS = {
  'USB-C': '<svg class="socket" width="20" height="10" viewBox="0 0 20 10" aria-hidden="true"><rect width="20" height="10" rx="5" fill="currentColor"/></svg>',
  'MagSafe 3': '<svg class="socket" width="20" height="10" viewBox="0 0 20 10" aria-hidden="true"><rect width="20" height="10" rx="3" fill="currentColor"/><path d="M4 5h12" stroke="#c9a24a" stroke-width="1.6" stroke-dasharray="1.6 1.8"/></svg>',
  'HDMI': '<svg class="socket" width="20" height="10" viewBox="0 0 20 10" aria-hidden="true"><path d="M0 0h20v6l-3 4H3L0 6z" fill="currentColor"/></svg>',
  'SD Card': '<svg class="socket" width="20" height="10" viewBox="0 0 20 10" aria-hidden="true"><rect y="3" width="20" height="4" rx="1" fill="currentColor"/></svg>',
};

const el = (tag, cls, text) => {
  const n = document.createElement(tag);
  if (cls) n.className = cls;
  if (text != null) n.textContent = text;
  return n;
};
const num = (n, digits = 1) => {
  const r = Number(n.toFixed(digits));
  return String(r);
};
const watts = (w) => `${num(w, w < 20 ? 1 : 0)} W`;
const amps = (ma) => {
  const a = Math.abs(ma) / 1000;
  return a >= 1 ? `${num(a, 1)} A` : `${Math.round(Math.abs(ma) / 10) * 10} mA`;
};
const duration = (min) => (min >= 60 ? `${Math.floor(min / 60)} h ${min % 60} min` : `${min} min`);

// The colour of a device that sends power to the Mac follows how the Mac's battery is doing.
function supplierState(mac) {
  if (!mac) return 'charging';
  return mac.state === 'draining' ? 'draining' : mac.state === 'holding' ? 'holding' : 'charging';
}

// What can be said about a device that reports no battery, from what the port measures.
function drawText(d, port) {
  if (!port || port.draw_w == null) return d.note ? 'No data link' : 'Powered, no battery to read';
  const w = port.draw_w;
  const on = d.note ? 'Off or not sharing data' : 'On';
  if (w < 0.3) return `${on}, drawing almost nothing`;
  return `${on}, drawing ${watts(w)}`;
}

function statusText(d, port) {
  const b = d.battery;
  if (d.state === 'supplying') return `Sending ${watts(d.supplies_w)} to this Mac`;
  if (!b) return d.state === 'none' && !d.note ? 'Connected' : drawText(d, port);
  const rate = b.net_ma == null ? '' : `, ${b.net_ma >= 0 ? 'gaining' : 'losing'} about ${amps(b.net_ma)}`;
  switch (d.state) {
    case 'full': return 'Full';
    case 'charging': return `Charging${rate}`;
    case 'holding': return 'Holding level';
    default: return `Draining${rate}`;
  }
}

function detailText(d) {
  const parts = [];
  if (d.note) return d.note;
  if (d.link) parts.push(d.link === 'Thunderbolt' ? 'Thunderbolt link' : `${d.link} link`);
  const b = d.battery;
  if (b && b.negotiated_w != null) parts.push(`taking up to ${watts(b.negotiated_w)}`);
  else if (d.offered_w != null && d.state !== 'supplying') parts.push(`offered up to ${watts(d.offered_w)}`);
  if (b && b.weak) parts.push('says this port is too weak to charge it');
  if (b && b.net_ma == null && d.state !== 'full') parts.push('measuring the rate, two minutes');
  if (b && b.temp_c != null) parts.push(`battery ${Math.round(b.temp_c)} °C`);
  const text = parts.join(', ');
  return text ? text[0].toUpperCase() + text.slice(1) : '';
}

function deviceNode(d, mac, port) {
  const state = d.state === 'supplying' ? supplierState(mac) : d.state;
  const li = el('li', `device ${state}`);

  const wire = el('div', 'wire');
  const live = d.state === 'supplying' || (d.battery && d.state !== 'full');
  if (live) wire.classList.add('flow');
  if (d.state === 'supplying') wire.classList.add('inward');
  li.append(wire);

  const badge = el('div', 'badge');
  badge.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[d.kind] || ICONS.device}</svg>`;
  li.append(badge);

  const info = el('div', 'info');
  info.append(el('p', 'name', (d.guessed ? 'Probably ' : '') + (d.name || 'Unnamed device')));
  const status = el('p', 'status');
  if (d.battery) {
    const meter = el('span', 'meter');
    meter.setAttribute('role', 'img');
    meter.setAttribute('aria-label', `Battery ${d.battery.percent} percent`);
    const fill = el('span');
    fill.style.width = `${Math.max(3, Math.min(100, d.battery.percent))}%`;
    meter.append(fill);
    status.append(meter, document.createTextNode(`${d.battery.percent}%. `));
  }
  status.append(document.createTextNode(statusText(d, port)));
  info.append(status);
  const detail = detailText(d);
  if (detail) info.append(el('p', 'detail', detail));
  li.append(info);

  if (d.children && d.children.length) {
    const ul = el('ul', 'children');
    d.children.forEach((c) => ul.append(deviceNode(c, mac)));
    li.append(ul);
  }
  return li;
}

function portNode(p, mac, sameKindCount) {
  const li = el('li', 'port');
  const label = el('div', 'port-label');
  label.append(el('p', 'name', sameKindCount > 1 ? `${p.kind} ${p.number}` : p.kind));
  const sub = p.power_in
    ? `Taking ${watts(p.power_in.watts)}`
    : p.draw_w != null && p.offers_w != null ? `Giving ${watts(p.draw_w)} of ${watts(p.offers_w)}`
    : p.draw_w != null ? `Giving ${watts(p.draw_w)}`
    : p.offers_w != null ? `Gives up to ${watts(p.offers_w)}` : '';
  if (sub) label.append(el('p', 'sub', sub));
  label.insertAdjacentHTML('beforeend', SOCKETS[p.kind] || SOCKETS['USB-C']);
  li.append(label);

  const body = el('div', 'port-body');
  if (p.devices.length) {
    const ul = el('ul', 'tree');
    p.devices.forEach((d) => ul.append(deviceNode(d, mac, p)));
    body.append(ul);
  } else {
    body.append(el('p', 'port-empty', 'Nothing plugged in'));
  }
  li.append(body);
  return li;
}

function renderMac(machine) {
  document.getElementById('machine-name').textContent = machine.name || 'This Mac';
  document.getElementById('machine-model').textContent = machine.model || '';
  const box = document.getElementById('mac-battery');
  const b = machine.battery;
  box.hidden = !b;
  if (!b) return;
  box.className = `mac-battery ${b.state}`;
  document.getElementById('mac-fill').style.width = `${Math.max(4, b.percent)}%`;
  const w = watts(Math.abs(b.net_w));
  const line = {
    charging: `${b.percent}%, charging at ${w}`,
    full: `${b.percent}%, full`,
    holding: `${b.percent}%, holding level`,
    draining: `${b.percent}%, losing ${w} while plugged in`,
    on_battery: `${b.percent}%, on battery, using ${w}`,
  }[b.state];
  document.getElementById('mac-battery-line').textContent = line;
  const left = b.minutes_remaining;
  document.getElementById('mac-battery-sub').textContent = !left
    ? ''
    : b.state === 'charging' ? `About ${duration(left)} until full` : b.external ? '' : `About ${duration(left)} left`;
}

function render(snap) {
  renderMac(snap.machine);
  document.getElementById('sample-note').hidden = !snap.demo;
  const counts = {};
  snap.ports.forEach((p) => (counts[p.kind] = (counts[p.kind] || 0) + 1));
  const list = document.getElementById('ports');
  list.replaceChildren(...snap.ports.map((p) => portNode(p, snap.machine.battery, counts[p.kind])));
  const section = document.getElementById('unplaced-section');
  section.hidden = !snap.unplaced.length;
  document.getElementById('unplaced').replaceChildren(...snap.unplaced.map((d) => deviceNode(d, snap.machine.battery)));
}

async function read() {
  if (window.__TAURI__) return window.__TAURI__.core.invoke('snapshot');
  // Opened in a browser for a design check: show the bundled sample.
  const res = await fetch('sample.json');
  return res.json();
}

let lastGood = 0;
async function tick() {
  const error = document.getElementById('error');
  try {
    render(await read());
    lastGood = Date.now();
    error.hidden = true;
  } catch (e) {
    error.textContent = `Could not read the ports: ${e}. Trying again.`;
    error.hidden = false;
  }
}
setInterval(() => {
  if (!lastGood) return;
  const s = Math.round((Date.now() - lastGood) / 1000);
  document.getElementById('updated').textContent = s < 3 ? 'Updated just now.' : `Updated ${s} seconds ago.`;
}, 1000);
tick();
setInterval(tick, 4000);
