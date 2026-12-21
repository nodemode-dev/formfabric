type Listener = () => void;

export interface TapeLine {
  name: string;
  label: string;
  value: number;
  pinned: boolean;
  points: Array<[number, number, number]>;
}

const listeners = new Set<Listener>();

export const tapeMarks: { lines: TapeLine[] } = { lines: [] };

export function setTapeMarks(lines: TapeLine[]): void {
  if (lines.length === 0 && tapeMarks.lines.length === 0) return;
  tapeMarks.lines = lines;
  for (const f of listeners) f();
}

export function onTapeMarks(f: Listener): () => void {
  listeners.add(f);
  return () => listeners.delete(f);
}
