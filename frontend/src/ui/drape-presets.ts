import { t } from './i18n';
import type { DRAPE_PRESETS } from './prefs';

export type DrapePreset = (typeof DRAPE_PRESETS)[number];

export const DRAPE_SETTINGS_EVENT = 'ff:drape-settings';

export interface DrapeSettings {
  preset?: string;
  base_preset?: string;
  preset_params?: { substeps?: number; collision_thickness?: number } | null;
}

const word = (keyed: string): string => keyed.split('#')[0];

const PRESETS: Record<DrapePreset, { name: () => string; about: () => string }> = {
  fast: { name: () => t('Fast'), about: () => t('Fast') },
  light: { name: () => word(t('Light#drape')), about: () => t('Quicker than Normal. Cloth can pass through itself.') },
  normal: { name: () => word(t('Normal#drape')), about: () => t('Finer than Light, and cloth keeps off itself. Takes about three times as long.') },
  quality: { name: () => t('Quality'), about: () => t('Quality') },
  final: { name: () => t('Final'), about: () => t('Final') },
};

export const drapeName = (id: DrapePreset): string => PRESETS[id].name();
export const drapeAbout = (id: DrapePreset): string => PRESETS[id].about();
