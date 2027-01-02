'use strict';
const byId = id => document.getElementById(id);
const themeButtons = document.querySelectorAll('button[data-theme]');
const system = matchMedia('(prefers-color-scheme: dark)');
let theme = 'system';
try { theme = localStorage.getItem('theme') || theme; } catch {}
function paint() {
  document.documentElement.dataset.theme = theme === 'system' ? (system.matches ? 'dark' : 'light') : theme;
  themeButtons.forEach(b => b.setAttribute('aria-pressed', b.dataset.theme === theme));
}
themeButtons.forEach(b => b.onclick = () => {
  theme = b.dataset.theme;
  paint();
  try { localStorage.setItem('theme', theme); } catch {}
});
system.addEventListener('change', paint);
paint();

function message(text, error = false) {
  byId('message').textContent = text;
  byId('message').classList.toggle('error', error);
}
async function request(path, body, key, method) {
  const headers = {'X-CSRF-Token': document.body.dataset.csrf};
  if (key) headers['Idempotency-Key'] = key;
  if (!method) method = body === undefined ? 'GET' : 'POST';
  const response = await fetch('/ui/' + path, {method, headers, body});
  if (response.status === 401 && path !== 'login') location.reload();
  const data = await response.json();
  if (!response.ok) throw new Error(data.message);
  return data;
}
const login = byId('login');
if (login) {
  login.onsubmit = async event => {
    event.preventDefault();
    const button = login.querySelector('button');
    button.disabled = true;
    button.textContent = 'Signing in…';
    try {
      await request('login', byId('password').value);
      location.reload();
    } catch (e) {
      message(e.message, true);
      button.disabled = false;
      button.textContent = 'Sign in';
    }
  };
} else {
  start();
}

