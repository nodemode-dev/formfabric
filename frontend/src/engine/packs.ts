import { serviceUrl } from './service';

export interface PackDownload {
  state: 'idle' | 'running' | 'done' | 'failed';
  done: number;
  total: number;
  error: string | null;
}

export interface PackInfo {
  id: string;
  title: string;
  version: string;
  asset: string;
  bytes: number;
  sha256: string;
  present: boolean;
  folder: string;
  download: PackDownload;
}

export interface PacksReply {
  packs: PackInfo[];
  folder: string;
}

async function send(path: string, init?: RequestInit): Promise<PacksReply> {
  const response = await fetch(serviceUrl(path), { cache: 'no-store', ...init });
  const body = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(String((body as { detail?: string }).detail ?? response.statusText));
  return body as PacksReply;
}

export function fetchPacks(): Promise<PacksReply> {
  return send('/api/packs');
}

export function downloadPack(name: string): Promise<PacksReply> {
  return send(`/api/packs/${encodeURIComponent(name)}/download`, { method: 'POST' });
}

export function removePack(name: string): Promise<PacksReply> {
  return send(`/api/packs/${encodeURIComponent(name)}`, { method: 'DELETE' });
}
