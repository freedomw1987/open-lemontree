import * as ec2 from 'aws-cdk-lib/aws-ec2';
import * as logs from 'aws-cdk-lib/aws-logs';

export type Stage = 'dev' | 'staging' | 'prod';

export interface StageConfig {
  readonly stage: Stage;
  readonly maxAzs: number;
  readonly natGateways: number;
  readonly desiredCount: number;
  readonly apiCpu: number;
  readonly apiMemoryMiB: number;
  readonly webCpu: number;
  readonly webMemoryMiB: number;
  readonly databaseInstanceClass: ec2.InstanceClass;
  readonly databaseInstanceSize: ec2.InstanceSize;
  readonly databaseAllocatedStorageGiB: number;
  readonly multiAz: boolean;
  readonly storageEncrypted: boolean;
  readonly backupRetentionDays: number;
  readonly deletionProtection: boolean;
  readonly retainData: boolean;
  readonly logRetention: logs.RetentionDays;
}