function start() {
  const form = byId('print'), file = byId('file'), queue = byId('queue'), preset = byId('preset');
  const copies = byId('copies'), send = byId('send'), drop = byId('drop'), jobs = byId('jobs');
  const demo = document.body.dataset.demo === 'true';
  const emptyHint = byId('hint').textContent;
  let printers = [], limit = +file.dataset.limit * 1048576, key, sending = false, timer, loading = false;
  let detected, inspection = Promise.resolve();
  const selected = () => printers.find(p => p.id === queue.value);
  const ready = () => selected()?.availability === 'accepting';
  function controls() {
    byId('minus').disabled = sending || +copies.value <= 1;
    byId('plus').disabled = sending || +copies.value >= +copies.max;
    send.disabled = sending || loading || !ready() || !detected || !preset.value || !file.files.length || !copies.validity.valid;
    file.disabled = sending;
    queue.disabled = sending || !printers.length;
    preset.disabled = sending || !selected();
    copies.disabled = sending;
    byId('refresh').disabled = sending || loading;
    send.querySelector('span').textContent = sending ? 'Uploading & submitting…' : 'Print document';
  }
  byId('plus').onclick = () => { copies.stepUp(); controls(); };
  byId('minus').onclick = () => { copies.stepDown(); controls(); };
  copies.oninput = controls;
  byId('logout').onclick = async () => {
    try { await request('logout', ''); location.reload(); }
    catch (e) { message(e.message, true); }
  };
  function copy(text, btn) {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.style.cssText = 'position:fixed;opacity:0';
    document.body.append(ta);
    ta.select();
    document.execCommand('copy');
    ta.remove();
    btn.textContent = 'Copied';
    setTimeout(() => btn.textContent = 'Copy', 2000);
  }
  const tokenBox = byId('token-box');
  let fullToken = '', tokenRevealed = false;
  function maskToken(t) { return t.length > 6 ? t.slice(0, 3) + '\u2009' + '*'.repeat(8) + '\u2009' + t.slice(-3) : t; }
  function renderToken() {
    byId('token-value').textContent = fullToken ? (tokenRevealed ? fullToken : maskToken(fullToken)) : 'Loading…';
    const icon = byId('reveal-token').querySelector('use');
    icon.setAttribute('href', tokenRevealed ? '#eye-off' : '#eye');
    byId('reveal-token').setAttribute('aria-label', tokenRevealed ? 'Hide token' : 'Show token');
  }
  byId('show-token').onclick = async () => {
    if (!tokenBox.hidden) { tokenBox.hidden = true; return; }
    tokenBox.hidden = false;
    try {
      const data = await request('token');
      fullToken = data.token;
      tokenRevealed = false;
      renderToken();
    } catch (e) { fullToken = ''; byId('token-value').textContent = 'Unable to load token.'; }
  };
  byId('reveal-token').onclick = () => {
    if (!fullToken) return;
    tokenRevealed = !tokenRevealed;
    renderToken();
  };
  byId('copy-token').onclick = () => {
    if (!fullToken) return;
    copy(fullToken, byId('copy-token'));
  };
  byId('copy-setup').onclick = () => {
    copy(byId('setup-cmd').textContent, byId('copy-setup'));
  };
  byId('rotate-token').onclick = async () => {
    if (!confirm('All connected agents will stop working until you give them the new token. This can\'t be undone. Continue?')) return;
    try {
      const data = await request('token/rotate', '');
      fullToken = data.token;
      tokenRevealed = false;
      renderToken();
      message(data.message);
    } catch (e) { message(e.message, true); }
  };
  function destination(keep) {
    const p = selected(), previous = preset.value;
    const options = (p?.presets || []).filter(s => !detected || !detected.paper || s.paper === detected.paper);
    preset.replaceChildren(...options.map(s => new Option(
      options.length > 1 ? s.paper + ' · ' + s.id : s.paper, s.id)));
    if (detected && detected.paper && options.length !== 1) {
      preset.prepend(new Option(options.length ? 'Select preset' : 'No match', ''));
      preset.value = '';
    }
    if (keep && options.some(s => s.id === previous)) preset.value = previous;
    if (detected && detected.paper && p && !options.length) {
      const other = printers.find(q => q.presets.some(s => s.paper === detected.paper));
      message('This PDF needs ' + detected.paper + '. Choose ' + (other?.name || 'a compatible printer') + '.', true);
    }
    const state = byId('availability');
    state.textContent = ready() ? (demo ? 'Simulated' : 'Accepting jobs') : p?.availability === 'stopped' ? 'Stopped' : 'Unknown';
    state.classList.toggle('error', !ready());
    controls();
  }
  queue.onchange = () => { if (detected) message(''); destination(false); };
  preset.onchange = controls;
  function choose() {
    detected = null;
    const f = file.files[0];
    message('');
    if (f && (f.type !== 'application/pdf' || f.size > limit || !f.size)) {
      message('Choose a non-empty PDF within the upload limit.', true);
      file.value = '';
    }
    const current = file.files[0];
    // getRandomValues is also available on private HTTP origins.
    key = current ? Array.from(crypto.getRandomValues(new Uint8Array(16)),
      byte => byte.toString(16).padStart(2, '0')).join('') : null;
    byId('filename').textContent = current ? current.name : 'Drop your PDF here';
    byId('hint').textContent = current ? 'PDF · ' + Math.ceil(current.size / 1024) + ' KB' : emptyHint;
    drop.querySelector('.browse').textContent = current ? 'Change PDF' : 'Choose PDF';
    destination(true);
    if (!current) return;
    const selection = key;
    byId('hint').textContent = 'Checking page sizes…';
    // Serialize quick replacements so the previous upload releases its permit.
    inspection = inspection.then(async () => {
      if (selection !== key) return;
      try {
        const info = await request('inspect', current);
        if (selection !== key) return;
        detected = info;
        byId('hint').textContent = info.pages + (info.pages === 1 ? ' page' : ' pages') + (info.paper ? ' · ' + info.paper : '');
        destination(false);
      } catch (e) {
        if (selection !== key) return;
        byId('hint').textContent = 'PDF check failed';
        message(e.message + ' Select the PDF again to retry.', true);
      }
    });
  }
  file.onchange = choose;
  drop.ondragover = e => { e.preventDefault(); drop.classList.add('over'); };
  drop.ondragleave = () => drop.classList.remove('over');
  drop.ondrop = e => {
    e.preventDefault();
    drop.classList.remove('over');
    if (sending) return;
    if (e.dataTransfer.files.length !== 1) return message('Drop one PDF at a time.', true);
    file.files = e.dataTransfer.files;
    choose();
  };
  function element(tag, text, cls = '') {
    const el = document.createElement(tag);
    el.className = cls;
    el.textContent = text;
    return el;
  }
  function display(list) {
    jobs.replaceChildren();
    if (!list.length) {
      jobs.innerHTML = '<div class="empty"><svg><use href="#paper"/></svg><strong>No jobs yet</strong><span>Your recent print jobs will appear here.</span></div>';
    }
    for (const j of list) {
      const row = element('div', '', 'job');
      const p = printers.find(p => p.id === j.queue);
      const paper = p?.presets.find(s => s.id === j.preset)?.paper || j.preset;
      const name = element('div', '');
      name.append(element('strong', (p?.name || j.queue) + (j.job_number ? ' · #' + j.job_number : ' · Unconfirmed')));
      const time = new Date(j.created * 1000).toLocaleString(undefined, {month:'short',day:'numeric',hour:'2-digit',minute:'2-digit'});
      name.append(element('small', paper + ' · ' + j.pages + (j.pages === 1 ? ' page' : ' pages') + ' · ' + j.copies + (j.copies === 1 ? ' copy' : ' copies') + ' · ' + time));
      const style = ['unknown','aborted','canceled','stopped'].includes(j.status) ? 'error' : j.status === 'completed' ? '' : 'pending';
      row.append(name, element('span', j.status, 'status ' + style));
      jobs.append(row);
    }
  }
  async function refresh(all = true) {
    clearTimeout(timer);
    if (loading || sending) return;
    loading = true;
    controls();
    try {
      if (all) {
        const data = await request('printers');
        limit = data.max_mib * 1048576;
        printers = data.printers;
        const previous = queue.value;
        queue.replaceChildren(...printers.map(p => new Option(p.name, p.id)));
        queue.value = printers.find(p => p.id === previous)?.id || printers.find(p => p.availability === 'accepting')?.id || printers[0].id;
        destination(true);
      }
      const {jobs:list} = await request('jobs');
      display(list);
      if (!document.hidden) {
        timer = setTimeout(() => refresh(false), 1000);
      }
    } catch (e) {
      if (all) { printers = []; destination(false); }
      jobs.textContent = 'Unable to load jobs. Use Refresh to try again.';
      if (!printers.length) queue.replaceChildren(new Option('Printers unavailable'));
      message(e.message, true);
    } finally { loading = false; controls(); }
  }
  byId('refresh').onclick = () => refresh();
  byId('clear-jobs').onclick = async () => {
    try {
      await request('jobs', undefined, undefined, 'DELETE');
      display([]);
    } catch (e) { message(e.message, true); }
  };
  document.onvisibilitychange = () => {
    clearTimeout(timer);
    if (!document.hidden && !sending) refresh();
  };
  form.onsubmit = async e => {
    e.preventDefault();
    if (send.disabled) return;
    const body = new FormData(form);
    sending = true;
    controls();
    clearTimeout(timer);
    message('Checking PDF and submitting to ' + selected().name + '…');
    try {
      const job = await request('jobs', body, key);
      file.value = '';
      copies.value = '1';
      choose();
      message((demo ? 'Simulator' : 'Printer') + ' accepted job #' + job.job_number + '.');
    } catch (e) {
      message(e instanceof TypeError || e instanceof SyntaxError ? 'Response lost. Check jobs before printing again.' : e.message, true);
    } finally {
      sending = false;
      controls();
      await refresh(false);
    }
  };
  refresh();
}
