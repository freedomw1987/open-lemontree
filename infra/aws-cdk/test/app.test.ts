import * as cdk from 'aws-cdk-lib';
import { Template } from 'aws-cdk-lib/assertions';
import { createOpenLemonTreeStack } from '../bin/app';

describe('M08 bin entrypoint', () => {
  it('synthesizes the default dev application without AWS credentials or account context', () => {
    const app = new cdk.App({ context: { stage: 'dev' } });
    const stack = createOpenLemonTreeStack(app);
    const template = Template.fromStack(stack);
    expect(stack.stackName).toBe('OpenLemontree-dev');
    expect(Object.keys(template.findResources('AWS::RDS::DBInstance'))).toHaveLength(1);
    expect(stack.node.tryGetContext('unused')).toBeUndefined();
  });
});
