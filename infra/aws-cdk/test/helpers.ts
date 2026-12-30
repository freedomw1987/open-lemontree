import * as cdk from 'aws-cdk-lib';
import { Template } from 'aws-cdk-lib/assertions';
import { OpenLemonTreeStack, OpenLemonTreeStackProps } from '../lib/open-lemontree-stack';
import { getStageConfig, Stage } from '../config/environments';

export interface StageFixture {
  stack: OpenLemonTreeStack;
  template: Template;
}

export function synthStage(stage: Stage, overrides: Partial<OpenLemonTreeStackProps> = {}): StageFixture {
  const app = new cdk.App();
  const stack = new OpenLemonTreeStack(app, `OpenLemontree-${stage}`, {
    stage,
    config: getStageConfig(stage),
    domainName: `${stage}.open-lemontree.example.invalid`,
    apiImageUri: 'open-lemontree/api:test',
    webImageUri: 'open-lemontree/web:test',
    ...overrides,
  });
  return { stack, template: Template.fromStack(stack) };
}

export function resources(template: Template, type: string): Record<string, any> {
  return template.findResources(type);
}

export function onlyResource(template: Template, type: string): any {
  const found = Object.values(resources(template, type));
  expect(found).toHaveLength(1);
  return found[0];
}

export function container(template: Template, name: 'api' | 'web'): any {
  const definitions = Object.values(resources(template, 'AWS::ECS::TaskDefinition'));
  for (const definition of definitions) {
    const match = definition.Properties.ContainerDefinitions.find((item: any) => item.Name === name);
    if (match) return match;
  }
  throw new Error(`No ${name} container found; check the ECS task definition contract.`);
}

export function tagValue(resource: any, key: string): string | undefined {
  return resource.Properties?.Tags?.find((tag: any) => tag.Key === key)?.Value;
}
