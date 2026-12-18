// Megnix AI Universal Browser Bridge (Edge, Chrome, Brave, Opera, Vivaldi, Arc)
const api = globalThis.browser || globalThis.chrome;
const BRIDGE_URL = 'http://127.0.0.1:47321';
let polling = false;

async function getActiveTab() {
  const tabs = await api.tabs.query({ active: true, currentWindow: true });
  if (tabs && tabs.length > 0) return tabs[0];
  const anyTabs = await api.tabs.query({ active: true });
  if (anyTabs && anyTabs.length > 0) return anyTabs[0];
  throw new Error('No active browser tab found.');
}

async function runInActiveTab(cmd, selector, value, params) {
  const tab = await getActiveTab();
  if (!tab.id || /^((chrome|edge|brave|opera|vivaldi|about):)/i.test(tab.url || '')) {
    throw new Error(`Cannot script internal browser page (${tab.url || 'unknown'}). Switch to a regular http/https tab.`);
  }
  await api.scripting.executeScript({
    target: { tabId: tab.id },
    files: ['content.js'],
  });
  const response = await api.tabs.sendMessage(tab.id, {
    type: 'megnix_browser_cmd',
    cmd,
    selector,
    value,
    params,
  });
  if (response && response.error) {
    throw new Error(response.error);
  }
  return response;
}

async function handleCommand({ cmd, selector, value, params }) {
  const p = params || {};

  if (cmd === 'list_tabs') {
    const tabs = await api.tabs.query({});
    const summary = tabs.map(t => ({
      id: t.id,
      active: Boolean(t.active),
      title: t.title || '',
      url: t.url || '',
    }));
    return {
      tabs: summary,
      message: summary.map(t => `[${t.id}]${t.active ? ' *' : ''} ${t.title} — ${t.url}`).join('\n'),
    };
  }

  if (cmd === 'switch_tab') {
    const rawId = Number(selector || value || p.tab_id || p.id);
    if (Number.isFinite(rawId) && rawId > 0) {
      const tab = await api.tabs.update(rawId, { active: true });
      if (tab.windowId) await api.windows.update(tab.windowId, { focused: true });
      return { tabId: tab.id, title: tab.title, url: tab.url, message: `Switched to tab: ${tab.title}` };
    }
    const needle = String(value || selector || p.query || '').toLowerCase();
    const tabs = await api.tabs.query({});
    const match = tabs.find(t =>
      (t.title || '').toLowerCase().includes(needle) || (t.url || '').toLowerCase().includes(needle)
    );
    if (!match) throw new Error(`No tab matching '${needle}'.`);
    await api.tabs.update(match.id, { active: true });
    if (match.windowId) await api.windows.update(match.windowId, { focused: true });
    return { tabId: match.id, title: match.title, url: match.url, message: `Switched to tab: ${match.title}` };
  }

  if (cmd === 'new_tab') {
    const url = value || p.url || 'about:blank';
    const tab = await api.tabs.create({ url, active: true });
    return { tabId: tab.id, url, message: `Opened new tab: ${url}` };
  }

  if (cmd === 'close_tab') {
    const rawId = Number(selector || value || p.tab_id || p.id);
    const tabId = Number.isFinite(rawId) && rawId > 0 ? rawId : (await getActiveTab()).id;
    await api.tabs.remove(tabId);
    return { closedTabId: tabId, message: `Closed tab ${tabId}` };
  }

  if (cmd === 'navigate') {
    const tab = await getActiveTab();
    const url = value || p.url;
    await api.tabs.update(tab.id, { url });
    return { tabId: tab.id, url, message: `Navigated to ${url}` };
  }

  if (cmd === 'back') {
    const tab = await getActiveTab();
    await api.tabs.goBack(tab.id);
    return { message: 'Navigated back.' };
  }

  if (cmd === 'forward') {
    const tab = await getActiveTab();
    await api.tabs.goForward(tab.id);
    return { message: 'Navigated forward.' };
  }

  if (cmd === 'reload') {
    const tab = await getActiveTab();
    await api.tabs.reload(tab.id);
    return { message: 'Reloaded active tab.' };
  }

  if (cmd === 'screenshot') {
    const tab = await getActiveTab();
    const dataUrl = await api.tabs.captureVisibleTab(tab.windowId, { format: 'png' });
    return { dataUrl, title: tab.title || '', url: tab.url || '' };
  }

  // Page DOM commands run via content.js inside the active tab
  return await runInActiveTab(cmd, selector, value, p);
}

async function postResult(body) {
  try {
    await fetch(`${BRIDGE_URL}/result`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    });
  } catch (_) {}
}

async function pollLoop() {
  if (polling) return;
  polling = true;
  try {
    while (true) {
      try {
        const res = await fetch(`${BRIDGE_URL}/poll`, { cache: 'no-store' });
        if (res.status === 200) {
          const command = await res.json();
          try {
            const data = await handleCommand(command);
            await postResult({ id: command.id, ok: true, data });
          } catch (err) {
            await postResult({ id: command.id, ok: false, error: String(err?.message || err) });
          }
          continue;
        }
        if (res.status === 204) {
          continue;
        }
      } catch (_) {
        // Megnix desktop app not running yet; retry shortly
      }
      await new Promise(r => setTimeout(r, 1500));
    }
  } finally {
    polling = false;
  }
}

api.alarms.create('megnix-bridge-keepalive', { periodInMinutes: 0.5 });
api.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === 'megnix-bridge-keepalive') pollLoop();
});
api.runtime.onStartup.addListener(pollLoop);
api.runtime.onInstalled.addListener(pollLoop);
pollLoop();
