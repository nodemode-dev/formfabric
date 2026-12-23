import { startApp } from './app';
import { claimWindow } from './engine/service';
import { hideBrowserMenu } from './ui/browser-menu';
import { startLanguage, startPageTranslator } from './ui/i18n';
import { bootScale } from './ui/ui-scale';

hideBrowserMenu();
bootScale();

void claimWindow().finally(() => startLanguage().finally(() => { startApp(); startPageTranslator(); }));
