import { html, useState, useEffect } from '../../vendor/preact-htm.js';
import { useStore, update, exportData, importData, resetAll } from '../store.js';
import { t } from '../i18n.js';
import { Icon, Btn, Seg, Switch, Slider, confirmDialog, snack, openDialog } from '../ui.js';
import { availableVoices, speak } from '../voice.js';
import { go } from '../match.js';
import { TopBar } from './common.js';
import { OfflinePlayers } from './players.js';
import { app, desk, inApp, appVersion, onApp, byLauncher, findUpdate, startUpdate, saveFile, APK_URL, deskFile } from '../native.js';
import { deleteSamples } from '../cam/samples.js';

const HUES = [50, 25, 350, 320, 285, 250, 220, 180, 150, 95];

const Row = ({ icon, title, sub, children }) => html`<div class="setting">
  <${Icon} n=${icon} /><div class="grow"><div class="title-s">${title}</div>${sub && html`<div class="body-s muted">${sub}</div>`}</div>${children}
</div>`;

/** In the Android and desktop apps: look for a newer version, load it and install it. */
function UpdateCard() {
  if (byLauncher) return html`<div class="card primary row install-card">
    <${Icon} n="system_update" size=${32} />
    <div class="grow"><div class="title-m">${t('upd.title')}</div><div class="body-s">v${appVersion()} · ${t('upd.launcher')}</div></div>
  </div>`;
  const [s, set] = useState({ at: 'idle' });
  const check = async (quiet) => {
    set({ at: 'check' });
    try { const u = await findUpdate(); set(u ? { at: 'new', u } : { at: 'latest' }); } catch { set({ at: quiet ? 'idle' : 'offline' }); }
  };
  useEffect(() => { check(true); return onApp((e) => { if (e.type === 'update') set((x) => ({ ...x, at: e.state, pct: e.pct })); }); }, []);
  const busy = ['check', 'load', 'install', 'allow'].includes(s.at), again = s.u && ['new', 'fail', 'denied'].includes(s.at);
  const sub = s.at === 'new' ? t('upd.new', { v: s.u.version }) + (s.u.size ? ` (${(s.u.size / 1048576).toFixed(1)} MB)` : '') : s.at === 'load' ? t('upd.load', { p: s.pct || 0 }) : s.at === 'idle' ? 'v' + appVersion() : t('upd.' + (s.at === 'check' ? 'checking' : s.at === 'install' && desk ? 'installPc' : s.at));
  return html`<div class="card primary row install-card">
    <${Icon} n=${s.at === 'latest' ? 'check_circle' : 'system_update'} size=${32} />
    <div class="grow"><div class="title-m">${t('upd.title')}</div><div class="body-s" aria-live="polite">${sub}</div></div>
    <${Btn} kind="filled" icon=${again ? 'download' : 'refresh'} disabled=${busy} onClick=${() => { if (!again) return check(); set((x) => ({ ...x, at: 'load', pct: 0 })); startUpdate(s.u); }}>${t(again ? 'upd.get' : 'upd.check')}<//>
  </div>`;
}

