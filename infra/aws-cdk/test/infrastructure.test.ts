import { Match } from 'aws-cdk-lib/assertions';
import { container, onlyResource, resources, synthStage, tagValue } from './helpers';

function ingressRules(template: any): any[] {
  const rules: any[] = [];
  for (const resource of Object.values(template.toJSON().Resources) as any[]) {
    if (resource.Type === 'AWS::EC2::SecurityGroup') {
      rules.push(...(resource.Properties.SecurityGroupIngress ?? []));
    }
    if (resource.Type === 'AWS::EC2::SecurityGroup.Ingress') {
      rules.push(resource.Properties);
    }
  }
  return rules;
}

describe('M08 AC-1 — synthesizable single-organization infrastructure', () => {
  it('creates VPC, two Fargate services, private RDS, ALB, secrets and CloudWatch logs', () => {
    const { template } = synthStage('dev');
    expect(Object.keys(resources(template, 'AWS::EC2::VPC'))).toHaveLength(1);
    expect(Object.keys(resources(template, 'AWS::ECS::Service'))).toHaveLength(2);
    expect(Object.keys(resources(template, 'AWS::ECS::TaskDefinition'))).toHaveLength(2);
    expect(Object.keys(resources(template, 'AWS::RDS::DBInstance'))).toHaveLength(1);
    expect(Object.keys(resources(template, 'AWS::ElasticLoadBalancingV2::LoadBalancer'))).toHaveLength(1);
    expect(Object.keys(resources(template, 'AWS::SecretsManager::Secret')).length).toBeGreaterThanOrEqual(3);
    expect(Object.keys(resources(template, 'AWS::Logs::LogGroup'))).toHaveLength(2);
    template.hasResourceProperties('AWS::ECS::Service', { LaunchType: 'FARGATE' });
    template.hasResourceProperties('AWS::ElasticLoadBalancingV2::TargetGroup', { HealthCheckPath: '/health' });
  });

  it('places every RDS subnet in the non-public Database subnet tier', () => {
    const { template } = synthStage('prod');
    const json = template.toJSON();
    const subnets = resources(template, 'AWS::EC2::Subnet');
    const databaseSubnetRefs = Object.entries(subnets)
      .filter(([, subnet]) => tagValue(subnet, 'aws-cdk:subnet-name') === 'Database')
      .map(([logicalId, subnet]) => {
        expect(subnet.Properties.MapPublicIpOnLaunch).not.toBe(true);
        return { Ref: logicalId };
      });
    expect(databaseSubnetRefs.length).toBeGreaterThanOrEqual(2);
    const group = onlyResource(template, 'AWS::RDS::DBSubnetGroup');
    expect(group.Properties.SubnetIds).toEqual(expect.arrayContaining(databaseSubnetRefs));
    expect(group.Properties.SubnetIds).toHaveLength(databaseSubnetRefs.length);
    expect(onlyResource(template, 'AWS::RDS::DBInstance').Properties.PubliclyAccessible).toBe(false);
    expect(json.Resources).toBeDefined();
  });

  it('allows no public ingress rule covering PostgreSQL port 5432', () => {
    for (const stage of ['dev', 'staging', 'prod'] as const) {
      const { template } = synthStage(stage);
      const publicDatabaseRules = ingressRules(template).filter((rule) => {
        const publicCidr = rule.CidrIp === '0.0.0.0/0' || rule.CidrIpv6 === '::/0';
        const coversPostgres = rule.IpProtocol === '-1' || (rule.FromPort <= 5432 && rule.ToPort >= 5432);
        return publicCidr && coversPostgres;
      });
      expect(publicDatabaseRules).toEqual([]);
    }
  });

  it('keeps default image account and region as CloudFormation pseudo references', () => {
    const { template } = synthStage('dev');
    const serialized = JSON.stringify(template.toJSON());
    expect(container(template, 'api').Image).toBeDefined();
    expect(container(template, 'web').Image).toBeDefined();
    expect(serialized.match(/(?<!\d)\d{12}(?!\d)/g) ?? []).toEqual([]);
    expect(serialized.match(/\b(?:us|eu|ap|ca|sa|af|me|il)-[a-z]+-\d\b/g) ?? []).toEqual([]);
    expect(serialized).toContain('"Ref":"AWS::AccountId"');
    expect(serialized).toContain('"Ref":"AWS::Region"');
  });

  it('preserves a cross-account ECR registry instead of rewriting it to the stack account', () => {
    const imageUri = '999999999999.dkr.ecr.eu-west-1.amazonaws.com/open-lemontree/api:v1';
    const { template } = synthStage('dev', { apiImageUri: imageUri });
    const image = JSON.stringify(container(template, 'api').Image);
    expect(image).toContain('999999999999.dkr.ecr.eu-west-1.');
    expect(image).toContain('/open-lemontree/api:v1');
    expect(image).toContain('AWS::URLSuffix');
  });

  it('preserves a cross-region ECR registry instead of rewriting it to the stack region', () => {
    const imageUri = '111111111111.dkr.ecr.ap-southeast-2.amazonaws.com/open-lemontree/api:v2';
    const { template } = synthStage('dev', { apiImageUri: imageUri });
    const image = JSON.stringify(container(template, 'api').Image);
    expect(image).toContain('111111111111.dkr.ecr.ap-southeast-2.');
    expect(image).toContain('/open-lemontree/api:v2');
    expect(image).toContain('AWS::URLSuffix');
  });

  it('supports an ECR digest URI without converting it to a mutable tag', () => {
    const digest = `sha256:${'a'.repeat(64)}`;
    const imageUri = `111111111111.dkr.ecr.eu-west-1.amazonaws.com/open-lemontree/api@${digest}`;
    const { template } = synthStage('prod', { apiImageUri: imageUri });
    const image = JSON.stringify(container(template, 'api').Image);
    expect(image).toContain('111111111111.dkr.ecr.eu-west-1.');
    expect(image).toContain(`/open-lemontree/api@${digest}`);
    expect(image).toContain('AWS::URLSuffix');
    expect(image).not.toContain(':latest');
  });
});

