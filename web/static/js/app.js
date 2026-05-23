(function () {
  // Theme Toggle
  const toggle = document.querySelector('[data-theme-toggle]');
  const html = document.documentElement;
  let theme = matchMedia('(prefers-color-scheme:dark)').matches ? 'dark' : 'light';
  html.setAttribute('data-theme', theme);
  toggle?.addEventListener('click', () => {
    theme = theme === 'dark' ? 'light' : 'dark';
    html.setAttribute('data-theme', theme);
  });

  // Tab switcher
  const tabs = document.querySelectorAll('.tab');
  let activeTab = 'removed';
  tabs.forEach(t => t.addEventListener('click', () => {
    tabs.forEach(x => x.classList.remove('active'));
    t.classList.add('active');
    activeTab = t.dataset.tab;
    renderDeltaTable(lastDelta);
  }));

  // Trend chart
  const ctx = document.getElementById('trendChart').getContext('2d');
  const trendData = { labels: [], datasets: [{ label: 'Sichtbarkeit %', data: [], borderColor: '#4f98a3', backgroundColor: 'rgba(79,152,163,.15)', tension: .4, fill: true, pointRadius: 3 }] };
  const chart = new Chart(ctx, { type: 'line', data: trendData, options: { responsive: true, animation: false, scales: { y: { min: 0, max: 110, grid: { color: 'rgba(255,255,255,.05)' }, ticks: { color: '#797876' } }, x: { grid: { display: false }, ticks: { color: '#797876', maxRotation: 0 } } }, plugins: { legend: { display: false } } } });

  // WebSocket
  const wsStatus = document.getElementById('wsStatus');
  function connectWS() {
    try {
      const ws = new WebSocket(`ws://${location.host}/ws`);
      ws.onopen  = () => { wsStatus.textContent = '⬤ live'; wsStatus.classList.add('connected'); };
      ws.onclose = () => { wsStatus.textContent = '⬤ offline'; wsStatus.classList.remove('connected'); setTimeout(connectWS, 5000); };
      ws.onmessage = (e) => { const d = JSON.parse(e.data); if (d.type === 'delta') applyDelta(d); };
    } catch {}
  }
  connectWS();

  // API: Baselines laden
  const sel = document.getElementById('baselineSelect');
  async function loadBaselines() {
    try {
      const r = await fetch('/api/baselines');
      const d = await r.json();
      d.baselines?.forEach(b => {
        const o = document.createElement('option');
        o.value = b.id; o.textContent = `#${b.id} – ${b.label}`;
        sel.appendChild(o);
      });
    } catch {}
  }
  loadBaselines();

  // Refresh Button
  let lastDelta = null;
  document.getElementById('refreshBtn').addEventListener('click', async () => {
    const id = sel.value;
    if (!id) return;
    try {
      const r = await fetch(`/api/delta/${id}`);
      lastDelta = await r.json();
      applyDelta(lastDelta);
    } catch (e) { console.error(e); }
  });

  function applyDelta(d) {
    if (!d) return;
    const s = d.stats;
    document.getElementById('kpiTotal').textContent     = s.total_current ?? '–';
    document.getElementById('kpiAdded').textContent     = '+' + (s.added_count ?? 0);
    document.getElementById('kpiRemoved').textContent   = '-' + (s.removed_count ?? 0);
    document.getElementById('kpiVisibility').textContent = (s.visibility_pct ?? 0).toFixed(1) + '%';
    document.getElementById('visibilityFill').style.width = Math.min(s.visibility_pct ?? 0, 100) + '%';
    document.getElementById('lastUpdated').textContent  = 'Stand: ' + new Date(d.snapshot_time).toLocaleTimeString('de-DE');

    // Trend-Chart updaten
    const now = new Date().toLocaleTimeString('de-DE', {hour:'2-digit',minute:'2-digit'});
    trendData.labels.push(now);
    trendData.datasets[0].data.push(s.visibility_pct ?? 0);
    if (trendData.labels.length > 24) { trendData.labels.shift(); trendData.datasets[0].data.shift(); }
    chart.update();

    renderDeltaTable(d);
  }

  function renderDeltaTable(d) {
    const tbody = document.getElementById('deltaBody');
    if (!d) return;
    const rows = d[activeTab] ?? [];
    if (rows.length === 0) {
      tbody.innerHTML = `<tr class="empty-row"><td colspan="5">Keine ${activeTab === 'added' ? 'neuen' : activeTab === 'removed' ? 'verschwundenen' : 'geänderten'} Präfixe</td></tr>`;
      return;
    }
    tbody.innerHTML = rows.slice(0, 200).map(p => `
      <tr>
        <td class="mono">${p.prefix}</td>
        <td class="mono">AS${p.origin_as}</td>
        <td>${p.country ?? '–'}</td>
        <td><span class="badge badge-${(p.rpki_status || 'unknown').toLowerCase()}">${p.rpki_status ?? '?'}</span></td>
        <td class="mono">${p.observed ? new Date(p.observed).toLocaleString('de-DE') : '–'}</td>
      </tr>`).join('');
  }
})();
