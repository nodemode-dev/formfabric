import { t } from './i18n';

export type WordKind = 'field' | 'choice' | 'point' | 'joint' | 'step' | 'noun';

const SIDE = /^(?:(l|r)_)?(.+?)(?:[._](L|R))?$/;
const NUMBERED = /^(Panel|Seam|Style|Fabric|Graphic) (\d+)$/;

export function word(text: string, kind: WordKind): string {
  const keyed = `${text}#${kind}`;
  const found = t(keyed);
  return found === keyed ? t(text) : found;
}

export function choice(value: string | number, all: ReadonlyArray<string | number>): string {
  const unit = value === 'in' && all.includes('mm');
  return typeof value === 'number' || unit ? String(value) : word(value, 'choice');
}

export function sided(name: string, kind: 'point' | 'joint'): string {
  const m = SIDE.exec(name);
  const side = (m?.[1] ?? m?.[3])?.toUpperCase();
  if (!m || !side) return word(name, kind);
  const base = word(m[2], kind);
  return base === m[2] ? name : `${base} (${t(side === 'L' ? 'Left' : 'Right')})`;
}

export function numbered(name: string): string {
  const m = NUMBERED.exec(name);
  return m ? `${t(m[1])} ${m[2]}` : name;
}
