import { t } from '../ui/i18n';
import { toast } from '../ui/toast';
import { inDesktop } from './desktop';

export interface DesktopEntryStatus { outcome: 'none' | 'added' | 'updated' | 'kept' | 'off' | 'failed'; appimage: boolean; enabled: boolean; path: string }

let known: DesktopEntryStatus | null = null;
const watchers = new Set<(s: DesktopEntryStatus | null) => void>();

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T | null> {
  if (!inDesktop()) return null;
  try {
    const core = await import('@tauri-apps/api/core');
    return await core.invoke<T>(cmd, args);
  } catch {
    return null;
  }
}

function tell(): void {
  for (const w of watchers) w(known);
}

export const desktopEntry = (): DesktopEntryStatus | null => known;

export function onDesktopEntry(fn: (s: DesktopEntryStatus | null) => void): void {
  watchers.add(fn);
  fn(known);
}

export async function setDesktopEntry(on: boolean): Promise<void> {
  const done = await call<unknown>('desktop_entry_set', { on });
  known = await call<DesktopEntryStatus>('desktop_entry_status');
  tell();
  if (done === null || done === 'failed' || known?.enabled !== on) toast(t('FormFabric could not change its applications menu entry. Try again in Preferences.'), 'error');
  else toast(on ? t('FormFabric is in your applications menu.') : t('FormFabric was removed from your applications menu. You can add it again in Preferences.'));
}

export async function announceDesktopEntry(): Promise<void> {
  known = await call<DesktopEntryStatus>('desktop_entry_status');
  tell();
  if (known?.outcome === 'added') toast(t('FormFabric was added to your applications menu. You can remove it now or turn this off at any time in Preferences.'), 'info', { ms: 15000, actions: [{ label: t('Remove'), run: () => void setDesktopEntry(false) }] });
}
