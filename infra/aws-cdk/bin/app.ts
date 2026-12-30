#!/usr/bin/env node
import * as cdk from 'aws-cdk-lib';
import { getStageConfig, Stage } from '../config/environments';
import { OpenLemonTreeStack } from '../lib/open-lemontree-stack';

function optionalString(app: cdk.App, key: string): string | undefined {
  const value = app.node.tryGetContext(key);
  return typeof value === 'string' && value.length > 0 ? value : undefined;
}

function contextBoolean(app: cdk.App, key: string): boolean {
  const value = app.node.tryGetContext(key);
  return value === true || value === 'true';
}

export function createOpenLemonTreeStack(app: cdk.App): OpenLemonTreeStack {
  const stage = (app.node.tryGetContext('stage') ?? 'dev') as Stage;
  const config = getStageConfig(stage);
  return new OpenLemonTreeStack(app, `OpenLemontree-${stage}`, {
    env: {
      account: process.env.CDK_DEFAULT_ACCOUNT,
      region: process.env.CDK_DEFAULT_REGION,
    },
    stage,
    config,
    domainName: optionalString(app, 'domainName') ?? `${stage}.open-lemontree.example.invalid`,
    databaseName: optionalString(app, 'databaseName'),
    apiImageUri: optionalString(app, 'apiImageUri') ?? 'open-lemontree/api:latest',
    webImageUri: optionalString(app, 'webImageUri') ?? 'open-lemontree/web:latest',
    certificateArn: optionalString(app, 'certificateArn'),
    eeLicenseSecretArn: optionalString(app, 'eeLicenseSecretArn'),
    createBackupBucket: contextBoolean(app, 'createBackupBucket'),
    hostedZoneId: optionalString(app, 'hostedZoneId'),
    hostedZoneName: optionalString(app, 'hostedZoneName'),
  });
}

if (require.main === module) {
  createOpenLemonTreeStack(new cdk.App());
}
