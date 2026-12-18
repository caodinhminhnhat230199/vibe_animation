import type { WasmInstance } from '../bridge/wasm';

export type VbieVmKind = 'number' | 'boolean' | 'string' | 'color' | 'trigger' | 'enumKind';

export interface VbieVmProperty {
  name: string;
  kind: VbieVmKind;
  value: number | boolean | string | null;
  enumValues?: string[];
}

export class VbieViewModel {
  constructor(
    private readonly instance: WasmInstance,
    private readonly isDestroyed: () => boolean,
    private readonly onMutate: () => void,
    private readonly warn: (key: string, msg: string) => void,
  ) {}

  properties(): VbieVmProperty[] {
    if (this.isDestroyed()) return [];
    return JSON.parse(this.instance.vm_properties()) as VbieVmProperty[];
  }

  setNumber(name: string, value: number): void {
    if (this.isDestroyed()) return;
    if (!Number.isFinite(value)) {
      this.warn(`\0vm_nonfinite ${name}`, `vbie: viewModel.setNumber("${name}") ignores non-finite (${value})`);
      return;
    }
    if (this.instance.vm_set_number(name, value)) this.onMutate();
    else this.warn(`\0vm_num ${name}`, `vbie: unknown ViewModel number property "${name}"`);
  }

  getNumber(name: string): number | undefined {
    return this.isDestroyed() ? undefined : this.instance.vm_get_number(name);
  }

  setBool(name: string, value: boolean): void {
    if (this.isDestroyed()) return;
    if (this.instance.vm_set_bool(name, value)) this.onMutate();
    else this.warn(`\0vm_bool ${name}`, `vbie: unknown ViewModel bool property "${name}"`);
  }

  getBool(name: string): boolean | undefined {
    return this.isDestroyed() ? undefined : this.instance.vm_get_bool(name);
  }

  setString(name: string, value: string): void {
    if (this.isDestroyed()) return;
    if (this.instance.vm_set_string(name, value)) this.onMutate();
    else this.warn(`\0vm_str ${name}`, `vbie: unknown ViewModel string property "${name}"`);
  }

  getString(name: string): string | undefined {
    return this.isDestroyed() ? undefined : this.instance.vm_get_string(name);
  }

  setColor(name: string, argb: number): void {
    if (this.isDestroyed()) return;
    if (this.instance.vm_set_color(name, argb >>> 0)) this.onMutate();
    else this.warn(`\0vm_color ${name}`, `vbie: unknown ViewModel color property "${name}"`);
  }

  getColor(name: string): number | undefined {
    return this.isDestroyed() ? undefined : this.instance.vm_get_color(name);
  }

  fireTrigger(name: string): void {
    if (this.isDestroyed()) return;
    if (this.instance.vm_fire_trigger(name)) this.onMutate();
    else this.warn(`\0vm_trig ${name}`, `vbie: unknown ViewModel trigger property "${name}"`);
  }
}
