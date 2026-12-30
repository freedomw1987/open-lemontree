import * as cdk from 'aws-cdk-lib';
import * as acm from 'aws-cdk-lib/aws-certificatemanager';
import * as ec2 from 'aws-cdk-lib/aws-ec2';
import * as ecr from 'aws-cdk-lib/aws-ecr';
import * as ecs from 'aws-cdk-lib/aws-ecs';
import * as elbv2 from 'aws-cdk-lib/aws-elasticloadbalancingv2';
import * as iam from 'aws-cdk-lib/aws-iam';
import * as logs from 'aws-cdk-lib/aws-logs';
import * as rds from 'aws-cdk-lib/aws-rds';
import * as route53 from 'aws-cdk-lib/aws-route53';
import * as route53Targets from 'aws-cdk-lib/aws-route53-targets';
import * as s3 from 'aws-cdk-lib/aws-s3';
import * as secretsmanager from 'aws-cdk-lib/aws-secretsmanager';
import * as servicediscovery from 'aws-cdk-lib/aws-servicediscovery';
import { Construct } from 'constructs';
import { Stage, StageConfig } from '../config/environments';

export interface OpenLemonTreeStackProps extends cdk.StackProps {
  readonly stage: Stage;
  readonly config: StageConfig;
  readonly domainName: string;
  readonly databaseName?: string;
  readonly apiImageUri: string;
  readonly webImageUri: string;
  readonly certificateArn?: string;
  readonly eeLicenseSecretArn?: string;
  readonly createBackupBucket?: boolean;
  readonly hostedZoneId?: string;
  readonly hostedZoneName?: string;
}

