import { TurboModuleRegistry, type TurboModule } from 'react-native';

export interface Spec extends TurboModule {
  // Writes one line to standard output and flushes it.
  log(line: string): void;
}

export default TurboModuleRegistry.getEnforcing<Spec>('NativeBench');