describe('M08 AC-3 — production security baseline', () => {
  it('enables RDS encryption, backups, deletion protection and multi-AZ in prod', () => {
    const { template } = synthStage('prod');
    const database = onlyResource(template, 'AWS::RDS::DBInstance');
    expect(database.Properties.StorageEncrypted).toBe(true);
    expect(database.Properties.BackupRetentionPeriod).toBeGreaterThan(0);
    expect(database.Properties.DeletionProtection).toBe(true);
    expect(database.Properties.MultiAZ).toBe(true);
    expect(database.DeletionPolicy).toBe('Retain');
    expect(database.UpdateReplacePolicy).toBe('Retain');
  });

  it('disables dev backup and deletion protection and permits clean destruction', () => {
    const { template } = synthStage('dev');
    const database = onlyResource(template, 'AWS::RDS::DBInstance');
    expect(database.Properties.StorageEncrypted).toBe(false);
    expect(database.Properties.BackupRetentionPeriod).toBe(0);
    expect(database.Properties.DeletionProtection).toBe(false);
    expect(database.Properties.DeleteAutomatedBackups).toBe(true);
    expect(database.Properties.MultiAZ).toBe(false);
    expect(database.DeletionPolicy).toBe('Delete');
    expect(database.UpdateReplacePolicy).toBe('Delete');
  });

  it('avoids non-production final snapshots with Delete instead of an invalid SkipFinalSnapshot override', () => {
    for (const stage of ['dev', 'staging'] as const) {
      const database = onlyResource(synthStage(stage).template, 'AWS::RDS::DBInstance');
      expect(database.DeletionPolicy).toBe('Delete');
      expect(database.DeletionPolicy).not.toBe('Snapshot');
      expect(database.Properties.SkipFinalSnapshot).toBeUndefined();
    }
    const prod = onlyResource(synthStage('prod').template, 'AWS::RDS::DBInstance');
    expect(prod.DeletionPolicy).toBe('Retain');
    expect(prod.Properties.SkipFinalSnapshot).toBeUndefined();
  });

  it('enables ALB deletion protection only in prod', () => {
    for (const stage of ['dev', 'staging', 'prod'] as const) {
      const loadBalancer = onlyResource(synthStage(stage).template, 'AWS::ElasticLoadBalancingV2::LoadBalancer');
      const attributes = Object.fromEntries(
        loadBalancer.Properties.LoadBalancerAttributes.map((attribute: any) => [attribute.Key, attribute.Value]),
      );
      expect(attributes['deletion_protection.enabled']).toBe(String(stage === 'prod'));
    }
  });

  it('runs two API and web tasks in prod and one low-cost task in dev', () => {
    const prodServices = Object.values(resources(synthStage('prod').template, 'AWS::ECS::Service'));
    const devServices = Object.values(resources(synthStage('dev').template, 'AWS::ECS::Service'));
    expect(prodServices.map((service) => service.Properties.DesiredCount)).toEqual([2, 2]);
    expect(devServices.map((service) => service.Properties.DesiredCount)).toEqual([1, 1]);
  });

  it('serves only HTTPS plus an HTTP redirect and health-checks API and web', () => {
    const { template } = synthStage('prod');
    const listeners = Object.values(resources(template, 'AWS::ElasticLoadBalancingV2::Listener'));
    expect(listeners.map((listener) => listener.Properties.Port).sort((a, b) => a - b)).toEqual([80, 443]);
    const https = listeners.find((listener) => listener.Properties.Port === 443);
    const http = listeners.find((listener) => listener.Properties.Port === 80);
    expect(https.Properties.Protocol).toBe('HTTPS');
    expect(https.Properties.Certificates).toHaveLength(1);
    expect(http.Properties.DefaultActions[0].RedirectConfig).toMatchObject({ Port: '443', Protocol: 'HTTPS', StatusCode: 'HTTP_301' });
    const targets = Object.values(resources(template, 'AWS::ElasticLoadBalancingV2::TargetGroup'));
    expect(targets).toHaveLength(2);
    expect(targets.map((target) => target.Properties.HealthCheckPath)).toEqual(['/health', '/health']);
  });

  it('contains generated or dynamically resolved secrets, never compose placeholder plaintext', () => {
    const { template } = synthStage('prod');
    const serialized = JSON.stringify(template.toJSON());
    for (const forbidden of [
      'replace-with-a-strong-database-password',
      'replace-with-a-random-32-byte-secret',
      'lemon:lemon@',
      'POSTGRES_PASSWORD=',
      'LT_JWT_SECRET=',
    ]) {
      expect(serialized).not.toContain(forbidden);
    }
    template.hasResourceProperties('AWS::SecretsManager::Secret', {
      GenerateSecretString: Match.objectLike({ PasswordLength: 64 }),
    });
  });

  it('references only real RDS secret keys and builds host port and dbname outside secrets', () => {
    const { template } = synthStage('dev');
    const secrets = Object.values(resources(template, 'AWS::SecretsManager::Secret'));
    const master = secrets.find((secret) => secret.Properties.GenerateSecretString?.SecretStringTemplate);
    const applicationUrls = secrets.find((secret) => secret.Properties.SecretString);
    expect(master).toBeDefined();
    expect(applicationUrls).toBeDefined();
    const generator = master.Properties.GenerateSecretString;
    const availableKeys = new Set([
      ...Object.keys(JSON.parse(generator.SecretStringTemplate)),
      generator.GenerateStringKey,
    ]);
    const applicationJson = JSON.stringify(applicationUrls.Properties.SecretString);
    const referencedKeys = [...applicationJson.matchAll(/SecretString:([A-Za-z0-9_]+)/g)].map((match) => match[1]);
    expect(referencedKeys.length).toBeGreaterThan(0);
    expect([...new Set(referencedKeys)].sort()).toEqual(['password', 'username']);
    for (const key of referencedKeys) expect(availableKeys.has(key)).toBe(true);
    for (const missing of ['host', 'port', 'dbname']) {
      expect(applicationJson).not.toContain(`SecretString:${missing}`);
    }
    expect(applicationJson).toContain('Fn::Join');
    expect(applicationJson).toContain('Endpoint.Address');
    expect(applicationJson).toContain('Endpoint.Port');
    expect(applicationJson).toContain('/lemon');
    const taskDefinitionJson = JSON.stringify(resources(template, 'AWS::ECS::TaskDefinition'));
    expect(taskDefinitionJson).not.toMatch(/SecretString:(host|port|dbname)/);
  });
});

