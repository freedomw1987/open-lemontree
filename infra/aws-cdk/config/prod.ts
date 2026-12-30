import * as ec2 from 'aws-cdk-lib/aws-ec2';
import * as logs from 'aws-cdk-lib/aws-logs';
import { StageConfig } from './types';

/** High-availability production preset with enterprise data-safety defaults. */
export const prodConfig: StageConfig = {
  stage: 'prod',
  maxAzs: 3,
  natGateways: 3,
  desiredCount: 2,
  apiCpu: 1024,
  apiMemoryMiB: 2048,
  webCpu: 512,
  webMemoryMiB: 1024,
  databaseInstanceClass: ec2.InstanceClass.R6G,
  databaseInstanceSize: ec2.InstanceSize.LARGE,
  databaseAllocatedStorageGiB: 50,
  multiAz: true,
  storageEncrypted: true,
  backupRetentionDays: 7,
  deletionProtection: true,
  retainData: true,
  logRetention: logs.RetentionDays.ONE_MONTH,
};
