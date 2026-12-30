import * as fs from 'node:fs';
import * as path from 'node:path';
import { container, resources, synthStage } from './helpers';
import { getStageConfig, Stage } from '../config/environments';

function composeApiEnvironmentKeys(): string[] {
  // Given the authoritative compose file, read only the api.environment mapping.
  const compose = fs.readFileSync(path.resolve(__dirname, '../../../docker-compose.yml'), 'utf8');
  const apiService = compose.match(/^  api:\n([\s\S]*?)^  web:/m)?.[1];
  if (!apiService) throw new Error('docker-compose.yml is missing the api service; restore the shared contract.');
  const environment = apiService.match(/^    environment:\n([\s\S]*?)^    depends_on:/m)?.[1];
  if (!environment) throw new Error('docker-compose.yml is missing api.environment; restore the shared contract.');
  return [...environment.matchAll(/^      ([A-Z][A-Z0-9_]+):/gm)].map((match) => match[1]).sort();
}

describe('M08 DoD-3 — Docker Compose environment contract', () => {
  it('injects exactly the base Compose API environment keys, with secrets kept out of Environment', () => {
    const expected = composeApiEnvironmentKeys();
    expect(expected).toEqual([
      'DATABASE_URL',
      'LT_BIND_ADDR',
      'LT_JWT_SECRET',
      'LT_LOG_FORMAT',
      'LT_MIGRATE_DATABASE_URL',
      'RUST_LOG',
    ]);
    for (const stage of ['dev', 'staging', 'prod'] as const) {
      const api = container(synthStage(stage).template, 'api');
      const plainKeys = (api.Environment ?? []).map((entry: any) => entry.Name);
      const secretKeys = (api.Secrets ?? []).map((entry: any) => entry.Name);
      expect([...plainKeys, ...secretKeys].sort()).toEqual(expected);
      expect(secretKeys).toEqual(expect.arrayContaining(['DATABASE_URL', 'LT_JWT_SECRET', 'LT_MIGRATE_DATABASE_URL']));
      expect(plainKeys).not.toEqual(expect.arrayContaining(['DATABASE_URL', 'LT_JWT_SECRET', 'LT_MIGRATE_DATABASE_URL']));
      expect(api.Environment).toEqual(expect.arrayContaining([
        { Name: 'LT_BIND_ADDR', Value: '0.0.0.0:8080' },
        { Name: 'LT_LOG_FORMAT', Value: 'json' },
        { Name: 'RUST_LOG', Value: 'info' },
      ]));
    }
  });

  it('keeps web free of invented AWS business configuration', () => {
    const web = container(synthStage('prod').template, 'web');
    expect(web.Environment ?? []).toEqual([]);
    expect(web.Secrets ?? []).toEqual([]);
  });

  it('uses CloudWatch awslogs for both application containers', () => {
    const { template } = synthStage('prod');
    for (const name of ['api', 'web'] as const) {
      expect(container(template, name).LogConfiguration.LogDriver).toBe('awslogs');
      expect(container(template, name).LogConfiguration.Options['awslogs-group']).toBeDefined();
    }
  });

  it('keeps the nginx api:8080 upstream working through stage-isolated Service Connect', () => {
    const { template } = synthStage('dev');
    const services = Object.values(resources(template, 'AWS::ECS::Service'));
    const api = services.find((service) => service.Properties.ServiceName.endsWith('-api'));
    const web = services.find((service) => service.Properties.ServiceName.endsWith('-web'));
    const connectService = api.Properties.ServiceConnectConfiguration.Services[0];
    expect(connectService).toMatchObject({ DiscoveryName: 'api', PortName: 'api' });
    expect(connectService.ClientAliases).toEqual([{ DnsName: 'api', Port: 8080 }]);
    expect(web.Properties.ServiceConnectConfiguration.Namespace).toBeDefined();
    expect(api.Properties.ServiceConnectConfiguration.Namespace).toEqual(web.Properties.ServiceConnectConfiguration.Namespace);
  });

  it('uses ECS rolling updates with circuit-breaker rollback', () => {
    const { template } = synthStage('prod');
    for (const service of Object.values(resources(template, 'AWS::ECS::Service'))) {
      expect(service.Properties.DeploymentConfiguration).toMatchObject({
        MaximumPercent: 200,
        MinimumHealthyPercent: 100,
        DeploymentCircuitBreaker: { Enable: true, Rollback: true },
      });
      expect(service.Properties.DeploymentController.Type).toBe('ECS');
    }
  });
});

describe('M08 DoD-4 — explicit stage presets', () => {
  it.each([
    ['dev', 1, false, 0, false],
    ['staging', 1, false, 1, false],
    ['prod', 2, true, 7, true],
  ] as const)('defines the %s topology and data-safety preset', (stage: Stage, desiredCount, multiAz, backupDays, deletionProtection) => {
    const preset = getStageConfig(stage);
    expect(preset.desiredCount).toBe(desiredCount);
    expect(preset.multiAz).toBe(multiAz);
    expect(preset.backupRetentionDays).toBe(backupDays);
    expect(preset.deletionProtection).toBe(deletionProtection);
  });

  it('rejects an unknown stage instead of silently deploying dev settings', () => {
    expect(() => getStageConfig('qa' as Stage)).toThrow(/stage/i);
  });
});
