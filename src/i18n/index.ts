import { computed, inject, ref, watchEffect, type App, type InjectionKey } from 'vue';
import common from './common.txt?raw';
import outreach from './outreach.txt?raw';
import inquiry from './inquiry.txt?raw';
import jc from './jc.txt?raw';
import mailCleanup from './mail-cleanup.txt?raw';
import traditional from './traditional.json';

export const languages = [
  { id: 'zh-CN', label: '简体中文', dir: 'ltr' },
  { id: 'zh-TW', label: '繁體中文', dir: 'ltr' },
  { id: 'en', label: 'English（英语）', dir: 'ltr' },
  { id: 'pt', label: 'Português（葡萄牙语）', dir: 'ltr' },
  { id: 'es-ES', label: 'Español（欧洲西班牙语）', dir: 'ltr' },
  { id: 'es-419', label: 'Español latinoamericano（拉美西班牙语）', dir: 'ltr' },
  { id: 'ru', label: 'Русский（俄语）', dir: 'ltr' },
  { id: 'ur-PK', label: '\u2067اردو\u2069（巴基斯坦乌尔都语）', dir: 'rtl' },
  { id: 'kk-KZ', label: 'Қазақша（哈萨克语）', dir: 'ltr' },
  { id: 'ar-AE', label: '\u2067العربية\u2069（阿联酋阿拉伯语）', dir: 'rtl' },
] as const;
type Locale = typeof languages[number]['id'];
const defaultLocale = 'zh-CN' as const;
const key = 'chimon.desktop.ui-language';
const normalize = (value: string | null): Locale =>
  languages.find(language => language.id === value)?.id ?? defaultLocale;

// Column order: source | English | Portuguese | Spanish | Russian | Urdu | Kazakh | Arabic | Latin American override.
// Latin American Spanish uses common Spanish wording unless a regional override is supplied.
const dictionary = new Map<string, readonly string[]>();
for (const catalog of [common, outreach, inquiry, jc, mailCleanup]) {
  for (const line of catalog.trim().split(/\r?\n/)) {
    if (!line || line.startsWith('#')) continue;
    const [source, ...translations] = line.split('|').map(text=>text.replaceAll('↵','\n'));
    dictionary.set(source, translations);
  }
}
const column: Record<Exclude<Locale,'zh-CN'|'zh-TW'>, number> = {en:0,pt:1,'es-ES':2,ru:3,'ur-PK':4,'kk-KZ':5,'ar-AE':6,'es-419':7};
const zhTW:Record<string,string>=traditional;

// Chinese is also the default when this is used by a shared component outside the desktop.
function format(locale: Locale, source: string, params?: Record<string, unknown>) {
  const entry = dictionary.get(source);
  const translation = locale==='zh-TW' ? zhTW[source] ?? Array.from(source,ch=>zhTW[ch]??ch).join('') : locale !== defaultLocale && entry
    ? entry[column[locale]] || (locale === 'es-419' ? entry[column['es-ES']] : '') || entry[0]
    : source;
  return params
    ? (translation || source).replace(/\{([a-zA-Z][a-zA-Z0-9]*)\}/g, (match, name: string) =>
        Object.hasOwn(params, name) ? String(params[name]) : match)
    : translation || source;
}
function instance(initial: Locale) {
  const locale = ref<Locale>(initial);
  const current = computed(() => languages.find(language => language.id === locale.value)!);
  return { locale, current, t: (source: string, params?: Record<string, unknown>) => format(locale.value, source, params) };
}
const context: InjectionKey<ReturnType<typeof instance>> = Symbol('desktop-ui-locale');
const fallback = instance(defaultLocale);
export const useLocale = () => inject(context, fallback);

export function installDesktopLocale(app: App, detached: boolean) {
  let saved: string | null = null;
  try { saved = localStorage.getItem(key); } catch { /* use the default */ }
  const state = instance(normalize(saved));
  app.provide(context, state);
  watchEffect(() => {
    const { id, dir } = state.current.value;
    document.documentElement.lang = id;
    document.documentElement.dir = dir;
    document.title = state.t(detached ? '询盘便笺' : '开发信工作台') + ' · CHIMON';
    try { localStorage.setItem(key, id); } catch { /* session-only preference */ }
  });
  window.addEventListener('storage', event => {
    if (event.key === key) state.locale.value = normalize(event.newValue);
  });
}