export function Settings() {
  const st = useStore();
  const s = st.settings;
  const set = (k, v) => update((x) => { x.settings[k] = v; });
  const [voices, setVoices] = useState(availableVoices(s.lang));
  const [canInstall, setCanInstall] = useState(!!window.__installPrompt);
  useEffect(() => { const on = () => setCanInstall(!!window.__installPrompt); addEventListener('nd-installable', on); return () => removeEventListener('nd-installable', on); }, []);
  const standalone = matchMedia('(display-mode: standalone)').matches || navigator.standalone === true;
  const install = async () => {
    const p = window.__installPrompt;
    if (p) { p.prompt(); const r = await p.userChoice.catch(() => null); if (r?.outcome === 'accepted') snack(t('install.done')); window.__installPrompt = null; setCanInstall(false); return; }
    const ios = /iphone|ipad|ipod/i.test(navigator.userAgent);
    openDialog((close) => html`<div class="icon-head"><${Icon} n="install_mobile" size=${36} /></div>
      <div class="headline-s" style="text-align:center">${t('install.title')}</div>
      <div class="body-m">${t(ios ? 'install.ios' : 'install.other')}</div>
      <div class="actions"><${Btn} kind="filled" onClick=${() => close()}>${t('common.ok')}<//></div>`);
  };
  useEffect(() => onApp((e) => { if (e.type === 'voices') setVoices(availableVoices(s.lang)); if (e.type === 'saved') snack(t('upd.saved')); if (e.type === 'saveFail') snack(t('upd.saveFail')); }), [s.lang]);
  useEffect(() => { const id = setTimeout(() => setVoices(availableVoices(s.lang)), 400); return () => clearTimeout(id); }, [s.lang]);

  const doExport = () => {
    const name = `ninedarter-backup-${new Date().toISOString().slice(0, 10)}.json`;
    if (inApp) return saveFile(name, exportData());
    const blob = new Blob([exportData()], { type: 'application/json' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = name;
    a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  };
  const doImport = () => {
    const inp = document.createElement('input');
    inp.type = 'file'; inp.accept = 'application/json,.json';
    inp.onchange = async () => {
      try { importData(await inp.files[0].text()); snack(t('settings.imported')); } catch { snack(t('settings.importFail')); }
    };
    inp.click();
  };
  const doReset = async () => {
    if (await confirmDialog({ title: t('settings.resetQ'), text: t('settings.resetText'), ok: t('settings.reset'), cancel: t('common.cancel'), danger: true, icon: 'warning' })) { resetAll(); snack(t('settings.resetDone')); }
  };

  return html`<div class="screen-enter stack">
    <${TopBar} title=${t('nav.settings')} back=${false} />

    ${inApp ? html`<${UpdateCard} />` : html`<div class="card primary row install-card">
      <${Icon} n=${standalone ? 'check_circle' : 'install_mobile'} size=${32} />
      <div class="grow"><div class="title-m">${t(standalone ? 'install.installed' : 'install.title')}</div><div class="body-s">${t(standalone ? 'install.installedSub' : 'install.sub')}</div></div>
      ${!standalone && html`<${Btn} kind="filled" icon="download" onClick=${install}>${t('install.btn')}<//>`}
      ${!standalone && /android/i.test(navigator.userAgent) && html`<a class="btn tonal s" href=${APK_URL}><${Icon} n="android" />${t('upd.apk')}</a>`}
      ${!standalone && deskFile() && html`<a class="btn tonal s" href=${deskFile()}><${Icon} n="computer" />${t('upd.pc')}</a>`}
    </div>`}

    <div class="card stack">
      <div class="title-m">${t('settings.appearance')}</div>
      <${Seg} value=${s.theme} onChange=${(v) => set('theme', v)} options=${[{ value: 'system', label: t('settings.system'), icon: 'brightness_auto' }, { value: 'light', label: t('settings.light'), icon: 'light_mode' }, { value: 'dark', label: t('settings.dark'), icon: 'dark_mode' }]} />
      <div class="field"><span class="label-l">${t('settings.color')}</span>
        <div class="swatches">${HUES.map((h) => html`<button class=${'swatch' + (h === s.hue ? ' on' : '')} style=${`--sh:${h}`} onClick=${() => set('hue', h)} aria-label=${'hue ' + h}>${h === s.hue && html`<${Icon} n="check" />`}</button>`)}</div>
        <${Slider} min=${0} max=${359} value=${s.hue} label=${t('settings.color')} onInput=${(v) => set('hue', v)} />
      </div>
      <div class="field"><span class="label-l">${t('settings.uiScale')}</span><span class="body-s muted">${t('settings.uiScaleSub')}</span>
        <${Seg} value=${s.uiScale || 'medium'} onChange=${(v) => set('uiScale', v)} options=${['small', 'medium', 'large'].map((v) => ({ value: v, label: t('settings.scale.' + v), icon: v === 'small' ? 'text_decrease' : v === 'large' ? 'text_increase' : 'format_size' }))} /></div>
      <div class="field"><span class="label-l">${t('settings.language')}</span>
        <${Seg} value=${s.lang} onChange=${(v) => set('lang', v)} options=${[{ value: 'tr', label: 'Türkçe' }, { value: 'en', label: 'English' }]} /></div>
    </div>

    <div class="title-m section-title" style="margin:8px 4px 0">${t('settings.game')}</div>
    <div class="list">
      <${Row} icon="record_voice_over" title=${t('settings.caller')} sub=${t('settings.callerSub')}><${Switch} checked=${s.caller} onChange=${(v) => { set('caller', v); if (v) setTimeout(() => speak(s.lang === 'tr' ? 'Yüz seksen!' : 'One hundred and eighty!'), 50); }} label=${t('settings.caller')} /><//>
      ${s.caller && voices.length > 1 && html`<div class="setting"><${Icon} n="graphic_eq" /><select class="textfield grow" style="height:44px" value=${s.callerVoice} onChange=${(e) => set('callerVoice', e.target.value)}>
        <option value="">${t('settings.defaultVoice')}</option>${voices.map((v) => html`<option value=${v.name}>${v.name}</option>`)}</select></div>`}
      <${Row} icon="vibration" title=${t('settings.vibrate')}><${Switch} checked=${s.vibrate} onChange=${(v) => set('vibrate', v)} label=${t('settings.vibrate')} /><//>
      <${Row} icon="lightbulb" title=${t('settings.hints')} sub=${t('settings.hintsSub')}><${Switch} checked=${s.hints} onChange=${(v) => set('hints', v)} label=${t('settings.hints')} /><//>
      <${Row} icon="ads_click" title=${t('settings.askDoubles')} sub=${t('settings.askDoublesSub')}><${Switch} checked=${s.askDoubles} onChange=${(v) => set('askDoubles', v)} label=${t('settings.askDoubles')} /><//>
      <div class="setting" style="flex-wrap:wrap"><${Icon} n="dialpad" /><div class="grow title-s">${t('settings.input')}</div>
        <${Seg} size="s" value=${s.inputMode} onChange=${(v) => set('inputMode', v)} options=${[{ value: 'keypad', label: t('settings.keypad') }, { value: 'darts', label: t('settings.perDart') }, { value: 'keyboard', label: t('settings.keyboard') }]} /></div>
      <div class="setting" style="flex-wrap:wrap"><${Icon} n="speed" /><div class="grow title-s">${t('settings.botSpeed')}</div>
        <${Seg} size="s" value=${s.botSpeed} onChange=${(v) => set('botSpeed', v)} options=${[{ value: 1600, label: t('settings.slow') }, { value: 900, label: t('settings.normal') }, { value: 300, label: t('settings.fast') }]} /></div>
    </div>

    <div class="title-m section-title" style="margin:8px 4px 0">${t('cam.title')}</div>
    <div class="list">
      <${Row} icon="phonelink" title=${t('link.useThis')} sub=${t('link.useThisSub')}><${Btn} kind="filled" size="xs" onClick=${() => go('#/camera')}>${t('link.open')}<//><//>
      <${Row} icon="school" title=${t('train.title')} sub=${t('train.sub')}><${Btn} kind="filled" size="xs" onClick=${() => go('#/train')}>${t('link.open')}<//><//>
      <${Row} icon="model_training" title=${t('cam.learned')} sub=${t('cam.learnedSub', { n: (s.camLearn3 || []).length })}><${Btn} kind="tonal" size="xs" disabled=${!(s.camLearn3 || []).length} onClick=${() => { set('camLearn3', []); snack(t('cam.learnReset')); }}>${t('settings.reset')}<//><//>
      ${st.account && html`<${Row} icon="delete" title=${t('cam.delete')} sub=${t('cam.deleteSub')}><${Btn} kind="tonal" size="xs" onClick=${async () => { if (!(await confirmDialog({ title: t('cam.deleteQ'), text: t('cam.deleteSub'), ok: t('common.delete'), cancel: t('common.cancel'), danger: true, icon: 'delete' }))) return; try { await deleteSamples(); snack(t('cam.deleted')); } catch { snack(t('cam.deleteFail')); } }}>${t('common.delete')}<//><//>`}
    </div>

    <div class="title-m section-title" style="margin:8px 4px 0">${t('settings.offlinePlayers')}</div>
    <div class="body-s muted" style="margin:-4px 4px 0">${t('settings.offlinePlayersSub')}</div>
    <${OfflinePlayers} />

    <div class="title-m section-title" style="margin:8px 4px 0">${t('settings.data')}</div>
    <div class="list">
      <${Row} icon="download" title=${t('settings.export')} sub=${t('settings.exportSub')}><${Btn} kind="tonal" size="s" onClick=${doExport}>${t('settings.exportBtn')}<//><//>
      <${Row} icon="upload" title=${t('settings.import')}><${Btn} kind="tonal" size="s" onClick=${doImport}>${t('settings.importBtn')}<//><//>
      <${Row} icon="delete_forever" title=${t('settings.reset')} sub=${t('settings.resetSub')}><${Btn} kind="danger" size="s" onClick=${doReset}>${t('settings.reset')}<//><//>
    </div>

    <div class="card stack s" style="align-items:center;text-align:center;margin-top:8px">
      <span class="brand-word">nine<b>darter</b></span>
      <span class="body-m muted">v0.24.5 · ${t('settings.about')}</span>
      <span class="by-renstek">by <img class="rs-mark" src="icons/renstek-mark.svg" alt="" width="20" height="20" /><b>renstek</b></span>
      <div class="row wrap" style="justify-content:center;gap:6px">
        <a class="btn tonal s" href="https://instagram.com/renstekk" target="_blank" rel="noopener"><${Icon} n="photo_camera" />@renstekk</a>
        <a class="btn tonal s" href="mailto:info@renstek.com"><${Icon} n="mail" />info@renstek.com</a>
        <a class="btn text s" href="https://github.com/tunagirit/ninedarter" id="gh-link" target="_blank" rel="noopener"><${Icon} n="code" />GitHub</a>
      </div>
      <span class="body-s muted">${t('settings.contact')}</span>
    </div>
  </div>`;
}
