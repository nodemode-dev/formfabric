import { startApp } from './app';
import { claimWindow } from './engine/service';
import { startLanguage, startPageTranslator } from './ui/i18n';
import { bootScale } from './ui/ui-scale';

bootScale();

void claimWindow().finally(() => startLanguage().finally(() => { startApp(); startPageTranslator(); }));
