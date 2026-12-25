// 画面の部品を文字列で組み立てる（DOM に触らないので node --test で確かめられる）。
// ファイルから読んだ値（名前・パスなど）は必ず esc() を通す。画面の文字は i18n.js の t() で引く。
import { t } from './i18n.js';

export const esc = (s) =>
  String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

export const LEVEL = {
  personal: { key: 'lvPersonal', cls: 'lv-personal' },
  hidden: { key: 'lvHidden', cls: 'lv-hidden' },
  info: { key: 'lvInfo', cls: 'lv-info' },
};

const ICON = {
  check: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/></svg>',
  warn: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3l10 18H2z" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/><path d="M12 10v5M12 18v.5" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/></svg>',
  error: '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2"/><path d="M9 9l6 6M15 9l-6 6" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/></svg>',
  file: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 3h8l4 4v14H6z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/><path d="M14 3v4h4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/></svg>',
};
export const icon = (name) => ICON[name] ?? '';

/** 見つかった項目のうち、最初からチェックを入れておくもの */
export function defaultSelection(report) {
  return new Set((report.findings ?? []).filter((f) => f.removable && f.defaultOn).map((f) => f.id));
}

export function summary(report) {
  if (report.error) return { cls: 'st-error', icon: 'error', text: t('stError') };
  const n = report.findings.length;
  if (n === 0) return { cls: 'st-ok', icon: 'check', text: t('stOk') };
  return { cls: 'st-warn', icon: 'warn', text: t('stWarn', { n }) };
}

function findingRow(f, i, selected) {
  const lv = LEVEL[f.level] ?? LEVEL.info;
  const items = f.items?.length
    ? `<ul class="items">${f.items.map((x) => `<li>${esc(x)}</li>`).join('')}${f.more ? `<li class="more">${t('more', { n: f.more })}</li>` : ''}</ul>`
    : '';
  const action = f.removable
    ? `<label class="pick"><input type="checkbox" data-finding="${esc(f.id)}" ${selected.has(f.id) ? 'checked' : ''}><span>${t('removeFromCopy')}</span></label>`
    : f.howTo
      ? `<p class="howto"><strong>${t('howTo')}</strong>${esc(f.howTo)}</p>`
      : '';
  return `<li class="finding">
    <div class="f-head"><span class="lv ${lv.cls}">${t(lv.key)}</span><h4>${esc(f.title)}</h4></div>
    <p class="detail">${esc(f.detail)}</p>
    ${items}
    ${action}
  </li>`;
}

export function card(report, idx, state = {}) {
  const st = summary(report);
  const selected = state.selected ?? defaultSelection(report);
  const removable = (report.findings ?? []).filter((f) => f.removable);
  const kind = report.kindLabel ? `<span class="kind">${esc(report.kindLabel)}</span>` : '';
  let body = '';
  if (report.error) {
    body = `<p class="error-msg">${esc(report.error)}</p>`;
  } else if (report.findings.length) {
    body = `<ul class="findings">${report.findings.map((f, i) => findingRow(f, i, selected)).join('')}</ul>`;
  }
  let foot = '';
  if (state.result) {
    const left = (state.result.after?.findings ?? []).filter((f) => !f.removable);
    foot = `<div class="done">
      <p>${icon('check')}<span>${t('done', { name: `<strong>${esc(baseName(state.result.output))}</strong>` })}</span></p>
      <div class="row"><button class="btn" data-open="${idx}">${t('openFolder')}</button></div>
      ${left.length ? `<p class="left">${t('left', { titles: left.map((f) => esc(f.title)).join(t('listSep')) })}</p>` : ''}
    </div>`;
  } else if (state.error) {
    foot = `<p class="error-msg">${esc(state.error)}</p>`;
  }
  const btn = removable.length
    ? `<div class="actions"><button class="btn primary" data-clean="${idx}" ${selected.size && !state.busy ? '' : 'disabled'}>${state.busy ? t('making') : t('makeCopy')}</button></div>`
    : '';
  return `<article class="card" data-card="${idx}">
    <header>
      <span class="ficon">${icon('file')}</span>
      <div class="names"><h3 title="${esc(report.path)}">${esc(report.fileName || report.path)}</h3>${kind}</div>
      <span class="status ${st.cls}">${icon(st.icon)}${st.text}</span>
      <button class="x" data-remove="${idx}" aria-label="${t('removeFromList')}" title="${t('removeFromList')}">×</button>
    </header>
    ${body}
    ${state.result ? '' : btn}
    ${foot}
  </article>`;
}

export function baseName(p) {
  return String(p ?? '').split(/[\\/]/).pop();
}
