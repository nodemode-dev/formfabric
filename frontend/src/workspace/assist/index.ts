import type { ShellDeps } from '../../shell/deps';
import { AssistDrawer } from './drawer';

export function mountAssist(root: HTMLElement, deps: ShellDeps): void {
  new AssistDrawer(root, deps);
}
