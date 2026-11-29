import { fetchNotices } from '../engine/service';
import { el, setText } from './dom';
import { onLanguage, t } from './i18n';

type State = 'idle' | 'loading' | 'done' | 'failed';

export function thirdPartyNotices(load: () => Promise<string> = fetchNotices): HTMLDetailsElement {
  const section = el<HTMLDetailsElement>('<details class="cv-about-notices"><summary></summary><pre class="cv-about-notices-text" tabindex="0" data-no-i18n></pre></details>');
  const summary = section.querySelector('summary') as HTMLElement;
  const text = section.querySelector('pre') as HTMLElement;
  let state: State = 'idle';
  const paint = (): void => {
    setText(summary, t('Third-party notices'));
    if (state === 'loading') setText(text, t('Loading the notices...'));
    if (state === 'failed') setText(text, t('The notices could not be loaded. THIRD-PARTY-NOTICES.txt beside the app holds the same text.'));
  };
  paint();
  onLanguage(paint);
  section.addEventListener('toggle', () => {
    if (!section.open || state === 'loading' || state === 'done') return;
    state = 'loading';
    paint();
    load()
      .then((body) => { state = 'done'; setText(text, body); })
      .catch(() => { state = 'failed'; paint(); });
  });
  return section;
}
