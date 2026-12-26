import { defaultStyles, type Section } from './model';

export const typographyKey = 'desktop-typography';
export const fonts = [
  { name: 'Segoe UI / 微软雅黑', value: defaultStyles.font },
  { name: '微软雅黑', value: '"Microsoft YaHei", sans-serif' },
  { name: '宋体', value: 'SimSun, "Microsoft YaHei", serif' },
  { name: 'Arial / 微软雅黑', value: "Arial, 'Microsoft YaHei', sans-serif" },
  { name: 'Calibri', value: 'Calibri, "Microsoft YaHei", sans-serif' },
  { name: 'Times New Roman', value: '"Times New Roman", SimSun, serif' },
  { name: 'Consolas / 微软雅黑', value: "Consolas, 'Microsoft YaHei', monospace" },
] as const;
export const treatments = [['regular', '常规'], ['bold', '粗体'], ['italic', '斜体'], ['boldItalic', '粗斜体']] as const;
export type Treatment = typeof treatments[number][0];
export type Face = { font: string; size: number; treatment: Treatment; spacing: number };
export type Typography = { display: Face; input: Face };
export type TypographyMap = Partial<Record<Section, Typography>>;

function object(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' && !Array.isArray(value) ? value as Record<string, unknown> : {};
}
function face(value: unknown, initial?: Face): Face {
  const v = object(value);
  return {
    font: fonts.find(option => option.value === v.font)?.value ?? initial?.font ?? defaultStyles.font,
    size: typeof v.size === 'number' && Number.isInteger(v.size) && v.size >= 11 && v.size <= 28 ? v.size : initial?.size ?? defaultStyles.size,
    treatment: treatments.find(([kind]) => kind === v.treatment)?.[0] ?? initial?.treatment ?? 'regular',
    spacing: typeof v.spacing === 'number' && [1.4, 1.7, 2].includes(v.spacing) ? v.spacing : initial?.spacing ?? defaultStyles.spacing,
  };
}
export function typography(value: unknown, legacy?: unknown): Typography {
  const v = object(value), previous = face(legacy);
  return { display: face(v.display, previous), input: face(v.input, previous) };
}
export const treatmentWeight = (t: Treatment) => t === 'bold' || t === 'boldItalic' ? 700 : 400;
export const treatmentStyle = (t: Treatment): 'normal' | 'italic' => t === 'italic' || t === 'boldItalic' ? 'italic' : 'normal';
export const faceCss = (face: Face) => ({fontFamily:face.font,fontSize:face.size+'px',lineHeight:face.spacing,fontWeight:treatmentWeight(face.treatment),fontStyle:treatmentStyle(face.treatment)});
const copyStyleKey='chimon.quote.reply-copy-style';
const copyDefault={font:'Arial, sans-serif',size:10.5};
export function replyCopyStyle(){try{const v=object(JSON.parse(localStorage.getItem(copyStyleKey)||'null'));return {font:fonts.find(f=>f.value===v.font)?.value||copyDefault.font,size:typeof v.size==='number'&&v.size>=6&&v.size<=28?v.size:copyDefault.size}}catch{return {...copyDefault}}}
export function saveReplyCopyStyle(value:{font:string;size:number}){localStorage.setItem(copyStyleKey,JSON.stringify(value))}