function imageFromEcrUri(scope: Construct, id: string, imageUri: string): ecs.ContainerImage {
  const registry = imageUri.match(/^(\d{12})\.dkr\.ecr\.([a-z0-9-]+)\.amazonaws\.com\//);
  const reference = registry ? imageUri.slice(registry[0].length) : imageUri;
  const digestMatch = reference.match(/@((?:sha256):[a-f0-9]{64})$/);
  const lastSlash = reference.lastIndexOf('/');
  const lastColon = reference.lastIndexOf(':');
  const hasTag = !digestMatch && lastColon > lastSlash;
  const repositoryName = digestMatch
    ? reference.slice(0, reference.lastIndexOf('@'))
    : hasTag ? reference.slice(0, lastColon) : reference;
  const tagOrDigest = digestMatch?.[1] ?? (hasTag ? reference.slice(lastColon + 1) : 'latest');
  if (!repositoryName || !tagOrDigest || repositoryName.includes(' ') || reference.includes('@') && !digestMatch) {
    throw new Error(`${id} has invalid ECR image URI "${imageUri}".`);
  }

  const repository = registry
    ? ecr.Repository.fromRepositoryAttributes(scope, `${id}Repository`, {
        repositoryName,
        repositoryArn: cdk.Stack.of(scope).formatArn({
          service: 'ecr',
          account: registry[1],
          region: registry[2],
          resource: 'repository',
          resourceName: repositoryName,
          arnFormat: cdk.ArnFormat.SLASH_RESOURCE_NAME,
        }),
      })
    : ecr.Repository.fromRepositoryName(scope, `${id}Repository`, repositoryName);
  return ecs.ContainerImage.fromEcrRepository(repository, tagOrDigest);
}

export class OpenLemonTreeStack extends cdk.Stack {
  public readonly stage: Stage;

  constructor(scope: Construct, id: string, props: OpenLemonTreeStackProps) {
    super(scope, id, props);
    this.stage = props.stage;
    if (props.config.stage !== props.stage) {
      throw new Error(`Stack stage ${props.stage} does not match preset ${props.config.stage}.`);
    }

    const { config, stage } = props;
    const databaseName = props.databaseName ?? 'lemon';
    const isProd = stage === 'prod';
    const dataRemovalPolicy = config.retainData ? cdk.RemovalPolicy.RETAIN : cdk.RemovalPolicy.DESTROY;
    const resourcePrefix = `open-lemontree-${stage}`;
    cdk.Tags.of(this).add('Project', 'OpenLemonTree');
    cdk.Tags.of(this).add('Stage', stage);

    const vpc = new ec2.Vpc(this, 'Vpc', {
      maxAzs: config.maxAzs,
      natGateways: config.natGateways,
      subnetConfiguration: [
        { name: 'Public', subnetType: ec2.SubnetType.PUBLIC },
        { name: 'Application', subnetType: ec2.SubnetType.PRIVATE_WITH_EGRESS },
        { name: 'Database', subnetType: ec2.SubnetType.PRIVATE_ISOLATED },
      ],
    });

    const albSecurityGroup = new ec2.SecurityGroup(this, 'AlbSecurityGroup', {
      vpc,
      securityGroupName: `${resourcePrefix}-alb`,
      description: 'Public HTTP redirect and HTTPS only',
      allowAllOutbound: true,
    });
    albSecurityGroup.addIngressRule(ec2.Peer.anyIpv4(), ec2.Port.tcp(80), 'HTTP redirect to HTTPS');
    albSecurityGroup.addIngressRule(ec2.Peer.anyIpv4(), ec2.Port.tcp(443), 'Public HTTPS');

    const apiSecurityGroup = new ec2.SecurityGroup(this, 'ApiSecurityGroup', {
      vpc,
      securityGroupName: `${resourcePrefix}-api`,
      description: 'API access from the application load balancer only',
    });
    apiSecurityGroup.addIngressRule(albSecurityGroup, ec2.Port.tcp(8080), 'ALB to Rust API');

    const webSecurityGroup = new ec2.SecurityGroup(this, 'WebSecurityGroup', {
      vpc,
      securityGroupName: `${resourcePrefix}-web`,
      description: 'Web access from the application load balancer only',
    });
    webSecurityGroup.addIngressRule(albSecurityGroup, ec2.Port.tcp(80), 'ALB to nginx');

    const databaseSecurityGroup = new ec2.SecurityGroup(this, 'DatabaseSecurityGroup', {
      vpc,
      securityGroupName: `${resourcePrefix}-database`,
      description: 'PostgreSQL access from the Rust API tasks only',
      allowAllOutbound: false,
    });
    databaseSecurityGroup.addIngressRule(apiSecurityGroup, ec2.Port.tcp(5432), 'Rust API to PostgreSQL');

    const database = new rds.DatabaseInstance(this, 'Database', {
      instanceIdentifier: resourcePrefix,
      engine: rds.DatabaseInstanceEngine.postgres({ version: rds.PostgresEngineVersion.VER_16 }),
      instanceType: ec2.InstanceType.of(config.databaseInstanceClass, config.databaseInstanceSize),
      credentials: rds.Credentials.fromGeneratedSecret('lemon', {
        secretName: `open-lemontree/${stage}/postgres`,
      }),
      databaseName,
      vpc,
      vpcSubnets: { subnetGroupName: 'Database' },
      securityGroups: [databaseSecurityGroup],
      publiclyAccessible: false,
      multiAz: config.multiAz,
      storageType: rds.StorageType.GP3,
      allocatedStorage: config.databaseAllocatedStorageGiB,
      maxAllocatedStorage: Math.max(100, config.databaseAllocatedStorageGiB),
      storageEncrypted: config.storageEncrypted,
      backupRetention: cdk.Duration.days(config.backupRetentionDays),
      deleteAutomatedBackups: !config.retainData,
      deletionProtection: config.deletionProtection,
      removalPolicy: dataRemovalPolicy,
    });
    const databaseSecret = database.secret;
    if (!databaseSecret) throw new Error('RDS did not create its credentials secret.');
    // database.secret is an attachment; apply retention to the original generated Secret too.
    const generatedDatabaseSecret = database.node.findChild('Secret') as secretsmanager.Secret;
    if (!config.storageEncrypted) {
      // CloudFormation Validate uses acknowledged-rules metadata (not annotation warnings).
      database.node.defaultChild?.node.addMetadata('aws:cdk:acknowledged-rules', {
        'CloudFormation-Validate::W9008': `${stage} is intentionally unencrypted and disposable; prod always enables encryption.`,
      });
    }

    // CloudFormation dynamic references keep credentials out of the synthesized template.
    // At deploy time they resolve into a second Secrets Manager JSON document containing
    // exactly the URL variable names consumed by docker-compose.yml and the Rust binary.
    const databaseCredential = (field: 'username' | 'password'): string =>
      `{{resolve:secretsmanager:${databaseSecret.secretArn}:SecretString:${field}::}}`;
    const databaseUrl = `postgres://${databaseCredential('username')}:${databaseCredential('password')}@${database.dbInstanceEndpointAddress}:${database.dbInstanceEndpointPort}/${databaseName}`;
    const applicationUrlsResource = new secretsmanager.CfnSecret(this, 'ApplicationUrlsSecret', {
      name: `open-lemontree/${stage}/application-urls`,
      description: 'Dynamically resolved DATABASE_URL and LT_MIGRATE_DATABASE_URL; no plaintext in CloudFormation',
      secretString: JSON.stringify({
        DATABASE_URL: databaseUrl,
        LT_MIGRATE_DATABASE_URL: databaseUrl,
      }),
    });
    applicationUrlsResource.applyRemovalPolicy(dataRemovalPolicy);
    const applicationUrlsSecret = secretsmanager.Secret.fromSecretCompleteArn(
      this,
      'ApplicationUrlsSecretReference',
      applicationUrlsResource.ref,
    );
    const jwtSecret = new secretsmanager.Secret(this, 'JwtSecret', {
      secretName: `open-lemontree/${stage}/jwt`,
      generateSecretString: { passwordLength: 64, excludePunctuation: true },
      removalPolicy: dataRemovalPolicy,
    });
    for (const secret of [generatedDatabaseSecret, jwtSecret]) {
      secret.applyRemovalPolicy(dataRemovalPolicy);
    }

    const cluster = new ecs.Cluster(this, 'Cluster', {
      vpc,
      clusterName: resourcePrefix,
    });
    const namespace = new servicediscovery.PrivateDnsNamespace(this, 'ServiceConnectNamespace', {
      name: `open-lemontree-${stage}.internal`,
      vpc,
      description: 'Stage-isolated ECS Service Connect namespace for the nginx api upstream',
    });

    const apiLogGroup = new logs.LogGroup(this, 'ApiLogGroup', {
      logGroupName: `/open-lemontree/${stage}/api`,
      retention: config.logRetention,
      removalPolicy: dataRemovalPolicy,
    });
    const webLogGroup = new logs.LogGroup(this, 'WebLogGroup', {
      logGroupName: `/open-lemontree/${stage}/web`,
      retention: config.logRetention,
      removalPolicy: dataRemovalPolicy,
    });

    const apiTaskRole = new iam.Role(this, 'ApiTaskRole', {
      assumedBy: new iam.ServicePrincipal('ecs-tasks.amazonaws.com'),
      description: 'Open LemonTree API runtime permissions',
    });
    const apiTaskDefinition = new ecs.FargateTaskDefinition(this, 'ApiTaskDefinition', {
      family: `${resourcePrefix}-api`,
      cpu: config.apiCpu,
      memoryLimitMiB: config.apiMemoryMiB,
      taskRole: apiTaskRole,
      runtimePlatform: { cpuArchitecture: ecs.CpuArchitecture.X86_64, operatingSystemFamily: ecs.OperatingSystemFamily.LINUX },
    });
    const apiSecrets: Record<string, ecs.Secret> = {
      DATABASE_URL: ecs.Secret.fromSecretsManager(applicationUrlsSecret, 'DATABASE_URL'),
      LT_MIGRATE_DATABASE_URL: ecs.Secret.fromSecretsManager(applicationUrlsSecret, 'LT_MIGRATE_DATABASE_URL'),
      LT_JWT_SECRET: ecs.Secret.fromSecretsManager(jwtSecret),
    };
    if (props.eeLicenseSecretArn) {
      const eeLicenseSecret = secretsmanager.Secret.fromSecretCompleteArn(this, 'EeLicenseSecret', props.eeLicenseSecretArn);
      // The key name is an infrastructure contract pending M00-US-008 application alignment.
      apiSecrets.LT_EE_LICENSE = ecs.Secret.fromSecretsManager(eeLicenseSecret);
      eeLicenseSecret.grantRead(apiTaskRole);
    }
    apiTaskDefinition.addContainer('api', {
      containerName: 'api',
      image: imageFromEcrUri(apiTaskDefinition, 'ApiImage', props.apiImageUri),
      environment: {
        LT_BIND_ADDR: '0.0.0.0:8080',
        LT_LOG_FORMAT: 'json',
        RUST_LOG: 'info',
      },
      secrets: apiSecrets,
      portMappings: [{ name: 'api', containerPort: 8080, protocol: ecs.Protocol.TCP }],
      logging: ecs.LogDriver.awsLogs({ logGroup: apiLogGroup, streamPrefix: 'api' }),
      healthCheck: {
        command: ['CMD', 'curl', '-fsS', 'http://127.0.0.1:8080/health'],
        interval: cdk.Duration.seconds(15),
        timeout: cdk.Duration.seconds(5),
        retries: 4,
        startPeriod: cdk.Duration.seconds(15),
      },
    });

    const webTaskDefinition = new ecs.FargateTaskDefinition(this, 'WebTaskDefinition', {
      family: `${resourcePrefix}-web`,
      cpu: config.webCpu,
      memoryLimitMiB: config.webMemoryMiB,
      runtimePlatform: { cpuArchitecture: ecs.CpuArchitecture.X86_64, operatingSystemFamily: ecs.OperatingSystemFamily.LINUX },
    });
    webTaskDefinition.addContainer('web', {
      containerName: 'web',
      image: imageFromEcrUri(webTaskDefinition, 'WebImage', props.webImageUri),
      portMappings: [{ name: 'web', containerPort: 80, protocol: ecs.Protocol.TCP }],
      logging: ecs.LogDriver.awsLogs({ logGroup: webLogGroup, streamPrefix: 'web' }),
      healthCheck: {
        command: ['CMD', 'wget', '-q', '-O', '/dev/null', 'http://127.0.0.1/health'],
        interval: cdk.Duration.seconds(15),
        timeout: cdk.Duration.seconds(5),
        retries: 4,
        startPeriod: cdk.Duration.seconds(15),
      },
    });

    const serviceDefaults = {
      cluster,
      desiredCount: config.desiredCount,
      assignPublicIp: false,
      vpcSubnets: { subnetGroupName: 'Application' },
      circuitBreaker: { rollback: true },
      minHealthyPercent: isProd ? 100 : 50,
      maxHealthyPercent: 200,
      healthCheckGracePeriod: cdk.Duration.seconds(90),
    };

    const apiService = new ecs.FargateService(this, 'ApiService', {
      ...serviceDefaults,
      serviceName: `${resourcePrefix}-api`,
      taskDefinition: apiTaskDefinition,
      securityGroups: [apiSecurityGroup],
      serviceConnectConfiguration: {
        namespace: namespace.namespaceArn,
        services: [{ portMappingName: 'api', discoveryName: 'api', dnsName: 'api', port: 8080 }],
      },
    });
    const webService = new ecs.FargateService(this, 'WebService', {
      ...serviceDefaults,
      serviceName: `${resourcePrefix}-web`,
      taskDefinition: webTaskDefinition,
      securityGroups: [webSecurityGroup],
      serviceConnectConfiguration: { namespace: namespace.namespaceArn },
    });

    if (props.createBackupBucket) {
      const backupBucket = new s3.Bucket(this, 'EnterpriseBackupBucket', {
        blockPublicAccess: s3.BlockPublicAccess.BLOCK_ALL,
        encryption: s3.BucketEncryption.S3_MANAGED,
        enforceSSL: true,
        versioned: isProd,
        removalPolicy: dataRemovalPolicy,
        autoDeleteObjects: !config.retainData,
      });
      backupBucket.grantReadWrite(apiTaskRole);
      new cdk.CfnOutput(this, 'EnterpriseBackupBucketName', { value: backupBucket.bucketName });
    }

    const hostedZone = props.hostedZoneId && props.hostedZoneName
      ? route53.HostedZone.fromHostedZoneAttributes(this, 'HostedZone', {
          hostedZoneId: props.hostedZoneId,
          zoneName: props.hostedZoneName,
        })
      : undefined;
    const certificate = props.certificateArn
      ? acm.Certificate.fromCertificateArn(this, 'Certificate', props.certificateArn)
      : new acm.Certificate(this, 'Certificate', {
          domainName: props.domainName,
          validation: hostedZone ? acm.CertificateValidation.fromDns(hostedZone) : acm.CertificateValidation.fromDns(),
        });

    const loadBalancer = new elbv2.ApplicationLoadBalancer(this, 'ApplicationLoadBalancer', {
      vpc,
      internetFacing: true,
      loadBalancerName: resourcePrefix,
      vpcSubnets: { subnetGroupName: 'Public' },
      securityGroup: albSecurityGroup,
      deletionProtection: isProd,
    });
    const webTargetGroup = new elbv2.ApplicationTargetGroup(this, 'WebTargetGroup', {
      vpc,
      port: 80,
      protocol: elbv2.ApplicationProtocol.HTTP,
      targetType: elbv2.TargetType.IP,
      targets: [webService],
      healthCheck: { path: '/health', healthyHttpCodes: '200', interval: cdk.Duration.seconds(30) },
      deregistrationDelay: cdk.Duration.seconds(30),
    });
    const apiTargetGroup = new elbv2.ApplicationTargetGroup(this, 'ApiTargetGroup', {
      vpc,
      port: 8080,
      protocol: elbv2.ApplicationProtocol.HTTP,
      targetType: elbv2.TargetType.IP,
      targets: [apiService],
      healthCheck: { path: '/health', healthyHttpCodes: '200', interval: cdk.Duration.seconds(30) },
      deregistrationDelay: cdk.Duration.seconds(30),
    });

    loadBalancer.addListener('HttpRedirectListener', {
      port: 80,
      protocol: elbv2.ApplicationProtocol.HTTP,
      defaultAction: elbv2.ListenerAction.redirect({ protocol: 'HTTPS', port: '443', permanent: true }),
    });
    const httpsListener = loadBalancer.addListener('HttpsListener', {
      port: 443,
      protocol: elbv2.ApplicationProtocol.HTTPS,
      certificates: [certificate],
      sslPolicy: elbv2.SslPolicy.RECOMMENDED_TLS,
      defaultAction: elbv2.ListenerAction.forward([webTargetGroup]),
    });
    httpsListener.addAction('ApiHttpsRule', {
      priority: 10,
      conditions: [elbv2.ListenerCondition.pathPatterns(['/api/*', '/api-docs/*', '/docs*'])],
      action: elbv2.ListenerAction.forward([apiTargetGroup]),
    });

    if (hostedZone) {
      new route53.ARecord(this, 'HttpsAliasRecord', {
        zone: hostedZone,
        recordName: props.domainName,
        target: route53.RecordTarget.fromAlias(new route53Targets.LoadBalancerTarget(loadBalancer)),
      });
    }

    const httpsUrl = `https://${props.domainName}`;
    new cdk.CfnOutput(this, 'HttpsUrl', { value: httpsUrl, description: 'Public single-organization web URL' });
    new cdk.CfnOutput(this, 'HealthUrl', { value: `${httpsUrl}/health`, description: 'Verify with scripts/verify-deploy.sh' });
    new cdk.CfnOutput(this, 'LoadBalancerDnsName', { value: loadBalancer.loadBalancerDnsName });
    new cdk.CfnOutput(this, 'DatabaseSecretArn', { value: databaseSecret.secretArn });
  }
}
