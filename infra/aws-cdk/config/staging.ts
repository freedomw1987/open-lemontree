import * as ec2 from 'aws-cdk-lib/aws-ec2';
import * as logs from 'aws-cdk-lib/aws-logs';
import { StageConfig } from './types';

/** Disposable pre-production preset with short backup retention for rehearsal. */
export const stagingConfig: StageConfig = {
  stage: 'staging',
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
  backupRetentionDays: 1,
  deletionProtection: false,
  retainData: false,
  logRetention: logs.RetentionDays.ONE_WEEK,
};
