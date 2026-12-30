import * as fs from 'node:fs';
import * as path from 'node:path';

describe('M08 CDK static configuration', () => {
  it('declares target-partitions as an array accepted by Stack.regionalFact', () => {
    const config = JSON.parse(fs.readFileSync(path.resolve(__dirname, '../cdk.json'), 'utf8'));
    const partitions = config.context['@aws-cdk/core:target-partitions'];
    expect(Array.isArray(partitions)).toBe(true);
    expect(partitions).toEqual(['aws', 'aws-cn']);
  });
});
