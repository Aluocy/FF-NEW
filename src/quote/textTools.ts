export function shortTitle(value: string) {
  const line = value.split(/\r?\n/).find(text => text.trim())?.trim() || '';
  const words = line.replace(/^(?:re|fw|fwd)\s*:\s*/i, '').split(/\s+/).slice(0, 5).join(' ');
  return [...words].slice(0, 32).join('');
}

const quantity = String.raw`(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?`;
const densityPattern = new RegExp(String.raw`(${quantity})\s*KGS?\b((?:(?!\bKGS?\b|\bCBM\b|[\r\n]).)*?)(${quantity})\s*CBM\b(?:\s*[(（]1\s*[:：]\s*\d+[)）])?`, 'gi');
export function withDensity(value: string) {
  return value.replace(densityPattern, (match, kg: string, _between: string, cbm: string) => {
    const volume = Number(cbm.replace(/,/g, ''));
    const ratio = Number(kg.replace(/,/g, '')) / volume;
    if (volume <= 0 || !Number.isFinite(ratio)) return match;
    return match.replace(/(?:\s*[(（]1\s*[:：]\s*\d+[)）])?$/, `(1:${Math.round(ratio)})`);
  });
}

export function cargoCompletion(line: string): string {
  if (/\/\/\s*\d[\d,.]*$/.test(line)) {
    const units = [...line.matchAll(/\/\/\s*[\d,.]+\s*(KGS?|PLTS?|PCS?|CTNS?|CBM)\b/gi)];
    const unit = units.at(-1)?.[1].toUpperCase();
    if (!unit) return 'KGS//';
    if (/^KGS?$/.test(unit)) return 'PLTS//';
    if (/^(?:PLTS?|PCS?|CTNS?)$/.test(unit)) return 'CBM';
  }
  if (/ -\s*[A-Z]{3}$/i.test(line)) return '//';
  if (/^[A-Za-z][A-Za-z .'-]*[A-Za-z]$/.test(line) && !line.includes(' - ')) return ' - ';
  return '';
}

export function askText(value: string, kind: 'businessAsk' | 'truckAsk') {
  if (kind === 'businessAsk') return value.replace(/^[^\n]*?\s+-\s+/, '');
  const weight = new RegExp(String.raw`${quantity}\s*KGS?\b`, 'i').exec(value);
  return weight ? value.slice(weight.index) : value;
}
