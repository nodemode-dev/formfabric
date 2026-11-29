import { describe, it, expect } from 'vitest';
import { thirdPartyNotices } from '../../../src/ui/notices';

const LICENCE = 'crate: tauri 2.0.0\nLicence: Apache-2.0 OR MIT\nPermission is hereby granted, free of charge';

const settle = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0));

function open(section: HTMLDetailsElement): Promise<void> {
  section.open = true;
  section.dispatchEvent(new Event('toggle'));
  return settle();
}

function close(section: HTMLDetailsElement): void {
  section.open = false;
  section.dispatchEvent(new Event('toggle'));
}

describe('third-party notices in About FormFabric', () => {
  it('fetches nothing until the section is opened, then shows the licence text as plain text', async () => {
    let asked = 0;
    const section = thirdPartyNotices(async () => { asked += 1; return `${LICENCE}\n<b>not markup</b>`; });
    expect(section.open).toBe(false);
    expect(section.querySelector('summary')?.textContent).toBe('Third-party notices');
    expect(asked).toBe(0);
    await open(section);
    const text = section.querySelector('pre') as HTMLElement;
    expect(asked).toBe(1);
    expect(text.textContent).toBe(`${LICENCE}\n<b>not markup</b>`);
    expect(text.querySelector('b')).toBeNull();
  });

  it('asks once however often it is opened after the text arrived', async () => {
    let asked = 0;
    const section = thirdPartyNotices(async () => { asked += 1; return LICENCE; });
    await open(section);
    close(section);
    await open(section);
    expect(asked).toBe(1);
  });

  it('says where the same text is when loading fails, and asks again on the next opening', async () => {
    let asked = 0;
    const section = thirdPartyNotices(async () => {
      asked += 1;
      if (asked === 1) throw new Error('offline');
      return LICENCE;
    });
    await open(section);
    const text = section.querySelector('pre') as HTMLElement;
    expect(text.textContent).toBe('The notices could not be loaded. THIRD-PARTY-NOTICES.txt beside the app holds the same text.');
    close(section);
    await open(section);
    expect(asked).toBe(2);
    expect(text.textContent).toBe(LICENCE);
  });
});
