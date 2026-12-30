import { devConfig } from './dev';
import { prodConfig } from './prod';
import { stagingConfig } from './staging';
import { Stage, StageConfig } from './types';

export type { Stage, StageConfig } from './types';

export function getStageConfig(stage: Stage): StageConfig {
  switch (stage) {
    case 'dev':
      return devConfig;
    case 'staging':
      return stagingConfig;
    case 'prod':
      return prodConfig;
    default:
      throw new Error(`Unsupported stage "${String(stage)}"; expected dev, staging, or prod.`);
  }
}
