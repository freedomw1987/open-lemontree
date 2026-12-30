import * as ec2 from 'aws-cdk-lib/aws-ec2';
import * as logs from 'aws-cdk-lib/aws-logs';
import { StageConfig } from './types';

/** Low-cost, single-node, fully disposable development preset. */
export const devConfig: StageConfig = {
  stage: 'dev',
  maxAzs: 2,
  natGateways: 1,
  desiredCount: 1,
  apiCpu: 512,
  apiMemoryMiB: 1024,
  webCpu: 256,
  webMemoryMiB: 512,
  databaseInstanceClass: ec2.InstanceClass.T3,
  databaseInstanceSize: ec2.InstanceSize.MICRO,
  databaseAllocatedStorageGiB: 20,
  multiAz: false,
  storageEncrypted: false,
  backupRetentionDays: 0,
  deletionProtection: false,
  retainData: false,
  logRetention: logs.RetentionDays.ONE_WEEK,
};
