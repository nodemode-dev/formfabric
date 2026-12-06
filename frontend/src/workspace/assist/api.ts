import { serviceUrl } from '../../engine/service';

export type ToolId = 'size' | 'chart' | 'fabric' | 'pattern';

export interface Named { id: string; name?: string; label?: string; category?: string; difficulty?: string }
export interface AssistCatalogue { categories: Named[]; systems: Named[]; sizes: string[]; uses: Named[]; fabrics: Named[]; garments: Named[] }

export interface SizeAnswer {
  size: string; labels: Record<string, string>; basis: string; decided_by: string; between: string | null; fit: string;
  category_name: string; body: Record<string, string>; notes: string[]; system?: string; label?: string;
}
export interface ChartAnswer { category_name: string; system: string; system_name: string; rows: Array<{ size: string; label: string; body: Record<string, string> }> }
export interface FabricPick { id: string; name: string; fibre: string; weight: string; why: string; stretch: string; drape: string; breathability: number; warmth: number; care: string; cost: string; sustainability: number; preset: string; fits_filters: boolean }
export interface FabricAnswer { picks: FabricPick[]; matched: Array<{ id: string; label: string; note: string }>; also_consider?: string[]; suggestions?: string[]; note?: string }
export interface PieceRow { name: string; count: number; fold: boolean; grain: string; cut_width: number; cut_height: number }
export interface DraftRect { name: string; x: number; y: number; width: number; height: number }
export interface PatternAnswer {
  garment: string | null; name?: string; category?: string; difficulty?: string; hours?: number; who?: string; size?: string; fit?: string; unit?: string;
  garment_length?: number; fabric?: FabricPick; fabric_choices?: string[]; pieces?: PieceRow[]; notions?: string[]; stitches?: string[]; steps?: string[];
  yardage?: { buy: string; lining?: string; fabric_width: string }; notes?: string[]; draft?: DraftRect[]; suggestions?: string[]; note?: string;
}

export class AssistError extends Error {
  constructor(message: string, readonly status: number) {
    super(message);
    this.name = 'AssistError';
  }
}

export function cleanArgs(raw: Record<string, string | boolean | undefined>, numeric: readonly string[]): Record<string, string | number | boolean> {
  const out: Record<string, string | number | boolean> = {};
  for (const [k, v] of Object.entries(raw)) {
    if (v === undefined || v === '' || v === false) continue;
    if (typeof v === 'boolean') { out[k] = v; continue; }
    const s = v.trim();
    if (!s) continue;
    if (numeric.includes(k)) {
      const n = Number(s.replace(',', '.'));
      if (!Number.isFinite(n)) throw new AssistError(`${k} must be a number`, 0);
      out[k] = n;
    } else {
      out[k] = s;
    }
  }
  return out;
}

export function draftCalls(rects: readonly DraftRect[], at: readonly [number, number] = [0, 0]): Array<{ name: string; args: Record<string, number | string> }> {
  return rects.map((r) => ({ name: 'pattern.rectangle', args: { x: r.x + at[0], y: r.y + at[1], width: r.width, height: r.height, name: r.name } }));
}

let cached: Promise<AssistCatalogue | null> | null = null;

export function loadCatalogue(): Promise<AssistCatalogue | null> {
  if (cached) return cached;
  cached = (async () => {
    try {
      const r = await fetch(serviceUrl('/api/assist'), { cache: 'no-store' });
      return r.ok ? ((await r.json()) as AssistCatalogue) : null;
    } catch { return null; }
  })();
  void cached.then((c) => { if (!c) cached = null; });
  return cached;
}

export async function ask<T>(tool: ToolId, args: Record<string, unknown>): Promise<T> {
  let r: Response;
  try {
    r = await fetch(serviceUrl(`/api/assist/${tool}`), { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(args) });
  } catch (err) {
    throw new AssistError(err instanceof Error ? err.message : String(err), 0);
  }
  if (!r.ok) {
    let detail = r.statusText;
    try { const body = (await r.json()) as { detail?: unknown }; if (typeof body.detail === 'string') detail = body.detail; } catch { detail = r.statusText; }
    throw new AssistError(detail, r.status);
  }
  return (await r.json()) as T;
}
