#!/bin/sh
# 在現有 PostgreSQL 冪等補建 runtime role 與 M04/M05 權限；支援 compose 或 host:port 直連。
set -eu
: "${LT_APP_DB_PASSWORD:?請先設定 LT_APP_DB_PASSWORD；此值要與稍後 runtime-role override 相同}"
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$ROOT"
RUNTIME_ROLE=${LT_RUNTIME_ROLE:-lt_app}
RUNTIME_SCHEMA=${LT_RUNTIME_SCHEMA:-public}
PSQL=${LT_PROVISION_PSQL:-psql}

if [ -n "${LT_PROVISION_PG_TARGET:-}" ]; then
  PG_HOST=${LT_PROVISION_PG_TARGET%:*}
  PG_PORT=${LT_PROVISION_PG_TARGET##*:}
  : "${PG_HOST:?direct target host required}" "${PG_PORT:?direct target port required}"
  : "${POSTGRES_PASSWORD:?direct mode requires POSTGRES_PASSWORD for owner SCRAM login}"
  export PGPASSWORD="$POSTGRES_PASSWORD"
  printf '%s\n' "RUNTIME_ROLE_PROVISION=START mode=DIRECT host=$PG_HOST port=$PG_PORT role=$RUNTIME_ROLE schema=$RUNTIME_SCHEMA"
  LT_PROVISION_PG_TARGET="$LT_PROVISION_PG_TARGET" \
    LT_APP_DB_PASSWORD="$LT_APP_DB_PASSWORD" \
    LT_RUNTIME_ROLE="$RUNTIME_ROLE" \
    LT_PROVISION_PSQL="$PSQL" \
    POSTGRES_USER="$POSTGRES_USER" \
    POSTGRES_PASSWORD="$POSTGRES_PASSWORD" \
    POSTGRES_DB="$POSTGRES_DB" \
    sh docker/initdb/01-runtime-role.sh
  PGOPTIONS="-c lt.runtime_password=$LT_APP_DB_PASSWORD -c lt.runtime_role=$RUNTIME_ROLE -c search_path=$RUNTIME_SCHEMA" \
    $PSQL -h "$PG_HOST" -p "$PG_PORT" -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB" \
    < docker/runtime-role-grants.sql
else
  printf '%s\n' "RUNTIME_ROLE_PROVISION=START mode=COMPOSE role=$RUNTIME_ROLE schema=$RUNTIME_SCHEMA (existing volume, no restart)"
  docker compose exec -T \
    -e LT_APP_DB_PASSWORD="$LT_APP_DB_PASSWORD" \
    -e LT_RUNTIME_ROLE="$RUNTIME_ROLE" \
    postgres sh -s < docker/initdb/01-runtime-role.sh
  # 只有 backend -c 可設定自定義 GUC；--set 會在連線階段直接 FATAL。
  docker compose exec -T \
    -e LT_APP_DB_PASSWORD="$LT_APP_DB_PASSWORD" \
    -e LT_RUNTIME_ROLE="$RUNTIME_ROLE" \
    -e LT_RUNTIME_SCHEMA="$RUNTIME_SCHEMA" \
    postgres sh -c 'PGOPTIONS="-c lt.runtime_password=$LT_APP_DB_PASSWORD -c lt.runtime_role=$LT_RUNTIME_ROLE -c search_path=$LT_RUNTIME_SCHEMA" psql -v ON_ERROR_STOP=1 -U "$POSTGRES_USER" -d "$POSTGRES_DB"' \
    < docker/runtime-role-grants.sql
fi
printf '%s\n' "RUNTIME_ROLE_PROVISION=PASS role=$RUNTIME_ROLE schema=$RUNTIME_SCHEMA (role + schema DML + M04/M05 EXECUTE grants applied; safe to rerun)"
printf '%s\n' 'NEXT: docker compose -f docker-compose.yml -f docker-compose.runtime-role.yml up -d'