describe('M08 AC-4 and enterprise options — isolation, destruction and opt-ins', () => {
  it('isolates stage stack names and every explicitly named shared-resource class', () => {
    const dev = synthStage('dev');
    const staging = synthStage('staging');
    const prod = synthStage('prod');
    expect(new Set([dev.stack.stackName, staging.stack.stackName, prod.stack.stackName]).size).toBe(3);
    for (const fixture of [dev, staging, prod]) {
      const stage = fixture.stack.stage;
      expect(fixture.stack.stackName).toContain(stage);
      expect(onlyResource(fixture.template, 'AWS::ECS::Cluster').Properties.ClusterName).toContain(stage);
      expect(onlyResource(fixture.template, 'AWS::RDS::DBInstance').Properties.DBInstanceIdentifier).toContain(stage);
      for (const logGroup of Object.values(resources(fixture.template, 'AWS::Logs::LogGroup'))) {
        expect(logGroup.Properties.LogGroupName).toContain(`/${stage}/`);
      }
    }
  });

  it('marks non-production data resources Delete and production data resources Retain', () => {
    for (const stage of ['dev', 'staging'] as const) {
      const { template } = synthStage(stage, { createBackupBucket: true });
      expect(onlyResource(template, 'AWS::S3::Bucket').DeletionPolicy).toBe('Delete');
      expect(onlyResource(template, 'AWS::S3::Bucket').UpdateReplacePolicy).toBe('Delete');
      for (const secret of Object.values(resources(template, 'AWS::SecretsManager::Secret'))) {
        expect(secret.DeletionPolicy).toBe('Delete');
      }
      for (const logGroup of Object.values(resources(template, 'AWS::Logs::LogGroup'))) {
        expect(logGroup.DeletionPolicy).toBe('Delete');
      }
    }
    const prod = synthStage('prod', { createBackupBucket: true }).template;
    expect(onlyResource(prod, 'AWS::S3::Bucket').DeletionPolicy).toBe('Retain');
    for (const secret of Object.values(resources(prod, 'AWS::SecretsManager::Secret'))) {
      expect(secret.DeletionPolicy).toBe('Retain');
    }
  });

  it('creates no EE license injection or backup bucket unless explicitly enabled', () => {
    const { template } = synthStage('prod');
    expect(container(template, 'api').Secrets.map((secret: any) => secret.Name)).not.toContain('LT_EE_LICENSE');
    expect(resources(template, 'AWS::S3::Bucket')).toEqual({});
  });

  it('injects an existing EE license secret and creates a hardened auto-emptying dev backup bucket when enabled', () => {
    const { template } = synthStage('dev', {
      eeLicenseSecretArn: 'arn:aws:secretsmanager:eu-west-1:111111111111:secret:test-only-ee-license-AbCdEf',
      createBackupBucket: true,
    });
    expect(container(template, 'api').Secrets).toEqual(expect.arrayContaining([
      expect.objectContaining({ Name: 'LT_EE_LICENSE' }),
    ]));
    const bucket = onlyResource(template, 'AWS::S3::Bucket');
    expect(bucket.Properties.PublicAccessBlockConfiguration).toEqual({
      BlockPublicAcls: true,
      BlockPublicPolicy: true,
      IgnorePublicAcls: true,
      RestrictPublicBuckets: true,
    });
    expect(bucket.Properties.BucketEncryption.ServerSideEncryptionConfiguration[0].ServerSideEncryptionByDefault.SSEAlgorithm).toBe('AES256');
    expect(Object.keys(resources(template, 'Custom::S3AutoDeleteObjects'))).toHaveLength(1);
  });

  it('uses an imported ACM certificate ARN without creating a replacement certificate', () => {
    const certificateArn = 'arn:aws:acm:eu-west-1:111111111111:certificate/test-only';
    const { template } = synthStage('prod', { certificateArn });
    expect(resources(template, 'AWS::CertificateManager::Certificate')).toEqual({});
    const listener = Object.values(resources(template, 'AWS::ElasticLoadBalancingV2::Listener'))
      .find((item) => item.Properties.Port === 443);
    expect(listener.Properties.Certificates[0].CertificateArn).toBe(certificateArn);
  });
});
