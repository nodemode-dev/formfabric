import { openStream, type Stream } from '../agent/sse';
import { keySettled } from './window-key';

export interface GradeNews { rule: number; panel: number; panel_name: string | null; measure: string; state: 'unfit' | 'removed' }
/** `document` is there when the command put another garment in place: the path of its file, or null when it has none yet. */
export interface EngineChanged { type: 'engine.changed'; epoch: number; name: string; document?: string | null; grade_rules?: GradeNews[] }
export type Link = 'connecting' | 'up' | 'down';

type Listener = (e: EngineChanged) => void;
type LinkListener = (state: Link) => void;

const listeners = new Set<Listener>();
const linkListeners = new Set<LinkListener>();
let source: Stream | null = null;
let link: Link = 'connecting';
let seen = false;
let asked = false;

function eventsUrl(): string {
  const injected = (window as unknown as { __FFB_ENGINE__?: string }).__FFB_ENGINE__;
  return `${injected ? injected.replace(/\/$/, '') : ''}/api/events`;
}

function setLink(next: Link): void {
  if (next === link) return;
  link = next;
  for (const fn of linkListeners) fn(next);
}

function open(): void {
  if (asked || !(listeners.size || linkListeners.size)) return;
  asked = true;
  void keySettled().then(() => { source = source ?? stream(); });
}

function stream(): Stream {
  return openStream(eventsUrl(), {
    open: () => { seen = true; setLink('up'); },
    error: (refused) => setLink(refused || seen ? 'down' : 'connecting'),
    message: (text) => {
      setLink('up');
      try {
        const data = JSON.parse(text) as Partial<EngineChanged>;
        if (data.type !== 'engine.changed') return;
        const e: EngineChanged = { type: 'engine.changed', epoch: Number(data.epoch ?? 0), name: String(data.name ?? ''), document: data.document, grade_rules: Array.isArray(data.grade_rules) ? data.grade_rules : undefined };
        for (const fn of listeners) fn(e);
      } catch { return; }
    },
  });
}

export function onEngineChanged(cb: Listener): () => void {
  listeners.add(cb);
  open();
  return () => { listeners.delete(cb); };
}

export function onEngineLink(cb: LinkListener): () => void {
  linkListeners.add(cb);
  cb(link);
  open();
  return () => { linkListeners.delete(cb); };
}
