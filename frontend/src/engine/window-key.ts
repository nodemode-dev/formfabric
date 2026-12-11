const STORE = 'ffb.windowKey';

function take(): string {
  const holder = window as unknown as { __FFB_WINDOW__?: unknown };
  const found = holder.__FFB_WINDOW__;
  try { delete holder.__FFB_WINDOW__; } catch { holder.__FFB_WINDOW__ = undefined; }
  return typeof found === 'string' ? found : '';
}

let key = take();
let settle: () => void = () => undefined;
const settled = new Promise<void>((resolve) => { settle = resolve; });

export function keySettled(): Promise<void> {
  return settled;
}

export function windowKey(): string {
  return key;
}

function stored(): string {
  try { return sessionStorage.getItem(STORE) ?? ''; } catch { return ''; }
}

function keep(value: string): void {
  try { sessionStorage.setItem(STORE, value); } catch { return; }
}

async function accepted(base: string, value: string): Promise<boolean> {
  try {
    const response = await fetch(`${base}/api/recent`, { headers: { 'x-ffb-window': value }, cache: 'no-store' });
    return response.ok;
  } catch { return false; }
}

export function claimWindowKey(base: string): Promise<string> {
  const claim = claimOnce(base);
  claim.then(settle, settle);
  return claim;
}

async function claimOnce(base: string): Promise<string> {
  if (key) return key;
  const kept = stored();
  if (kept && await accepted(base, kept)) {
    key = kept;
    return key;
  }
  const code = claimCode();
  if (!code) return key;
  try {
    const response = await fetch(`${base}/api/window/key`, {
      method: 'POST', cache: 'no-store', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ code }),
    });
    if (!response.ok) return key;
    const body = (await response.json()) as { key?: unknown };
    if (typeof body.key === 'string' && body.key) {
      key = body.key;
      keep(key);
    }
  } catch { return key; } finally { dropCode(); }
  return key;
}

const CODE_STORE = 'ffb.claimCode';

function liftCode(): void {
  const found = /^#claim=([A-Za-z0-9_-]{8,128})$/.exec(location.hash);
  if (!found) return;
  try { sessionStorage.setItem(CODE_STORE, found[1]); } catch { pending = found[1]; }
  history.replaceState(history.state, '', location.pathname + location.search);
}

let pending = '';

function claimCode(): string {
  try { return sessionStorage.getItem(CODE_STORE) ?? pending; } catch { return pending; }
}

function dropCode(): void {
  pending = '';
  try { sessionStorage.removeItem(CODE_STORE); } catch { return; }
}

liftCode();
